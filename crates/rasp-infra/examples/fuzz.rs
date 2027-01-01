#![expect(
    clippy::disallowed_methods,
    reason = "it starts one program after another"
)]

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rasp_infra::buf::{self, Memory};
use rasp_infra::{hcl, limit, proto, tflint};

const STACK: usize = 1024 * 1024;
const SLOW: Duration = Duration::from_secs(1);
const RETRIES: usize = 4;
const HANGS: Duration = Duration::from_secs(60);
const MAX_IMPORTS: usize = 40;
const VALIDATE: &str = "buf/validate/validate.proto";
const MANY_KILOBYTES: usize = 500 * 1024;
const MAX_FILE: u64 = 200_000;
const MAX_FILES: usize = 6000;
const LARGE: usize = 2_500_000;
const LARGE_COPY: usize = 2000;
const CHILD: &str = "RASP_FUZZ_CHILD";
const KINDS: [&str; 7] = [
    "terraform",
    "tflint",
    "protobuf",
    "buf",
    "large",
    "cel",
    "breaking",
];
const SIDES: &str = "\n-- old --\n";
const COMPARED: &str = "version: v2\ndeps:\n  - buf.build/other/names\nbreaking:\n  use: [FILE, PACKAGE, WIRE_JSON, WIRE]\n";
const USAGE: &str = "usage: fuzz WORK SEED SECONDS [KIND ...]\nThe kinds are terraform, tflint, protobuf, buf, large, cel and breaking. WORK is the folder of scripts/infra-parity.py. A case that ends badly stays in WORK/fuzz.";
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
const CHANGED: &str = "a.proto";
const CONFIG: &str = "version: v2\nlint:\n  use: [STANDARD, COMMENTS, UNARY_RPC]\n";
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

fn swap_words(random: &mut Random, text: &mut String) {
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.');
    let word = |random: &mut Random| {
        let bytes = text.as_bytes();
        let start = random.below(bytes.len());
        let start = start + bytes.iter().skip(start).position(|byte| is_word(*byte))?;
        let size = bytes.iter().skip(start).position(|byte| !is_word(*byte))?;
        Some(start..start + size)
    };
    if let Some((from, to)) = word(random).zip(word(random)) {
        let new = match random.below(4) {
            0 => String::new(),
            1 => random.below(20_000).to_string(),
            _ => text.get(from).unwrap_or_default().to_owned(),
        };
        text.replace_range(to, &new);
    }
}

fn settled(
    name: &str,
    format: impl Fn(&str) -> Option<String>,
    text: &str,
) -> Result<Outcome, String> {
    let Some(formatted) = format(text) else {
        return Ok(Outcome::Rejected);
    };
    if format(&formatted).as_ref() == Some(&formatted) {
        Ok(Outcome::Accepted)
    } else {
        Err(format!(
            "a second run of the {name} formatter changes the file"
        ))
    }
}

enum Outcome {
    Accepted,
    Rejected,
}

impl Outcome {
    const fn new(is_accepted: bool) -> Self {
        if is_accepted {
            Self::Accepted
        } else {
            Self::Rejected
        }
    }
}

fn shown(files: &BTreeMap<String, String>) -> String {
    let mut shown = String::new();
    for (path, text) in files {
        for part in ["-- ", path, " --\n", text, "\n"] {
            shown.push_str(part);
        }
    }
    shown
}

fn run(kind: &str, files: BTreeMap<String, String>, folder: &Path) -> Result<Outcome, String> {
    let text = files.get(CHANGED).map_or("", String::as_str);
    match kind {
        "terraform" => settled("Terraform", |text| hcl::format(text).ok(), text),
        "tflint" => {
            fs::write(folder.join("main.tf"), text).map_err(|error| error.to_string())?;
            let modules = [PathBuf::new()];
            tflint::lint(folder, &modules, None)
                .map(|report| Outcome::new(report.unchecked.is_empty()))
                .map_err(|error| error.to_string())
        }
        "protobuf" => settled("Protobuf", |text| proto::format(text).ok(), text),
        "breaking" => {
            let (new, old) = text.split_once(SIDES).unwrap_or((text, text));
            let side = |text| Memory::from_iter([("buf.yaml", COMPARED), ("a.proto", text)]);
            let compared = buf::breaking(&side(new), ".", &side(old), ".");
            Ok(Outcome::new(compared.is_ok()))
        }
        _ => {
            let report = buf::lint(&files.into_iter().collect::<Memory>(), ".")?;
            let wrong: &[&str] = if kind == "cel" {
                &[buf::COMPILE, "PROTOVALIDATE"]
            } else {
                &[buf::COMPILE]
            };
            let is_broken = |finding: &buf::Finding| wrong.contains(&finding.rule);
            Ok(Outcome::new(!report.findings.iter().any(is_broken)))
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
    fn wait(&self) {
        let mut last = usize::MAX;
        loop {
            std::thread::sleep(HANGS);
            let case = self.case.load(Ordering::Relaxed);
            if case == last {
                _ = writeln!(io::stderr(), "a case does not end within {HANGS:?}");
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

fn folder_of(work: &Path, seed: u64) -> PathBuf {
    work.join("fuzz").join(format!("seed-{seed}"))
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
            folder: folder_of(work, seed),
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

    fn case(&mut self, kind: &str) -> BTreeMap<String, String> {
        let text = self.text(kind);
        let mut files = BTreeMap::new();
        if matches!(kind, "buf" | "large" | "cel") {
            files = self.imported(&text);
            files.insert("buf.yaml".to_owned(), CONFIG.to_owned());
        }
        if kind == "large" {
            files.extend(self.others());
        }
        files.insert(CHANGED.to_owned(), text);
        files
    }

    fn others(&mut self) -> Vec<(String, String)> {
        let is_copied = self.random.below(2) == 0;
        let (mut others, mut size, mut at) = (Vec::new(), 0, None);
        while size < LARGE {
            let next = at.unwrap_or_else(|| self.random.below(self.protobuf.len()));
            let text = self.protobuf.get(next).map_or("", String::as_str);
            let count = others.len();
            let mut text = text.to_owned();
            if is_copied {
                let is_whole = text.len() > LARGE_COPY && imports_of(&text).next().is_none();
                let package = text.find("\npackage ").filter(|_| is_whole);
                let Some(package) = package else { continue };
                text.insert_str(package + "\npackage ".len(), &format!("copy{count}."));
                at = Some(next);
            }
            size += text.len();
            others.push((format!("other/{count}.proto"), text));
        }
        others
    }

    fn text(&mut self, kind: &str) -> String {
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
        if kind == "breaking" {
            let mut old = text.clone();
            for _ in 0..=random.below(3) {
                swap_words(random, &mut old);
                if random.below(4) == 0 {
                    change(random, &mut text, other);
                }
            }
            return text + SIDES + &old;
        }
        let changes = if is_cel && random.below(4) == 0 {
            0
        } else {
            1 + random.below(4)
        };
        for _ in 0..changes {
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
        let (mut bad, mut totals) = (0, vec![(Duration::ZERO, None, 0); kinds.len()]);
        let mut count = 0;
        while start.elapsed() < Duration::from_secs(seconds) {
            for (kind, (slowest, most, accepted)) in kinds.iter().zip(&mut totals) {
                let files = self.case(kind);
                let case = self.folder.join("case");
                fs::write(&case, format!("{kind}\n{}", shown(&files)))?;
                watch.case.fetch_add(1, Ordering::Relaxed);
                _ = fs::write("/proc/self/clear_refs", "5");
                let (before, clock) = (memory(), Instant::now());
                let again = files.clone();
                let result = limit::within(Some(20 * SLOW), || run(kind, files, &self.folder));
                let mut time = clock.elapsed();
                let grown = before.zip(memory());
                let grown = grown.map(|(before, after)| after.saturating_sub(before));
                if matches!(result, Ok(Ok(Outcome::Accepted))) {
                    *accepted += 1;
                }
                for _ in 0..RETRIES {
                    if time > SLOW && matches!(result, Ok(Ok(_))) {
                        let clock = Instant::now();
                        let files = again.clone();
                        _ = limit::within(Some(5 * SLOW), || run(kind, files, &self.folder));
                        time = time.min(clock.elapsed());
                    }
                }
                let problem = match result {
                    Err(over) => Some(over.to_string()),
                    Ok(Err(error)) => Some(error),
                    _ if time > SLOW => Some(format!("{time:?}")),
                    _ if grown > Some(MANY_KILOBYTES) => Some("too much memory".to_owned()),
                    _ => None,
                };
                *slowest = time.max(*slowest);
                *most = grown.max(*most);
                if let Some(problem) = problem {
                    bad += 1;
                    let name = format!("bad-{}-{count}-{kind}", self.random.0);
                    fs::copy(&case, self.folder.join(&name))?;
                    writeln!(output, "{name}: {problem}")?;
                }
            }
            count += 1;
        }
        for (kind, (time, memory, accepted)) in kinds.iter().zip(totals) {
            let memory = memory.map_or_else(
                || "not measured".to_owned(),
                |memory| format!("{memory} KB"),
            );
            writeln!(
                output,
                "{kind}: {count} cases, {accepted} of them correct, slowest {time:?}, most memory {memory}"
            )?;
            if accepted == 0 {
                bad += 1;
                writeln!(output, "{kind}: no case was correct")?;
            }
        }
        Ok(bad)
    }
}

struct Order {
    work: PathBuf,
    seed: u64,
    seconds: u64,
    kinds: Vec<&'static str>,
}

impl Order {
    fn new(args: &[String]) -> Option<Self> {
        let [work, seed, seconds, wanted @ ..] = args else {
            return None;
        };
        let known = |name: &String| KINDS.into_iter().find(|kind| kind == name);
        let mut kinds: Vec<_> = wanted.iter().map(known).collect::<Option<_>>()?;
        if kinds.is_empty() {
            kinds.extend(KINDS);
        }
        Some(Self {
            work: PathBuf::from(work),
            seed: seed.parse().ok()?,
            seconds: seconds.parse().ok()?,
            kinds,
        })
    }

    fn fuzz(self) -> Result<u8, String> {
        let mut fuzz = Fuzz::new(self.seed, &self.work)?;
        let watch = Arc::new(Watch::default());
        let watched = Arc::clone(&watch);
        std::thread::spawn(move || watched.wait());
        std::thread::spawn(|| {
            _ = io::stdin().read_to_end(&mut Vec::new());
            std::process::exit(2)
        });
        let thread = std::thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn(move || {
            let mut output = io::stdout().lock();
            fuzz.work(self.seconds, &self.kinds, &watch, &mut output)
        });
        let thread = thread.map_err(|error| error.to_string())?;
        let Ok(result) = thread.join() else {
            std::process::abort();
        };
        result
            .map(|bad| u8::from(bad > 0))
            .map_err(|error| error.to_string())
    }

    fn watch(&self, args: &[String]) -> io::Result<u8> {
        let folder = folder_of(&self.work, self.seed);
        if !self.work.is_dir() {
            writeln!(io::stderr(), "{} is not a folder", self.work.display())?;
            return Ok(2);
        }
        let case = folder.join("case");
        fs::create_dir_all(&folder)?;
        fs::write(&case, "")?;
        let program = std::env::current_exe()?;
        let mut child = Command::new(program)
            .args(args)
            .env(CHILD, "1")
            .stdin(Stdio::piped())
            .spawn()?;
        let held = child.stdin.take();
        let status = child.wait()?;
        drop(held);
        if let Some(code @ 0..=2) = status.code().and_then(|code| u8::try_from(code).ok()) {
            return Ok(code);
        }
        let kept = folder.join("bad-crash");
        fs::copy(&case, &kept)?;
        let kept = kept.display();
        writeln!(io::stdout(), "{kept}: the program ended with {status}")?;
        Ok(1)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = Order::new(&args)
        .ok_or_else(|| USAGE.to_owned())
        .and_then(|order| {
            if std::env::var_os(CHILD).is_some() {
                order.fuzz()
            } else {
                order.watch(&args).map_err(|error| error.to_string())
            }
        });
    match result {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            _ = writeln!(io::stderr(), "{error}");
            ExitCode::from(2)
        }
    }
}
