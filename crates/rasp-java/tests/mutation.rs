use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rasp_java::lint::{checkstyle, pmd};
use rasp_java::{Options, Style, lexer, parser};

const SMOKE_CASES: u64 = 150;
const LARGEST_SEED: usize = 200_000;
const USUAL_SEED: usize = 12_000;
const STACK: usize = 256 << 20;
const CATEGORIES: [&str; 8] = [
    "bestpractices",
    "codestyle",
    "design",
    "documentation",
    "errorprone",
    "multithreading",
    "performance",
    "security",
];
const PIECES: &[&str] = &[
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "<",
    ">",
    ";",
    ",",
    ".",
    "...",
    "::",
    "->",
    "?",
    ":",
    "=",
    "==",
    "!=",
    "+",
    "-",
    "*",
    "/",
    "%",
    "&",
    "|",
    "^",
    "!",
    "~",
    "&&",
    "||",
    "++",
    "--",
    "+=",
    ">>=",
    ">>>",
    "@",
    "\"",
    "'",
    "\\",
    "\"\"\"\n",
    "\"text block \\\n end\"",
    "'\\''",
    "0x1fL",
    "1e+9f",
    "0b1_0",
    "if",
    "else",
    "for",
    "while",
    "do",
    "switch",
    "case",
    "default",
    "yield",
    "record",
    "sealed",
    "non-sealed",
    "permits",
    "var",
    "when",
    "instanceof",
    "new",
    "class",
    "interface",
    "enum",
    "static",
    "final",
    "public",
    "private",
    "abstract",
    "synchronized",
    "transient",
    "volatile",
    "native",
    "strictfp",
    "extends",
    "implements",
    "throws",
    "throw",
    "try",
    "catch",
    "finally",
    "return",
    "break",
    "continue",
    "import",
    "package",
    "module",
    "requires",
    "exports",
    "this",
    "super",
    "null",
    "true",
    "false",
    "void",
    "int",
    "String",
    "_",
    "x",
    "\u{e9}",
    "\u{65e5}\u{672c}",
    "\u{1f469}\u{200d}\u{1f467}",
    "\u{a0}",
    "\u{200b}",
    "\u{2028}",
    "\u{feff}",
    "\u{3000}",
    "\u{1}",
    "\u{0}",
    "\\u0041",
    "\\u000a",
    "\\u0022",
    "\\uuuu007b",
    " ",
    "\t",
    "\u{c}",
    "\n",
    "\n\n",
    "\r\n",
    "\r",
    "/* c */",
    "/** d {@link List} @param x */",
    "// c\n",
    "/// md *x*\n",
    "/**\n * <pre>{@code\n * a\n * }</pre>\n * <ul><li>x</ul>\n */\n",
    "// CHECKSTYLE:OFF\n",
    "// NOPMD\n",
    "@SuppressWarnings(\"all\")",
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound.max(1)).unwrap_or(1)).unwrap_or(0)
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        items.get(self.below(items.len()))
    }
}

fn collect(directory: &Path, seeds: &mut Vec<(PathBuf, String)>) {
    for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, seeds);
        } else if path.extension().is_some_and(|found| found == "java")
            && let Ok(text) = std::fs::read_to_string(&path)
            && text.len() <= LARGEST_SEED
        {
            seeds.push((path, text));
        }
    }
}

fn pieces(text: &str) -> Vec<&str> {
    let Ok(lexed) = lexer::lex(text) else {
        return text.split_inclusive(char::is_whitespace).collect();
    };
    let mut ends: Vec<usize> = lexed
        .tokens
        .iter()
        .flat_map(|token| [token.start, token.end])
        .chain(
            lexed
                .comments
                .iter()
                .flat_map(|comment| [comment.start, comment.end]),
        )
        .map(|at| at as usize)
        .filter(|at| text.is_char_boundary(*at))
        .chain([0, text.len()])
        .collect();
    ends.sort_unstable();
    ends.dedup();
    ends.windows(2)
        .filter_map(|pair| text.get(*pair.first()?..*pair.last()?))
        .collect()
}

fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn mutate(random: &mut Random, text: &str, seeds: &[(PathBuf, String)]) -> String {
    let mut parts = pieces(text);
    let at = random.below(parts.len() + 1);
    match random.below(20) {
        0..=4 => {
            if let Some(piece) = random.pick(PIECES) {
                parts.insert(at, piece);
            }
        }
        5 | 6 => {
            let comment = *random
                .pick(&["/* k */", "// k\n", "/** k */", "\n// k\n", "/*\n k\n*/"])
                .unwrap_or(&"/* k */");
            parts.insert(at, comment);
        }
        7 => {
            if at < parts.len() {
                let count = 1 + random.below(4).min(parts.len() - at - 1);
                drop(parts.drain(at..at + count));
            }
        }
        8 => {
            let count = 1 + random.below(30);
            let copied: Vec<&str> = parts.iter().skip(at).take(count).copied().collect();
            let to = random.below(parts.len() + 1);
            let tail = parts.split_off(to);
            parts.extend(copied);
            parts.extend(tail);
        }
        9 => {
            let other = random.below(parts.len());
            if at < parts.len() {
                parts.swap(at, other);
            }
        }
        10 => {
            if let Some((_, donor)) = random.pick(seeds) {
                let donated = pieces(donor);
                let from = random.below(donated.len());
                let count = 1 + random.below(60);
                let tail = parts.split_off(at);
                parts.extend(donated.iter().skip(from).take(count).copied());
                parts.extend(tail);
            }
        }
        11 => {
            let mut rows = lines(text);
            if !rows.is_empty() {
                let row = random.below(rows.len());
                if random.below(2) == 0 {
                    _ = rows.remove(row);
                } else if let Some(line) = rows.get(row).copied() {
                    let to = random.below(rows.len());
                    rows.insert(to, line);
                }
            }
            return rows.concat();
        }
        12 => return text.replace("\r\n", "\n").replace('\n', "\r\n"),
        13 => {
            return match random.below(4) {
                0 => format!("\u{feff}{text}"),
                1 => text.trim_end().to_owned(),
                2 => text.replace("  ", "\t"),
                _ => text.replace('\n', " \n"),
            };
        }
        14 => {
            return lines(text)
                .iter()
                .map(|line| line.trim_start())
                .collect::<Vec<_>>()
                .join(if random.below(2) == 0 { "" } else { "  " });
        }
        15 => {
            return parts
                .iter()
                .filter(|part| !part.trim().is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(if random.below(2) == 0 { "\n" } else { " " });
        }
        16 => parts.truncate(at),
        17 => {
            let words = [
                "a_very_long_identifier_that_pushes_the_line_over_the_limit_of_the_style",
                "\"a very long string literal that cannot stay on one line of the output because it is too wide for it\" + ",
                "(a) + (b) * -c >>> 2 & d | e ^ f ? g : h -> i",
            ];
            if let Some(word) = random.pick(&words) {
                parts.insert(at, word);
            }
        }
        18 => {
            let depth = 1 + random.below(30);
            let (open, close) = *random
                .pick(&[
                    ("(", ")"),
                    ("{", "}"),
                    ("x(", ")"),
                    ("if (a) ", ""),
                    ("<", ">"),
                ])
                .unwrap_or(&("(", ")"));
            let tail = parts.split_off(at);
            parts.extend(std::iter::repeat_n(open, depth));
            let inner = 1 + random.below(8);
            parts.extend(tail.iter().take(inner).copied());
            parts.extend(std::iter::repeat_n(close, depth));
            parts.extend(tail.iter().skip(inner).copied());
        }
        _ => {
            let words: Vec<&str> = parts
                .iter()
                .copied()
                .filter(|part| part.chars().all(char::is_alphanumeric) && !part.is_empty())
                .collect();
            if let Some(word) = random.pick(&words).copied()
                && let Some(part) = parts.get_mut(at)
            {
                *part = word;
            }
        }
    }
    parts.concat()
}

fn whole_checkstyle() -> Option<checkstyle::project::Config> {
    let mut names: Vec<&str> = include_str!("../data/modules.txt")
        .lines()
        .filter_map(|line| line.split(' ').next())
        .collect();
    loop {
        let inner: String = names
            .iter()
            .map(|name| format!("<module name=\"{name}\"/>"))
            .collect();
        let doctype = "<!DOCTYPE module PUBLIC \
            \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \
            \"https://checkstyle.org/dtds/configuration_1_3.dtd\">";
        let xml = format!(
            "{doctype}<module name=\"Checker\"><module name=\"TreeWalker\">{inner}</module></module>"
        );
        let module = checkstyle::project::Module::parse(&xml)?;
        match checkstyle::project::Config::new(&module) {
            Ok(config) => return Some(config),
            Err(missing) => {
                let before = names.len();
                names.retain(|name| {
                    !missing
                        .iter()
                        .any(|gone| gone == name || gone.starts_with(&format!("{name}.")))
                });
                if names.len() == before {
                    println!("unexplained: {missing:?}");
                    return None;
                }
            }
        }
    }
}

fn whole_pmd() -> Option<pmd::project::Config> {
    let mut excluded: BTreeSet<String> = BTreeSet::new();
    loop {
        let excludes: String = excluded
            .iter()
            .map(|name| format!("<exclude name=\"{name}\"/>"))
            .collect();
        let references: String = CATEGORIES
            .iter()
            .map(|category| format!("<rule ref=\"category/java/{category}.xml\">{excludes}</rule>"))
            .collect();
        let xml = format!("<ruleset name=\"all\">{references}</ruleset>");
        let ruleset = pmd::project::Ruleset::parse(&xml)?;
        match pmd::project::Config::new(&ruleset) {
            Ok(config) => return Some(config),
            Err(missing) => {
                let before = excluded.len();
                excluded.extend(missing);
                if excluded.len() == before {
                    return None;
                }
            }
        }
    }
}

struct Rules {
    sun: Option<checkstyle::project::Config>,
    checkstyle: Option<checkstyle::project::Config>,
    pmd: Option<pmd::project::Config>,
}

impl Rules {
    fn lint(&self, text: &str) {
        let name = "src/main/java/a/A.java";
        drop(checkstyle::check(name, text));
        drop(pmd::check(name, text));
        for config in [&self.sun, &self.checkstyle].into_iter().flatten() {
            drop(config.check(name, text));
        }
        if let Some(config) = &self.pmd {
            drop(config.check(name, text));
        }
    }
}

#[derive(Default)]
struct Totals {
    cases: AtomicU64,
    parsed: AtomicU64,
    formatted: AtomicU64,
    refused: AtomicU64,
}

#[derive(Debug, Clone)]
struct Failure {
    signature: String,
    detail: String,
}

thread_local! {
    static PANIC: RefCell<String> = const { RefCell::new(String::new()) };
}

fn guarded<T>(what: &str, run: impl FnOnce() -> T) -> Result<T, Failure> {
    catch_unwind(AssertUnwindSafe(run)).map_err(|_| {
        let place = PANIC.with_borrow(Clone::clone);
        Failure {
            signature: format!(
                "panic in {what} at {}",
                place.lines().next().unwrap_or_default()
            ),
            detail: place,
        }
    })
}

fn formatting(source: &str, totals: Option<&Totals>) -> Result<(), Failure> {
    let parses = || lexer::lex(source).is_ok_and(|lexed| parser::parse(source, &lexed).is_ok());
    if guarded("parse", parses)? {
        if let Some(totals) = totals {
            _ = totals.parsed.fetch_add(1, Ordering::Relaxed);
        }
    } else {
        return Ok(());
    }
    for style in [Style::Google, Style::Aosp] {
        let options = Options {
            style,
            ..Options::default()
        };
        let once = match guarded("format", || rasp_java::format(source, &options))? {
            Ok(once) => once,
            Err(error) => {
                let unsafe_output = [
                    "formatting would change",
                    "cannot be formatted again",
                    "keeps changing it",
                ];
                if unsafe_output
                    .iter()
                    .any(|part| error.message.contains(part))
                {
                    return Err(Failure {
                        signature: format!("{style:?}: {}", error.message),
                        detail: error.message,
                    });
                }
                if let Some(totals) = totals {
                    _ = totals.refused.fetch_add(1, Ordering::Relaxed);
                }
                continue;
            }
        };
        if let Some(totals) = totals {
            _ = totals.formatted.fetch_add(1, Ordering::Relaxed);
        }
        match guarded("second format", || rasp_java::format(&once, &options))? {
            Ok(twice) if twice == once => {}
            Ok(twice) => {
                return Err(Failure {
                    signature: format!("{style:?}: a second run changes the file"),
                    detail: format!("first {once:?}\nsecond {twice:?}"),
                });
            }
            Err(error) => {
                return Err(Failure {
                    signature: format!("{style:?}: refuses its own output: {}", error.message),
                    detail: format!("first {once:?}\n{}", error.message),
                });
            }
        }
    }
    Ok(())
}

fn examine(source: &str, rules: &Rules, totals: Option<&Totals>) -> Result<(), Failure> {
    formatting(source, totals)?;
    guarded("lint", || rules.lint(source))
}

fn smallest(source: &str, signature: &str, rules: &Rules) -> String {
    let fails = |text: &str| {
        examine(text, rules, None).is_err_and(|failure| failure.signature == signature)
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut best = source.to_owned();
    let splits: [fn(&str) -> Vec<&str>; 2] = [lines, pieces];
    for split in splits {
        let mut size = split(&best).len() / 2;
        while size > 0 && Instant::now() < deadline {
            let mut start = 0;
            while start < split(&best).len() && Instant::now() < deadline {
                let mut parts = split(&best);
                let end = parts.len().min(start + size);
                drop(parts.drain(start..end));
                let shorter = parts.concat();
                if fails(&shorter) {
                    best = shorter;
                } else {
                    start = end;
                }
            }
            size /= 2;
        }
    }
    best
}

fn number(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

#[test]
fn mutated_java_never_crashes_or_changes_on_a_second_run() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let folder = std::env::var_os("RASP_JAVA_FUZZ_SEEDS")
        .map_or_else(|| manifest.join("tests"), PathBuf::from);
    let mut seeds = Vec::new();
    collect(&folder, &mut seeds);
    seeds.sort();
    assert!(
        !seeds.is_empty(),
        "no java files under {}",
        folder.display()
    );
    let usual: Vec<(PathBuf, String)> = seeds
        .iter()
        .filter(|(_, text)| text.len() <= USUAL_SEED)
        .cloned()
        .collect();
    let rules = Rules {
        sun: checkstyle::project::Config::with_files(&checkstyle::project::Module::sun(), &|_| {
            None
        })
        .ok(),
        checkstyle: whole_checkstyle(),
        pmd: whole_pmd(),
    };
    assert!(rules.sun.is_some(), "the sun rules load");
    assert!(rules.checkstyle.is_some(), "all checkstyle rules load");
    assert!(rules.pmd.is_some(), "all PMD rules load");
    let seconds = number("RASP_JAVA_FUZZ_SECONDS");
    let seed = number("RASP_JAVA_FUZZ_SEED").unwrap_or(1);
    let threads = number("RASP_JAVA_FUZZ_THREADS")
        .and_then(|threads| usize::try_from(threads).ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, std::num::NonZero::get));
    let deadline = seconds.map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let totals = Totals::default();
    let failures: Mutex<BTreeMap<String, (String, Failure)>> = Mutex::default();
    let out = std::env::var_os("RASP_JAVA_FUZZ_OUT").map_or_else(
        || Path::new(env!("CARGO_TARGET_TMPDIR")).join("java-fuzz"),
        PathBuf::from,
    );
    std::panic::set_hook(Box::new(|info| {
        PANIC.set(format!(
            "{} {}",
            info.location().map(ToString::to_string).unwrap_or_default(),
            info.payload_as_str().unwrap_or_default()
        ));
    }));
    let worker = |index: usize| {
        let current = out.join(format!("current-{index}.java"));
        loop {
            let case = totals.cases.fetch_add(1, Ordering::Relaxed);
            let is_done = deadline.map_or(case >= SMOKE_CASES, |end| Instant::now() >= end);
            if is_done {
                _ = totals.cases.fetch_sub(1, Ordering::Relaxed);
                break;
            }
            let mut random = Random(
                (seed ^ 0x9e37_79b9_7f4a_7c15)
                    .wrapping_mul(u64::try_from(case).unwrap_or(0) * 2 + 0x2545_f491_4f6c_dd1d)
                    | 1,
            );
            let pool = if random.below(20) == 0 || usual.is_empty() {
                &seeds
            } else {
                &usual
            };
            let Some((path, original)) = random.pick(pool) else {
                break;
            };
            let mut source = original.clone();
            for _ in 0..random.below(5) {
                source = mutate(&mut random, &source, pool);
            }
            if source.len() > LARGEST_SEED * 2 {
                continue;
            }
            drop(std::fs::write(&current, &source));
            let Err(failure) = examine(&source, &rules, Some(&totals)) else {
                continue;
            };
            let is_new = failures
                .lock()
                .is_ok_and(|known| !known.contains_key(&failure.signature));
            if !is_new {
                continue;
            }
            let small = smallest(&source, &failure.signature, &rules);
            let mut hasher = DefaultHasher::new();
            failure.signature.hash(&mut hasher);
            let file = out.join(format!("{:016x}.java", hasher.finish()));
            drop(std::fs::create_dir_all(&out));
            drop(std::fs::write(&file, &small));
            drop(std::fs::write(
                file.with_extension("txt"),
                format!(
                    "{}\nfrom {}\n{}",
                    failure.signature,
                    path.display(),
                    failure.detail
                ),
            ));
            if let Ok(mut known) = failures.lock() {
                _ = known
                    .entry(failure.signature.clone())
                    .or_insert((small, failure));
            }
        }
    };
    drop(std::fs::create_dir_all(&out));
    let started = Instant::now();
    std::thread::scope(|scope| {
        for index in 0..threads {
            let worker = &worker;
            let spawned = std::thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, move || worker(index));
            assert!(spawned.is_ok(), "cannot start a fuzz thread");
        }
    });
    drop(std::panic::take_hook());
    for index in 0..threads {
        drop(std::fs::remove_file(
            out.join(format!("current-{index}.java")),
        ));
    }
    let known = failures.into_inner().unwrap_or_default();
    println!(
        "seeds {} cases {} parsed {} formatted {} refused {} failures {} threads {threads} wall seconds {} cpu seconds about {}",
        seeds.len(),
        totals.cases.load(Ordering::Relaxed),
        totals.parsed.load(Ordering::Relaxed),
        totals.formatted.load(Ordering::Relaxed),
        totals.refused.load(Ordering::Relaxed),
        known.len(),
        started.elapsed().as_secs(),
        started.elapsed().as_secs() * u64::try_from(threads).unwrap_or(1),
    );
    let report: Vec<String> = known
        .values()
        .map(|(source, failure)| format!("{}\n{source:?}", failure.signature))
        .collect();
    assert!(
        report.is_empty(),
        "saved in {}\n{}",
        out.display(),
        report.join("\n\n")
    );
}
