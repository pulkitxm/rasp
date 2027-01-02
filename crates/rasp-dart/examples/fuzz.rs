#![expect(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a development tool stops at the first problem"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rasp_dart::config::{ConfigCache, Settings};
use rasp_dart::lint::{Libraries, RULES};
use rasp_dart::{Error, Options, TrailingCommas, Version};
use rasp_write::watched_time;

const SLOW: Duration = Duration::from_secs(1);
const SLOW_FIX: Duration = Duration::from_secs(5);
const LIMIT: Duration = Duration::from_secs(20);
const VERSIONS: [Version; 6] = [
    Version::new(2, 7),
    Version::new(2, 19),
    Version::new(3, 6),
    Version::new(3, 7),
    Version::new(3, 10),
    Version::new(3, 14),
];
const PIECES: [&str; 48] = [
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "<",
    ">",
    ">>",
    ">>>",
    "'",
    "\"",
    "'''",
    "\"\"\"",
    "r'",
    "${",
    "$",
    "\\",
    "//",
    "///",
    "/*",
    "*/",
    "/**",
    "\r",
    "\r\n",
    "\n\n\n",
    "\u{feff}",
    "\u{2028}",
    "\u{0}",
    "é",
    "😀",
    ";",
    ",",
    "=>",
    "?.",
    "..",
    "...?",
    "!",
    "#",
    "@",
    "=",
    "? :",
    " async* ",
    " await ",
    " switch ",
    " case ",
    " const ",
    " // dart format off\n",
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, end: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(end.max(1)).unwrap()).unwrap()
    }
}

fn collect(path: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(path)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for entry in entries {
        if entry.is_symlink() {
            continue;
        }
        if entry.is_dir() {
            collect(&entry, files);
        } else if entry
            .extension()
            .is_some_and(|extension| extension == "dart")
        {
            files.push(entry);
        }
    }
}

fn tokens(source: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut rest = source;
    while let Some(first) = rest.chars().next() {
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let end = if is_word(first) {
            rest.find(|c| !is_word(c)).unwrap_or(rest.len())
        } else if first.is_whitespace() {
            rest.find(|c: char| !c.is_whitespace())
                .unwrap_or(rest.len())
        } else {
            first.len_utf8()
        };
        let (token, after) = rest.split_at(end);
        tokens.push(token);
        rest = after;
    }
    tokens
}

fn changed(random: &mut Random, source: &str, other: &str) -> String {
    let mut tokens = tokens(source);
    let others = self::tokens(other);
    for _ in 0..=random.below(5) {
        if tokens.is_empty() {
            break;
        }
        let at = random.below(tokens.len());
        let length = 1 + random.below(20).min(tokens.len() - at - 1);
        match random.below(9) {
            0 => drop(tokens.drain(at..at + length)),
            1 => {
                let to = random.below(tokens.len());
                tokens.swap(at, to);
            }
            2 => {
                let some = tokens[at..at + length].to_vec();
                drop(tokens.splice(at..at, some));
            }
            3 => {
                let count = 1 << random.below(13);
                let token = tokens[at];
                drop(tokens.splice(at..at, std::iter::repeat_n(token, count)));
            }
            4 => {
                let count = 1 << random.below(13);
                let piece = PIECES[random.below(PIECES.len())];
                drop(tokens.splice(at..at, std::iter::repeat_n(piece, count)));
            }
            5 => tokens.insert(at, PIECES[random.below(PIECES.len())]),
            6 => tokens.truncate(at),
            7 if !others.is_empty() => {
                let from = random.below(others.len());
                let end = (from + random.below(200)).min(others.len());
                drop(tokens.splice(at..at, others[from..end].iter().copied()));
            }
            _ => {
                let some = tokens[at..at + length].to_vec();
                let count = 1 << random.below(9);
                for _ in 0..count {
                    drop(tokens.splice(at..at, some.iter().copied()));
                }
            }
        }
    }
    tokens.concat()
}

fn peak() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|line| line.trim().trim_end_matches(" kB").parse().ok())
        .unwrap_or(0)
}

struct Project {
    file: PathBuf,
    settings: std::sync::Arc<Settings>,
}

impl Project {
    fn new(folder: &Path) -> Self {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("pubspec.yaml"), "name: fuzz\n").unwrap();
        let rules: String = RULES.iter().map(|rule| format!("    - {rule}\n")).collect();
        let options = format!("linter:\n  rules:\n{rules}");
        std::fs::write(folder.join("analysis_options.yaml"), options).unwrap();
        let file = folder.join("main.dart");
        let settings = ConfigCache::default().settings(&file).unwrap();
        Self { file, settings }
    }
}

fn problem(
    source: &str,
    options: &Options,
    project: &Project,
    is_accepted: &mut bool,
) -> Option<String> {
    let with_deadline = || Options {
        deadline: Some(watched_time() + LIMIT),
        ..options.clone()
    };
    std::fs::write(&project.file, source).unwrap();
    let start = Instant::now();
    let formatted = rasp_dart::format(source, &with_deadline());
    let format_time = start.elapsed();
    let start = Instant::now();
    let linted = rasp_dart::lint::lint(
        source,
        &project.file,
        &with_deadline(),
        &project.settings,
        &Libraries::default(),
    );
    let lint_time = start.elapsed();
    *is_accepted = !matches!(formatted, Err(Error::Syntax { .. }));
    if format_time > SLOW {
        return Some(format!("slow format {format_time:?}"));
    }
    if lint_time > SLOW {
        return Some(format!("slow lint {lint_time:?}"));
    }
    match (&formatted, &linted) {
        (Err(error @ (Error::Unexpected(_) | Error::TooLarge)), _)
        | (_, Err(error @ (Error::Unexpected(_) | Error::TooLarge))) => {
            return Some(format!("stopped {error}"));
        }
        (Ok(_), Err(Error::Syntax { message, .. })) => {
            return Some(format!("format accepts, lint rejects: {message}"));
        }
        _ => {}
    }
    let formatted = formatted.ok()?;
    if linted.is_ok_and(|linted| !linted.findings.is_empty())
        && let Some(found) = fixing(source, &with_deadline(), project)
    {
        return Some(found);
    }
    match rasp_dart::format(&formatted, &with_deadline()) {
        Ok(again) if again == formatted => None,
        Ok(_) => Some("changed by a second run".to_owned()),
        Err(error) => Some(format!("rejected by a second run: {error}")),
    }
}

fn fixing(source: &str, options: &Options, project: &Project) -> Option<String> {
    let fix = |source: &str| {
        rasp_dart::lint::fix(
            source,
            &project.file,
            options,
            &project.settings,
            &Libraries::default(),
        )
    };
    let start = Instant::now();
    let fixed = fix(source);
    let time = start.elapsed();
    if time > SLOW_FIX {
        return Some(format!("slow fix {time:?}"));
    }
    let fixed = match fixed {
        Ok(fixed) => fixed,
        Err(error) => return Some(format!("not fixed: {error}")),
    };
    if fixed == source {
        return None;
    }
    if let Err(error) = rasp_dart::parse(&fixed, options) {
        return Some(format!("broken by a fix: {error}"));
    }
    match fix(&fixed) {
        Ok(again) if again == fixed => None,
        Ok(_) => Some("changed by a second fix".to_owned()),
        Err(error) => Some(format!("not fixed a second time: {error}")),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let corpus = PathBuf::from(args.next().unwrap());
    let output = PathBuf::from(args.next().unwrap());
    let seconds = args.next().unwrap().parse().unwrap();
    let seed: u64 = args.next().unwrap().parse().unwrap();
    std::fs::create_dir_all(&output).unwrap();
    let project = Project::new(&output.join(format!("project-{seed}")));
    let mut files = Vec::new();
    collect(&corpus, &mut files);
    let mut random = Random((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let start = Instant::now();
    let mut runs = 0u64;
    let mut accepted = 0u64;
    let mut most = 0;
    let mut slowest = Duration::ZERO;
    while start.elapsed() < Duration::from_secs(seconds) {
        let mut read = || {
            let file = &files[random.below(files.len())];
            std::fs::read_to_string(file).unwrap_or_default()
        };
        let (source, other) = (read(), read());
        if source.len() > 200_000 {
            continue;
        }
        let source = changed(&mut random, &source, &other);
        let options = Options {
            language_version: VERSIONS[random.below(VERSIONS.len())],
            trailing_commas: if random.below(4) == 0 {
                TrailingCommas::Preserve
            } else {
                TrailingCommas::Automate
            },
            ..Options::default()
        };
        drop(std::fs::write("/proc/self/clear_refs", "5"));
        let before = Instant::now();
        let mut is_accepted = true;
        let found = problem(&source, &options, &project, &mut is_accepted);
        slowest = slowest.max(before.elapsed());
        let memory = peak();
        most = most.max(memory);
        runs += 1;
        accepted += u64::from(is_accepted);
        let found = found.or_else(|| (memory > 1 << 20).then(|| format!("{memory} kB of memory")));
        if let Some(found) = found {
            let name = format!("{seed}-{runs}.dart");
            std::fs::write(output.join(&name), &source).unwrap();
            println!(
                "{name}\t{}.{}\t{:?}\t{} bytes\t{found}",
                options.language_version.major,
                options.language_version.minor,
                options.trailing_commas,
                source.len()
            );
        }
    }
    let memory = if most == 0 {
        "memory was not measured on this system".to_owned()
    } else {
        format!("at most {most} kB of memory")
    };
    println!(
        "seed {seed}: {runs} files, {accepted} without a syntax error, slowest {slowest:?}, {memory}"
    );
}
