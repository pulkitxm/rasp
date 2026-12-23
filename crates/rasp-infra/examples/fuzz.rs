use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rasp_infra::buf::{self, Memory};
use rasp_infra::{hcl, limit, proto, tflint};

const STACK: usize = 1024 * 1024;
const SLOW: Duration = Duration::from_secs(1);
const HANGS: Duration = Duration::from_secs(60);
const MAX_IMPORTS: usize = 40;
const VALIDATE: &str = "buf/validate/validate.proto";
const MANY_KILOBYTES: usize = 500 * 1024;
const MAX_FILE: u64 = 200_000;
const MAX_FILES: usize = 6000;
const KINDS: [&str; 5] = ["terraform", "tflint", "protobuf", "buf", "cel"];
const USAGE: &str = "usage: fuzz WORK SEED SECONDS [KIND ...]\nThe kinds are terraform, tflint, protobuf, buf and cel. WORK is the folder of scripts/infra-parity.py. A case that ends badly stays in WORK/fuzz.";
const PIECES: [&str; 48] = [
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    "<",
    ">",
    "\"",
    "'",
    "\"\"\"",
    "/*",
    "*/",
    "//",
    "#",
    "\\",
    "\n",
    "\r\n",
    "\r",
    "\t",
    "\u{feff}",
    "\u{e9}",
    "\u{200b}",
    "\u{1f600}",
    "\0",
    "${",
    "%{",
    "~}",
    "<<EOF\n",
    "<<-A\n",
    "EOF\n",
    ";",
    ",",
    "=",
    "=>",
    "?",
    ":",
    "...",
    ".*",
    "[*]",
    "!",
    "-",
    "&&",
    "||",
    "1e999",
    "0x",
    "/",
    "%",
];
const RULES: &str = "syntax = \"proto3\";\npackage a;\nimport \"buf/validate/validate.proto\";\nmessage M {\n  string s = 1 [(buf.validate.field).cel = {\n    id: \"a\"\n    message: \"b\"\n    expression: \"@\"\n  }];\n  repeated int32 n = 2;\n  map<string, M> m = 3;\n}\n";
const CEL: [&str; 24] = [
    "this",
    "this.size()",
    "this.matches('^[a-z]+$')",
    "size(this) > 0",
    "this.all(x, x > 0)",
    "[1, 2][0]",
    "{'a': 1}['a']",
    "this == '' ? 'empty' : ''",
    "duration('1s') < duration('2s')",
    "now - now",
    "has(this.s)",
    "this.m.exists(k, k == 'a')",
    "b'\\x01'",
    "1u + 2u",
    "-9223372036854775808",
    "1.5e300 * 1e300",
    "!true",
    "this.startsWith('a') || false",
    "rules.min_len",
    "[[[]]]",
    "int('1')",
    "this.isEmail()",
    "'%s'.format([this])",
    "type(1)",
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, limit: usize) -> usize {
        let limit = u64::try_from(limit.max(1)).unwrap_or(u64::MAX);
        usize::try_from(self.next() % limit).unwrap_or(0)
    }

    fn pick<'a, T: ?Sized>(&mut self, items: &[&'a T]) -> Option<&'a T> {
        items.get(self.below(items.len())).copied()
    }

    fn place(&mut self, text: &str) -> usize {
        let mut at = self.below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    fn part<'a>(&mut self, text: &'a str) -> &'a str {
        let start = self.place(text);
        self.head(text.get(start..).unwrap_or_default())
    }

    fn head<'a>(&mut self, rest: &'a str) -> &'a str {
        let size = 1 << self.below(12);
        let mut end = self.below(size).min(rest.len());
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        rest.get(..end).unwrap_or_default()
    }
}

fn change(random: &mut Random, text: &mut String, other: &str) {
    let at = random.place(text);
    let end = at + random.head(text.get(at..).unwrap_or_default()).len();
    match random.below(8) {
        0 => text.insert_str(at, random.pick(&PIECES).unwrap_or_default()),
        1 => text.replace_range(at..end, ""),
        2 => {
            let copy = random.part(text).to_owned();
            text.insert_str(at, &copy);
        }
        3 => text.insert_str(at, random.part(other)),
        4 => {
            let count = 1 << random.below(15);
            text.insert_str(at, &random.pick(&PIECES).unwrap_or_default().repeat(count));
        }
        5 => {
            let count = 1 << random.below(10);
            let copy = random.part(text).to_owned();
            if copy.len() * count < 400_000 {
                text.insert_str(at, &copy.repeat(count));
            }
        }
        6 => text.truncate(at),
        _ => {
            let piece = random.pick(&PIECES).unwrap_or_default();
            text.replace_range(at..end, piece);
        }
    }
}

fn settled(name: &str, format: impl Fn(&str) -> Option<String>, text: &str) -> Result<(), String> {
    let Some(formatted) = format(text) else {
        return Ok(());
    };
    if format(&formatted).as_ref() == Some(&formatted) {
        Ok(())
    } else {
        Err(format!(
            "a second run of the {name} formatter changes the file"
        ))
    }
}

enum Outcome {
    Fine,
    Compiles,
}

fn module(files: BTreeMap<String, String>) -> Result<Outcome, String> {
    let report = buf::lint(&files.into_iter().collect::<Memory>(), ".")?;
    let is_broken = |finding: &buf::Finding| finding.rule == buf::COMPILE;
    Ok(if report.findings.iter().any(is_broken) {
        Outcome::Fine
    } else {
        Outcome::Compiles
    })
}

fn run(
    kind: &str,
    text: &str,
    imports: BTreeMap<String, String>,
    folder: &Path,
) -> Result<Outcome, String> {
    let fine = |()| Outcome::Fine;
    match kind {
        "terraform" => settled("Terraform", |text| hcl::format(text).ok(), text).map(fine),
        "tflint" => {
            fs::write(folder.join("main.tf"), text).map_err(|error| error.to_string())?;
            let modules = [PathBuf::new()];
            tflint::lint(folder, &modules, None)
                .map(|_| Outcome::Fine)
                .map_err(|error| error.to_string())
        }
        "protobuf" => settled("Protobuf", |text| proto::format(text).ok(), text).map(fine),
        _ => {
            let config = "version: v2\nlint:\n  use: [STANDARD, COMMENTS, UNARY_RPC]\n";
            let mut files = imports;
            files.insert("buf.yaml".to_owned(), config.to_owned());
            files.insert("a.proto".to_owned(), text.to_owned());
            module(files)
        }
    }
}

fn memory() -> Option<usize> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let peak = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?;
    peak.split_whitespace().next()?.parse().ok()
}

fn imports_of(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.lines().filter_map(|line| line.strip_prefix("import "));
    lines.filter_map(|line| line.split('"').nth(1))
}

#[derive(Default)]
struct Watch {
    case: AtomicUsize,
}

impl Watch {
    fn wait(&self, folder: &Path) {
        let mut last = usize::MAX;
        loop {
            std::thread::sleep(HANGS);
            let case = self.case.load(Ordering::Relaxed);
            if case == last {
                let place = folder.join("case");
                let place = place.display();
                _ = writeln!(io::stderr(), "no end after {HANGS:?}: {place}");
                std::process::abort();
            }
            last = case;
        }
    }
}

fn paths(root: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(root).into_iter().flatten().flatten();
    for path in entries.map(|entry| entry.path()) {
        if path.is_dir() {
            paths(&path, extension, found);
        } else if path.extension().is_some_and(|other| other == extension)
            && (path.ends_with(VALIDATE) || path.metadata().is_ok_and(|data| data.len() < MAX_FILE))
        {
            found.push(path);
        }
    }
}

fn files(root: &Path, extension: &str) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for repository in fs::read_dir(root).into_iter().flatten().flatten() {
        paths(&repository.path().join("source"), extension, &mut found);
    }
    found.sort();
    let step = found.len().div_ceil(MAX_FILES).max(1);
    let some = found
        .into_iter()
        .enumerate()
        .filter(|(at, path)| at % step == 0 || path.ends_with(VALIDATE));
    some.filter_map(|(_, path)| fs::read_to_string(&path).ok().map(|text| (path, text)))
        .collect()
}

struct Fuzz {
    random: Random,
    terraform: Vec<String>,
    protobuf: Vec<String>,
    imports: HashMap<String, Vec<usize>>,
    folder: PathBuf,
}

fn suffixes(path: &Path) -> impl Iterator<Item = String> {
    let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
    (1..parts.len()).map(move |start| parts.get(start..).unwrap_or_default().join("/"))
}

impl Fuzz {
    fn new(seed: u64, work: &Path) -> Result<Self, String> {
        let terraform = files(&work.join("terraform"), "tf");
        let protobuf = files(&work.join("protobuf"), "proto");
        let mut imports: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, (path, _)) in protobuf.iter().enumerate() {
            for name in suffixes(path) {
                imports.entry(name).or_default().push(at);
            }
        }
        if terraform.is_empty() || !imports.contains_key(VALIDATE) {
            let work = work.display();
            return Err(format!(
                "{work} does not have the files of scripts/infra-parity.py"
            ));
        }
        let texts = |files: Vec<(PathBuf, String)>| files.into_iter().map(|(_, text)| text);
        Ok(Self {
            random: Random(seed),
            terraform: texts(terraform).collect(),
            protobuf: texts(protobuf).collect(),
            imports,
            folder: work.join("fuzz").join(format!("seed-{seed}")),
        })
    }

    fn imported(&self, text: &str) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        let mut waiting: Vec<String> = imports_of(text).map(str::to_owned).collect();
        while let Some(name) = waiting.pop() {
            if found.len() >= MAX_IMPORTS || found.contains_key(&name) {
                continue;
            }
            let at = self.imports.get(&name).and_then(|places| places.first());
            if let Some(text) = at.and_then(|at| self.protobuf.get(*at)) {
                waiting.extend(imports_of(text).map(str::to_owned));
                found.insert(name, text.clone());
            }
        }
        found
    }

    fn case(&mut self, kind: &str) -> String {
        let random = &mut self.random;
        let files = if matches!(kind, "terraform" | "tflint") {
            &self.terraform
        } else {
            &self.protobuf
        };
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let other = random.pick(&files).unwrap_or_default();
        let is_cel = kind == "cel";
        let mut text = if is_cel {
            random.pick(&CEL).unwrap_or_default().to_owned()
        } else {
            random.pick(&files).unwrap_or_default().to_owned()
        };
        for _ in 0..=random.below(4) {
            let other = if is_cel {
                random.pick(&CEL).unwrap_or_default()
            } else {
                other
            };
            change(random, &mut text, other);
        }
        if !is_cel {
            return text;
        }
        let text = text
            .replace('\0', "")
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        RULES.replace('@', &text.replace('\n', "\\n").replace('\r', "\\r"))
    }

    fn work(
        &mut self,
        seconds: u64,
        kinds: &[&str],
        watch: &Watch,
        output: &mut impl io::Write,
    ) -> io::Result<usize> {
        let start = Instant::now();
        let (mut bad, mut slowest) = (0, vec![(Duration::ZERO, None, 0); kinds.len()]);
        let mut count = 0;
        while start.elapsed() < Duration::from_secs(seconds) {
            for (kind, slowest) in kinds.iter().zip(&mut slowest) {
                let text = self.case(kind);
                fs::write(self.folder.join("case"), format!("{kind}\n{text}"))?;
                watch.case.fetch_add(1, Ordering::Relaxed);
                let imports = if matches!(*kind, "buf" | "cel") {
                    self.imported(&text)
                } else {
                    BTreeMap::new()
                };
                _ = fs::write("/proc/self/clear_refs", "5");
                let (before, clock) = (memory(), Instant::now());
                let result = catch_unwind(AssertUnwindSafe(|| {
                    limit::within(Some(20 * SLOW), || run(kind, &text, imports, &self.folder))
                }));
                let time = clock.elapsed();
                let grown = before.zip(memory());
                let grown = grown.map(|(before, after)| after.saturating_sub(before));
                if matches!(result, Ok(Ok(Ok(Outcome::Compiles)))) {
                    slowest.2 += 1;
                }
                let problem = match result {
                    Err(_) => Some("panic".to_owned()),
                    Ok(Err(over)) => Some(over.to_string()),
                    Ok(Ok(Err(error))) if error.starts_with("a second run") => Some(error),
                    _ if time > SLOW => Some(format!("{time:?}")),
                    _ if grown > Some(MANY_KILOBYTES) => Some("too much memory".to_owned()),
                    _ => None,
                };
                slowest.0 = slowest.0.max(time);
                slowest.1 = slowest.1.max(grown);
                if let Some(problem) = problem {
                    bad += 1;
                    let name = format!("bad-{}-{count}-{kind}", self.random.0);
                    fs::write(self.folder.join(&name), &text)?;
                    writeln!(output, "{name}: {problem}")?;
                }
            }
            count += 1;
        }
        for (kind, (time, memory, compiles)) in kinds.iter().zip(slowest) {
            let memory = memory.map_or_else(
                || "not measured".to_owned(),
                |memory| format!("{memory} KB"),
            );
            write!(
                output,
                "{kind}: {count} cases, slowest {time:?}, most memory {memory}"
            )?;
            if compiles > 0 {
                write!(output, ", {compiles} compile")?;
            }
            writeln!(output)?;
        }
        Ok(bad)
    }
}

fn start(args: &[String]) -> Result<usize, String> {
    let usage = || USAGE.to_owned();
    let [work, seed, seconds, wanted @ ..] = args else {
        return Err(usage());
    };
    let seed = seed.parse().map_err(|_| usage())?;
    let seconds = seconds.parse().map_err(|_| usage())?;
    let known = |name: &String| KINDS.into_iter().find(|kind| kind == name);
    let kinds: Option<Vec<&'static str>> = wanted.iter().map(known).collect();
    let mut kinds = kinds.ok_or_else(usage)?;
    if kinds.is_empty() {
        kinds.extend(KINDS);
    }
    let mut fuzz = Fuzz::new(seed, Path::new(work))?;
    let watch = Arc::new(Watch::default());
    let (watched, folder) = (Arc::clone(&watch), fuzz.folder.clone());
    std::thread::spawn(move || watched.wait(&folder));
    let thread = std::thread::Builder::new().stack_size(STACK);
    let thread = thread.spawn(move || {
        fs::create_dir_all(&fuzz.folder)?;
        fuzz.work(seconds, &kinds, &watch, &mut io::stdout().lock())
    });
    let thread = thread.map_err(|error| error.to_string())?;
    let result = thread
        .join()
        .map_err(|_| "the fuzzer itself failed".to_owned())?;
    result.map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match start(&args) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            _ = writeln!(io::stderr(), "{error}");
            ExitCode::from(2)
        }
    }
}
