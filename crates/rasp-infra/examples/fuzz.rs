use std::fs;
use std::io::{self, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use rasp_infra::buf::{self, Memory};
use rasp_infra::{hcl, limit, proto, tflint};

const STACK: usize = 1024 * 1024;
const SLOW: Duration = Duration::from_secs(1);
const MANY_KILOBYTES: usize = 500 * 1024;
const MAX_FILE: u64 = 200_000;
const MAX_FILES: usize = 6000;
const KINDS: [&str; 6] = ["terraform", "tflint", "protobuf", "buf", "cel", "breaking"];
const SIDES: &str = "\n-- old --\n";
const COMPARED: &str = "version: v2\ndeps:\n  - buf.build/other/names\nbreaking:\n  use: [FILE, PACKAGE, WIRE_JSON, WIRE]\n";
const USAGE: &str = "usage: fuzz WORK SEED SECONDS [KIND]\nWORK is the folder of scripts/infra-parity.py. A case that ends badly stays in WORK/fuzz.";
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

fn run(kind: &str, text: &str, validate: &str, folder: &Path) -> Result<(), String> {
    match kind {
        "terraform" => settled("Terraform", |text| hcl::format(text).ok(), text),
        "tflint" => {
            fs::write(folder.join("main.tf"), text).map_err(|error| error.to_string())?;
            let modules = [PathBuf::new()];
            tflint::lint(folder, &modules, None)
                .map(drop)
                .map_err(|error| error.to_string())
        }
        "protobuf" => settled("Protobuf", |text| proto::format(text).ok(), text),
        "breaking" => {
            let (new, old) = text.split_once(SIDES).unwrap_or((text, text));
            let side = |text| Memory::from_iter([("buf.yaml", COMPARED), ("a.proto", text)]);
            buf::breaking(&side(new), ".", &side(old), ".").map(drop)
        }
        _ => {
            let files = Memory::from_iter([
                (
                    "buf.yaml",
                    "version: v2\nlint:\n  use: [STANDARD, COMMENTS, UNARY_RPC]\n",
                ),
                ("a.proto", text),
                ("buf/validate/validate.proto", validate),
            ]);
            buf::lint(&files, ".").map(drop)
        }
    }
}

fn memory() -> usize {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    let number = peak.and_then(|peak| peak.split_whitespace().next());
    number.and_then(|number| number.parse().ok()).unwrap_or(0)
}

fn paths(root: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(root).into_iter().flatten().flatten();
    for path in entries.map(|entry| entry.path()) {
        if path.is_dir() {
            paths(&path, extension, found);
        } else if path.extension().is_some_and(|other| other == extension)
            && path.metadata().is_ok_and(|data| data.len() < MAX_FILE)
        {
            found.push(path);
        }
    }
}

fn files(root: &Path, extension: &str) -> Vec<String> {
    let mut found = Vec::new();
    for repository in fs::read_dir(root).into_iter().flatten().flatten() {
        paths(&repository.path().join("source"), extension, &mut found);
    }
    found.sort();
    let step = found.len().div_ceil(MAX_FILES).max(1);
    let some = found.iter().step_by(step);
    some.filter_map(|path| fs::read_to_string(path).ok())
        .collect()
}

struct Fuzz {
    random: Random,
    terraform: Vec<String>,
    protobuf: Vec<String>,
    validate: String,
    folder: PathBuf,
}

impl Fuzz {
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
        output: &mut impl io::Write,
    ) -> io::Result<usize> {
        let start = Instant::now();
        let (mut bad, mut slowest) = (0, vec![(Duration::ZERO, 0); kinds.len()]);
        let mut count = 0;
        while start.elapsed() < Duration::from_secs(seconds) {
            for (kind, slowest) in kinds.iter().zip(&mut slowest) {
                let text = self.case(kind);
                fs::write(self.folder.join("case"), format!("{kind}\n{text}"))?;
                _ = fs::write("/proc/self/clear_refs", "5");
                let (before, clock) = (memory(), Instant::now());
                let result = catch_unwind(AssertUnwindSafe(|| {
                    limit::within(Some(20 * SLOW), || {
                        run(kind, &text, &self.validate, &self.folder)
                    })
                }));
                let (time, grown) = (clock.elapsed(), memory().saturating_sub(before));
                let problem = match result {
                    Err(_) => Some("panic".to_owned()),
                    Ok(Err(over)) => Some(over.to_string()),
                    Ok(Ok(Err(error))) if error.starts_with("a second run") => Some(error),
                    _ if time > SLOW => Some(format!("{time:?}")),
                    _ if grown > MANY_KILOBYTES => Some(format!("{grown} KB of memory")),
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
        for (kind, (time, memory)) in kinds.iter().zip(slowest) {
            writeln!(
                output,
                "{kind}: {count} cases, slowest {time:?}, most memory {memory} KB"
            )?;
        }
        Ok(bad)
    }
}

fn start() -> Option<io::Result<usize>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [work, seed, seconds, kinds @ ..] = &args[..] else {
        return None;
    };
    let (work, seed, seconds) = (Path::new(work), seed.parse().ok()?, seconds.parse().ok()?);
    let kinds: Vec<&'static str> = KINDS
        .into_iter()
        .filter(|kind| kinds.is_empty() || kinds.iter().any(|wanted| wanted == kind))
        .collect();
    let folder = work.join("fuzz").join(format!("seed-{seed}"));
    let validate = "protobuf/github.com__bufbuild__protovalidate/source/proto/protovalidate/buf/validate/validate.proto";
    let mut fuzz = Fuzz {
        random: Random(seed),
        terraform: files(&work.join("terraform"), "tf"),
        protobuf: files(&work.join("protobuf"), "proto"),
        validate: fs::read_to_string(work.join(validate)).ok()?,
        folder,
    };
    let thread = std::thread::Builder::new().stack_size(STACK);
    let thread = thread.spawn(move || {
        fs::create_dir_all(&fuzz.folder)?;
        fuzz.work(seconds, &kinds, &mut io::stdout().lock())
    });
    thread.ok()?.join().ok()
}

fn main() -> ExitCode {
    match start() {
        Some(Ok(0)) => ExitCode::SUCCESS,
        Some(Ok(_)) => ExitCode::FAILURE,
        Some(Err(error)) => {
            _ = writeln!(io::stderr(), "{error}");
            ExitCode::FAILURE
        }
        None => {
            _ = writeln!(io::stderr(), "{USAGE}");
            ExitCode::from(2)
        }
    }
}
