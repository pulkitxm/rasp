use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use proptest::sample::Index;
use proptest::test_runner::{Config, RngSeed, TestError, TestRunner};

const BATCH: usize = 48;
const LONGEST_SEED: usize = 8000;
const SEED_DIRECTORIES: &[&str] = &[
    "tests/fixtures",
    "site/src",
    "docs",
    "crates/rasp-java/tests/fixtures",
];
const SAVED: &str = "tests/fixtures/fuzz";
const MINUTES: &str = "RASP_FUZZ_MINUTES";
const CASES_PER_ROUND: u32 = 20;
const STRICT_PARSERS: &[&str] = &[".js", ".ts", ".tsx"];
const LINE_COMMENTS: &[&str] = &[
    "js", "ts", "tsx", "scss", "less", "json5", "go", "rs", "swift", "dart", "proto",
];
const PIECES: &[&str] = &[
    "\u{e9}",
    "\u{65e5}\u{672c}",
    "\u{1f469}\u{200d}\u{1f467}",
    "\u{a0}",
    "\u{200b}",
    "\u{2028}",
    "\u{feff}",
    "\u{3000}",
    "\u{ad}",
    "\t",
    "\u{c}",
    "\\",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "<",
    ">",
    "\"",
    "'",
    "`",
    ";",
    ",",
    ":",
    "=",
    "*",
    "#",
    "-",
    "|",
    "&",
    "@",
    "$",
    "/",
    "\n",
    "\n\n",
    " ",
];

static SEEDS: LazyLock<Vec<(PathBuf, String)>> = LazyLock::new(|| {
    let mut seeds = Vec::new();
    for directory in SEED_DIRECTORIES {
        collect(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join(directory),
            &mut seeds,
        );
    }
    seeds.extend(kotlin_samples());
    seeds.sort();
    seeds
});

fn kotlin_samples() -> Vec<(PathBuf, String)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kotlin");
    let mut samples = Vec::new();
    for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
        let sources = text
            .split("\n== ")
            .filter_map(|sample| sample.split_once('\n'));
        for (header, source) in sources {
            let name = header.rsplit(' ').next().unwrap_or_default();
            samples.push((PathBuf::from(name), source.to_owned()));
        }
    }
    samples
}

fn collect(directory: &Path, seeds: &mut Vec<(PathBuf, String)>) {
    for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, seeds);
        } else if let Ok(text) = std::fs::read_to_string(&path)
            && text.len() <= LONGEST_SEED
        {
            seeds.push((path, text));
        }
    }
}

#[derive(Debug, Clone)]
enum Change {
    Comment(Index, u16),
    LineComment(Index, u16),
    Insert(Index, Index),
    RemoveToken(Index),
    SwapTokens(Index, Index),
    RemoveLine(Index),
    RepeatLine(Index, Index),
    Join(Index, Index),
    Truncate(Index),
    Nest(u8),
    CarriageReturns,
    NoFinalNewline,
}

#[derive(Debug, Clone)]
struct Case {
    seed: Index,
    window: Option<(Index, u8)>,
    changes: Vec<Change>,
}

fn change() -> impl Strategy<Value = Change> {
    let at = any::<Index>;
    prop_oneof![
        6 => (at(), 1000..9999_u16).prop_map(|(place, number)| Change::Comment(place, number)),
        3 => (at(), 1000..9999_u16).prop_map(|(place, number)| Change::LineComment(place, number)),
        4 => (at(), at()).prop_map(|(place, piece)| Change::Insert(place, piece)),
        2 => at().prop_map(Change::RemoveToken),
        2 => (at(), at()).prop_map(|(one, other)| Change::SwapTokens(one, other)),
        2 => at().prop_map(Change::RemoveLine),
        2 => (at(), at()).prop_map(|(from, to)| Change::RepeatLine(from, to)),
        1 => (at(), at()).prop_map(|(seed, place)| Change::Join(seed, place)),
        1 => at().prop_map(Change::Truncate),
        1 => (1..40_u8).prop_map(Change::Nest),
        1 => Just(Change::CarriageReturns),
        1 => Just(Change::NoFinalNewline),
    ]
}

fn case() -> impl Strategy<Value = Case> {
    (
        any::<Index>(),
        proptest::option::weighted(0.75, (any::<Index>(), 1..40_u8)),
        proptest::collection::vec(change(), 0..4),
    )
        .prop_map(|(seed, window, changes)| Case {
            seed,
            window,
            changes,
        })
}

struct Language {
    name: &'static str,
    extension: &'static str,
    comment: (&'static str, &'static str),
    nest: (&'static str, &'static str),
}

impl Language {
    fn seeds(&self) -> Vec<&'static str> {
        SEEDS
            .iter()
            .filter(|(path, _)| {
                path.extension()
                    .is_some_and(|found| found == self.extension)
            })
            .map(|(_, text)| text.as_str())
            .collect()
    }

    fn build(&self, case: &Case, seeds: &[&str]) -> String {
        let mut text = (*case.seed.get(seeds)).to_owned();
        if let Some((start, length)) = &case.window {
            let lines: Vec<&str> = text.split_inclusive('\n').collect();
            if !lines.is_empty() {
                let start = start.index(lines.len());
                let end = lines.len().min(start + usize::from(*length));
                text = lines.get(start..end).unwrap_or_default().concat();
            }
        }
        for change in &case.changes {
            text = self.apply(change, &text, seeds);
        }
        text
    }

    fn apply(&self, change: &Change, text: &str, seeds: &[&str]) -> String {
        let mut tokens = tokens(text);
        let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
        match change {
            Change::Comment(place, number) => {
                let comment = format!("{}k{number}k{}", self.comment.0, self.comment.1);
                tokens.insert(place.index(tokens.len() + 1), &comment);
                return tokens.concat();
            }
            Change::LineComment(place, number) => {
                let (open, close) = if LINE_COMMENTS.contains(&self.extension) {
                    ("// ", "\n")
                } else {
                    self.comment
                };
                let comment = format!("{open}k{number}k{close}");
                tokens.insert(place.index(tokens.len() + 1), &comment);
                return tokens.concat();
            }
            Change::Insert(place, piece) => {
                tokens.insert(place.index(tokens.len() + 1), piece.get(PIECES));
            }
            Change::RemoveToken(place) if !tokens.is_empty() => {
                _ = tokens.remove(place.index(tokens.len()));
            }
            Change::SwapTokens(one, other) if !tokens.is_empty() => {
                let length = tokens.len();
                tokens.swap(one.index(length), other.index(length));
            }
            Change::RemoveLine(place) if !lines.is_empty() => {
                _ = lines.remove(place.index(lines.len()));
                return lines.concat();
            }
            Change::RepeatLine(from, to) if !lines.is_empty() => {
                lines.insert(to.index(lines.len()), from.get(&lines.clone()));
                return lines.concat();
            }
            Change::Join(seed, place) => {
                lines.insert(place.index(lines.len() + 1), seed.get(seeds));
                return lines.concat();
            }
            Change::Truncate(place) => tokens.truncate(place.index(tokens.len() + 1)),
            Change::Nest(depth) => {
                let depth = usize::from(*depth);
                return format!(
                    "{}{text}{}",
                    self.nest.0.repeat(depth),
                    self.nest.1.repeat(depth)
                );
            }
            Change::CarriageReturns => return text.replace("\r\n", "\n").replace('\n', "\r\n"),
            Change::NoFinalNewline => return text.trim_end().to_owned(),
            Change::RemoveToken(_)
            | Change::SwapTokens(..)
            | Change::RemoveLine(_)
            | Change::RepeatLine(..) => {}
        }
        tokens.concat()
    }
}

fn tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = 0;
    let kind = |c: char| (c.is_alphanumeric() || c == '_', c.is_whitespace());
    let mut previous = None;
    for (at, c) in text.char_indices() {
        let current = kind(c);
        if previous.is_some_and(|before| before != current || current == (false, false)) {
            tokens.push(text.get(start..at).unwrap_or_default());
            start = at;
        }
        previous = Some(current);
    }
    if start < text.len() {
        tokens.push(text.get(start..).unwrap_or_default());
    }
    tokens
}

struct Run {
    report: String,
    refused: HashSet<usize>,
    unreadable: HashSet<usize>,
    texts: Vec<String>,
}

fn fmt(directory: &Path, names: &[String]) -> Result<Run, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(directory)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .map_err(|error| error.to_string())?;
    let report = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let crashed = report
        .lines()
        .any(|line| line.contains("panicked at") && !line.contains("registry"));
    if crashed || !matches!(output.status.code(), Some(0 | 2)) {
        return Err(format!("rasp fmt ended with {}\n{report}", output.status));
    }
    let reported = |matches: fn(&str) -> bool| {
        names
            .iter()
            .enumerate()
            .filter(|(_, name)| {
                report
                    .lines()
                    .any(|line| line.contains(name.as_str()) && matches(line))
            })
            .map(|(index, _)| index)
            .collect()
    };
    let refused = reported(|line| {
        !line.starts_with("formatted") && !line.ends_with("so that code stays as written")
    });
    let unreadable = reported(|line| line.contains("could not be formatted again"));
    let texts = names
        .iter()
        .map(|name| {
            std::fs::read_to_string(directory.join(name)).map_err(|error| error.to_string())
        })
        .collect::<Result<_, _>>()?;
    Ok(Run {
        report,
        refused,
        unreadable,
        texts,
    })
}

fn in_comments(text: &str, marker: &str) -> usize {
    text.split_inclusive(marker)
        .filter_map(|piece| piece.strip_suffix(marker))
        .filter(|before| !is_in_a_closing_tag(before))
        .count()
}

fn is_in_a_closing_tag(before: &str) -> bool {
    before.rsplit_once("</").is_some_and(|(_, name)| {
        name.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.' | '$'))
    })
}

fn attributes(name: &str, text: &str, marker: &str) -> usize {
    if Path::new(name).extension() != Some("swift".as_ref()) {
        return 0;
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    text.split_inclusive(marker)
        .filter_map(|piece| piece.strip_suffix(marker))
        .filter(|before| before.trim_end_matches(is_word).ends_with('@'))
        .count()
}

#[test]
fn an_attribute_named_like_a_marker_is_no_second_comment() {
    let count = |name, text| in_comments(text, "k1000k") - attributes(name, text, "k1000k");
    let once = "@k1000k var a: T\n@k1000k var b = nil\n";
    assert_eq!(count("a.swift", once), 0);
    assert_eq!(count("a.ts", once), 2);
    assert_eq!(count("a.swift", "/* k1000k */ @a var b // k1000k\n"), 2);
}

#[test]
fn the_end_of_a_tag_named_like_a_marker_is_no_second_comment() {
    let once = "<p><k1000k></k1000k></p>";
    assert_eq!(in_comments("<p><k1000k></p>", "k1000k"), 1);
    assert_eq!(in_comments(once, "k1000k"), 1);
    assert_eq!(in_comments("<ik1000k></ik1000k>", "k1000k"), 1);
    assert_eq!(in_comments("<$ik1000k></$ik1000k>", "k1000k"), 1);
    assert_eq!(in_comments("<b></b>k1000k<!-- k1000k -->", "k1000k"), 2);
    assert_eq!(in_comments("<!-- k1000k --><!-- k1000k -->", "k1000k"), 2);
}

fn problem(names: &[String], sources: &[String]) -> Result<Option<(usize, String)>, String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    std::fs::create_dir_all(directory.path().join(".git")).map_err(|error| error.to_string())?;
    for (name, source) in names.iter().zip(sources) {
        std::fs::write(directory.path().join(name), source).map_err(|error| error.to_string())?;
    }
    let first = fmt(directory.path(), names)?;
    let second = fmt(directory.path(), names)?;
    for (index, source) in sources.iter().enumerate() {
        let (Some(once), Some(twice)) = (first.texts.get(index), second.texts.get(index)) else {
            return Err("a file is missing".to_owned());
        };
        let refused = first.refused.contains(&index);
        let found = if refused && once != source {
            Some("rasp refused the file but changed it")
        } else if first.unreadable.contains(&index)
            && STRICT_PARSERS.iter().any(|end| names[index].ends_with(end))
        {
            Some("rasp cannot read the text it would write")
        } else if !refused && second.refused.contains(&index) {
            Some("rasp refuses its own output")
        } else if once != twice {
            Some("a second run changed the file again")
        } else if markers(source).any(|marker| is_gone(&names[index], once, marker)) {
            Some("a comment is gone")
        } else if markers(source).any(|marker| {
            let copies = |text| in_comments(text, marker) - attributes(&names[index], text, marker);
            copies(once) > copies(source)
        }) {
            Some("a comment is printed twice")
        } else {
            None
        };
        if let Some(found) = found {
            let report = if first.refused.contains(&index) {
                &first.report
            } else {
                &second.report
            };
            return Ok(Some((
                index,
                format!("{found}\nsource {source:?}\nfirst  {once:?}\nsecond {twice:?}\n{report}"),
            )));
        }
    }
    Ok(None)
}

fn splits_strings(name: &str) -> bool {
    [".c", ".cpp", ".h", ".m", ".mm"]
        .iter()
        .any(|end| name.ends_with(end))
}

fn joined(text: &str) -> String {
    let mut whole = String::new();
    let mut rest = text;
    while let Some((before, behind)) = rest.split_once('"') {
        whole.push_str(before);
        rest = next_piece(behind)
            .or_else(|| next_raw_piece(&mut whole, behind))
            .unwrap_or_else(|| {
                whole.push('"');
                behind
            });
    }
    whole + rest
}

fn next_piece(behind: &str) -> Option<&str> {
    if let Some(next) = behind.strip_prefix(')') {
        return over_blanks(next).strip_prefix("_T(\"");
    }
    let next = over_blanks(behind);
    ["", "@", "L", "u8", "u", "U"]
        .iter()
        .find_map(|prefix| next.strip_prefix(prefix)?.strip_prefix('"'))
}

fn next_raw_piece<'a>(before: &mut String, behind: &'a str) -> Option<&'a str> {
    let end = before.rfind(')')?;
    let delimiter = before.get(end + 1..)?;
    let next = over_blanks(behind);
    let next = ["R", "LR", "u8R", "uR", "UR"]
        .iter()
        .find_map(|prefix| next.strip_prefix(prefix)?.strip_prefix('"'))?;
    let next = next.strip_prefix(delimiter)?.strip_prefix('(')?;
    before.truncate(end);
    Some(next)
}

fn over_blanks(text: &str) -> &str {
    let mut rest = text.trim_start();
    while let Some(next) = rest.strip_prefix('\\')
        && next.starts_with(['\n', '\r'])
    {
        rest = next.trim_start();
    }
    rest
}

#[test]
fn the_pieces_of_a_broken_string_are_joined() {
    for (text, whole) in [
        ("a(\"* \" \"k1000\"\n  \"k*/b\");", "a(\"* k1000k*/b\");"),
        ("\"* k10\" \\\n  \"00k\"", "\"* k1000k\""),
        ("\"* k10\" \\\r\n  \"00k\"", "\"* k1000k\""),
        ("@\"* \"\n  @\"k1000\"\n  @\"k*/b\":", "@\"* k1000k*/b\":"),
        ("@\"* k1000\" \"k\"", "@\"* k1000k\""),
        ("L\"* k10\" L\"00k\"", "L\"* k1000k\""),
        ("u8\"* k10\"\nu8\"00k\"", "u8\"* k1000k\""),
        ("u\"* k10\" u\"00k\"", "u\"* k1000k\""),
        ("U\"* k10\" U\"00k\"", "U\"* k1000k\""),
        ("_T(\"* k10\")\n_T(\"00k\")", "_T(\"* k1000k\")"),
        ("R\"(* k10)\" R\"(00k)\"", "R\"(* k1000k)\""),
        ("u8R\"a(* k10)a\"\nu8R\"a(00k)a\"", "u8R\"a(* k1000k)a\""),
    ] {
        assert_eq!(joined(text), whole, "{text}");
    }
}

#[test]
fn only_the_pieces_of_a_string_are_joined() {
    for text in [
        "k10 00k",
        "\"k10\", \"00k\"",
        "\"k10\" a \"00k\"",
        "@\"k10\" - @\"00k\"",
        "k10 \\\n00k",
        "f(\"k10\") f(\"00k\")",
        "\"k10\\00k\"",
        "R\"a(k10)a\" R\"b(00k)b\"",
        "R\"(k10)\" + R\"(00k)\"",
    ] {
        assert_eq!(joined(text), text);
    }
}

fn is_gone(name: &str, once: &str, marker: &str) -> bool {
    !(once.contains(marker) || splits_strings(name) && joined(once).contains(marker))
}

#[test]
fn a_comment_lost_beside_a_broken_string_is_gone() {
    for (name, prefix) in [
        ("a.c", ""),
        ("a.h", "u8"),
        ("a.cpp", "L"),
        ("a.m", "@"),
        ("a.mm", "@"),
    ] {
        let broken = format!("a({prefix}\"* k10\"\n  {prefix}\"00k\");\n");
        let kept = format!("/* k2000k */\n{broken}");
        assert!(!is_gone(name, &kept, "k1000k"), "{name}");
        assert!(!is_gone(name, &kept, "k2000k"), "{name}");
        assert!(!is_gone(name, &broken, "k1000k"), "{name}");
        assert!(is_gone(name, &broken, "k2000k"), "{name}");
    }
    assert!(is_gone("a.js", "a(\"* k10\" \"00k\")", "k1000k"));
}

fn markers(source: &str) -> impl Iterator<Item = &str> {
    source.match_indices('k').filter_map(|(at, _)| {
        let in_closing_tag = source.get(..at)?.rsplit_once("</");
        if in_closing_tag.is_some_and(|(_, tag)| !tag.contains('>')) {
            return None;
        }
        let in_import = source.get(..at)?.rsplit_once("import ");
        let in_name = |c: char| c.is_alphanumeric() || " ._".contains(c);
        if in_import.is_some_and(|(_, name)| name.chars().all(in_name)) {
            return None;
        }
        let marker = source.get(at..at + 6)?;
        let digits = marker.strip_prefix('k')?.strip_suffix('k')?;
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then_some(marker)
    })
}

fn fuzz(language: &Language) {
    let seeds = language.seeds();
    assert!(!seeds.is_empty(), "no seeds for {}", language.extension);
    let names: Vec<String> = (0..BATCH)
        .map(|index| format!("f{index}x.{}", language.extension))
        .collect();
    let defaults = Config::default();
    let cases = std::env::var_os("PROPTEST_CASES").map_or(4, |_| defaults.cases);
    let first_seed = match defaults.rng_seed {
        RngSeed::Random => 1,
        RngSeed::Fixed(seed) => seed,
    };
    let Some(limit) = time_limit() else {
        run_cases(language, &seeds, &names, cases, first_seed);
        return;
    };
    let start = Instant::now();
    let mut rounds = 0;
    while start.elapsed() < limit {
        run_cases(
            language,
            &seeds,
            &names,
            CASES_PER_ROUND,
            first_seed.wrapping_add(rounds),
        );
        rounds += 1;
    }
    writeln!(
        std::io::stderr(),
        "{}: {rounds} rounds of {CASES_PER_ROUND} batches in {} s, first seed {first_seed}",
        language.extension,
        start.elapsed().as_secs()
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

fn time_limit() -> Option<Duration> {
    let minutes = std::env::var(MINUTES).ok()?;
    let minutes: u64 = minutes
        .parse()
        .unwrap_or_else(|error| panic!("{MINUTES}={minutes}: {error}"));
    assert!(minutes > 0, "{MINUTES} must be at least 1");
    Some(Duration::from_secs(minutes * 60))
}

fn run_cases(language: &Language, seeds: &[&str], names: &[String], cases_per_run: u32, seed: u64) {
    let config = Config {
        cases: cases_per_run.div_ceil(match language.extension {
            "sql" => 10,
            "mm" | "go" | "rs" | "swift" | "dart" | "tf" | "proto" | "php" | "rb" => 4,
            _ => 1,
        }),
        rng_seed: RngSeed::Fixed(seed),
        failure_persistence: None,
        max_shrink_iters: 2000,
        ..Config::default()
    };
    let batch = proptest::collection::vec(case(), 1..=BATCH);
    let outcome = TestRunner::new(config).run(&batch, |cases| {
        let sources: Vec<String> = cases
            .iter()
            .map(|case| language.build(case, seeds))
            .collect();
        match problem(&names[..sources.len()], &sources) {
            Ok(None) => Ok(()),
            Ok(Some((_, message))) | Err(message) => Err(TestCaseError::fail(message)),
        }
    });
    let again = format!(
        "again: PROPTEST_CASES={cases_per_run} PROPTEST_RNG_SEED={seed} cargo test --test fuzz_fmt -- --exact {}",
        language.name
    );
    let Err(TestError::Fail(reason, cases)) = outcome else {
        outcome.unwrap_or_else(|error| panic!("{error}\n{again}"));
        return;
    };
    let sources: Vec<String> = cases
        .iter()
        .map(|case| language.build(case, seeds))
        .collect();
    let failing = sources
        .iter()
        .find(|source| failure(&names[0], source).is_some());
    let Some(source) = failing else {
        panic!("{reason}\nonly these files together: {sources:?}\n{again}");
    };
    let (source, message) = smallest(&names[0], source);
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fuzz");
    std::fs::create_dir_all(&directory).unwrap_or_else(|error| panic!("{error}"));
    let path = directory.join(format!("found.{}", language.extension));
    std::fs::write(&path, source).unwrap_or_else(|error| panic!("{error}"));
    panic!(
        "{message}\n{again}\nsaved as {}, keep it in {SAVED} once it is fixed",
        path.display()
    );
}

fn failure(name: &str, source: &str) -> Option<String> {
    problem(&[name.to_owned()], &[source.to_owned()])
        .map_or_else(Some, |found| found.map(|(_, message)| message))
}

fn smallest(name: &str, source: &str) -> (String, String) {
    let mut best = source.to_owned();
    let mut message = failure(name, source).unwrap_or_default();
    let splits: [fn(&str) -> Vec<&str>; 2] = [|text| text.split_inclusive('\n').collect(), tokens];
    for split in splits {
        let mut size = split(&best).len();
        while size > 0 {
            let mut start = 0;
            while start < split(&best).len() {
                let mut parts = split(&best);
                let end = parts.len().min(start + size);
                parts.drain(start..end).for_each(drop);
                let shorter = parts.concat();
                match failure(name, &shorter) {
                    Some(why) => (best, message) = (shorter, why),
                    None => start = end,
                }
            }
            size /= 2;
        }
    }
    (best, message)
}

macro_rules! languages {
    ($($name:ident $extension:literal ($open:literal $close:literal) ($left:literal $right:literal);)*) => {
        $(
            #[test]
            fn $name() {
                fuzz(&Language {
                    name: stringify!($name),
                    extension: $extension,
                    comment: ($open, $close),
                    nest: ($left, $right),
                });
            }
        )*
    };
}

languages! {
    markdown "md" ("<!-- " " -->") ("> " "");
    javascript "js" ("/* " " */") ("{" "}");
    typescript "ts" ("/* " " */") ("(" ")");
    tsx "tsx" ("/* " " */") ("(" ")");
    css "css" ("/* " " */") ("@media print{" "}");
    scss "scss" ("/* " " */") ("a{" "}");
    less "less" ("/* " " */") ("a{" "}");
    html "html" ("\n<!-- " " -->\n") ("<div>" "</div>");
    vue "vue" ("\n<!-- " " -->\n") ("<div>" "</div>");
    svelte "svelte" ("\n<!-- " " -->\n") ("<div>" "</div>");
    handlebars "hbs" ("{{! " " }}") ("<div>" "</div>");
    astro "astro" ("\n<!-- " " -->\n") ("<div>" "</div>");
    yaml "yaml" (" # " "\n") ("- " "");
    toml "toml" (" # " "\n") ("a = [\n" "]\n");
    json "json" ("" "") ("[" "]");
    python "py" ("  # " "\n") ("(" ")");
    notebook "ipynb" ("" "") ("[" "]");
    kotlin "kt" ("/* " " */") ("(" ")");
    sql "sql" ("/* " " */") ("(" ")");
    c "c" ("/* " " */") ("{" "}");
    cpp "cpp" ("/* " " */") ("namespace a {" "}");
    header "h" ("/* " " */") ("(" ")");
    java "java" ("/* " " */") ("{" "}");
    objective_c "mm" ("/* " " */") ("{" "}");
    graphql "graphql" (" # " "\n") ("query { a " "}");
    mdx "mdx" ("{/* " " */}") ("> " "");
    json5 "json5" ("/* " " */") ("[" "]");
    go "go" ("/* " " */") ("func a() {\n" "\n}");
    rust "rs" ("/* " " */") ("mod a {" "}");
    swift "swift" ("/* " " */") ("struct A {" "}");
    dart "dart" ("/* " " */") ("a() {" "}");
    terraform "tf" ("/* " " */") ("a {\n" "\n}\n");
    protobuf "proto" ("/* " " */") ("message A {" "}");
    php "php" ("/* " " */") ("{" "}");
    ruby "rb" (" # " "\n") ("begin\n" "\nend\n");
}

#[test]
fn saved_cases_stay_fixed() {
    let mut saved = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(SAVED),
        &mut saved,
    );
    saved.sort();
    assert_ne!(saved, []);
    let (names, sources): (Vec<String>, Vec<String>) = saved
        .into_iter()
        .enumerate()
        .map(|(index, (path, source))| {
            let extension = path.extension().unwrap_or_default().to_string_lossy();
            (format!("f{index}x.{extension}"), source)
        })
        .unzip();
    match problem(&names, &sources) {
        Ok(None) => {}
        Ok(Some((_, message))) | Err(message) => panic!("{message}"),
    }
}

type Settings = (
    &'static str,
    &'static [&'static str],
    (&'static str, &'static str),
    &'static str,
);

const SETTINGS: &[Settings] = &[
    (
        "rasp.toml",
        &["check"],
        ("[", "]"),
        "[files]\nexclude = [\"b/**\"]\n[lint.rules]\nno-var = \"off\"\n[fmt.shell]\nindent = 2\n",
    ),
    (
        ".prettierrc",
        &["fmt", "--check"],
        ("- ", ""),
        "semi: false\noverrides:\n  - files: [\"*.ts\", \"b/*\"]\n    options: { tabWidth: 4 }\n",
    ),
    (
        "biome.json",
        &["fmt", "--check"],
        ("[", "]"),
        "{\"formatter\":{\"indentStyle\":\"space\",\"lineWidth\":90},\"files\":{\"includes\":[\"**\",\"!b\"]},\"overrides\":[{\"includes\":[\"*.ts\"]}]}",
    ),
    (
        ".oxfmtrc.json",
        &["fmt", "--check"],
        ("[", "]"),
        "{\"printWidth\":90,\"sortImports\":{\"groups\":[\"builtin\",[\"parent\",\"index\"]]},\"ignorePatterns\":[\"b\"]}",
    ),
    (
        ".editorconfig",
        &["fmt", "--check"],
        ("[", "]"),
        "root = true\n[*.{js,ts}]\nindent_style = space\nindent_size = 4\n[b/{1..3}/**]\nmax_line_length = off\n",
    ),
    (
        ".oxlintrc.json",
        &["lint"],
        ("[", "]"),
        "{\"plugins\":[\"react\"],\"rules\":{\"no-var\":[\"error\",{\"a\":1}]},\"overrides\":[{\"files\":[\"*.ts\"],\"rules\":{}}],\"env\":{\"browser\":true}}",
    ),
    (
        ".eslintrc.json",
        &["config", "migrate", "--dry-run"],
        ("[", "]"),
        "{\"root\":true,\"extends\":[\"eslint:recommended\"],\"rules\":{\"eqeqeq\":[2,\"always\"]},\"overrides\":[{\"files\":\"*.ts\",\"rules\":{}}]}",
    ),
    (
        "ruff.toml",
        &["check"],
        ("[", "]"),
        "line-length = 90\n[lint]\nselect = [\"E\", \"F\"]\n[lint.per-file-ignores]\n\"a.py\" = [\"F401\"]\n[format]\nquote-style = \"single\"\n",
    ),
    (
        ".clang-format",
        &["fmt", "--check"],
        ("- ", ""),
        "BasedOnStyle: Google\nIndentWidth: 4\nIncludeCategories:\n  - Regex: '^<'\n    Priority: 1\n---\nLanguage: Cpp\nColumnLimit: 90\n",
    ),
    (
        ".rubocop.yml",
        &["fmt", "--check"],
        ("- ", ""),
        "AllCops:\n  TargetRubyVersion: 3.3\n  Exclude: ['b/**/*']\nLayout/LineLength:\n  Max: 90\nStyle/StringLiterals:\n  Enabled: false\n",
    ),
    (
        ".swift-format",
        &["fmt", "--check"],
        ("[", "]"),
        "{\"version\":1,\"indentation\":{\"spaces\":4},\"lineLength\":90,\"rules\":{\"NoBlockComments\":false}}",
    ),
    (
        "analysis_options.yaml",
        &["lint"],
        ("- ", ""),
        "include: package:lints/core.yaml\nanalyzer:\n  exclude: [b/**]\n  errors:\n    unused_import: ignore\nformatter:\n  page_width: 90\n",
    ),
    (
        "tsconfig.json",
        &["deadcode"],
        ("[", "]"),
        "{\"extends\":[\"./b.json\"],\"compilerOptions\":{\"baseUrl\":\".\",\"paths\":{\"@/*\":[\"b/*\"]}},\"include\":[\"**/*\"],\"references\":[{\"path\":\"./b\"}]}",
    ),
    (
        "package.json",
        &["deadcode"],
        ("[", "]"),
        "{\"name\":\"a\",\"main\":\"a.js\",\"exports\":{\".\":\"./a.js\"},\"bin\":{\"a\":\"a.js\"},\"workspaces\":[\"b/*\"],\"scripts\":{\"a\":\"node a.js && tsc\"},\"dependencies\":{\"b\":\"^1\"}}",
    ),
    (
        "knip.json",
        &["deadcode"],
        ("[", "]"),
        "{\"entry\":[\"a.js!\"],\"project\":[\"**/*.ts\"],\"ignoreDependencies\":[\"b\"],\"workspaces\":{\"b/*\":{\"entry\":\"a.ts\"}}}",
    ),
];

const CODE: &[(&str, &str)] = &[
    ("a.js", "var a = require('b')\n"),
    ("a.ts", "export const a: number = 1\n"),
    ("a.py", "import os\nx = {'a': 1}\n"),
    ("a.cpp", "int main(){return 0;}\n"),
    ("a.rb", "x = { 'a' => 1 }\n"),
    ("a.swift", "let a=1\n"),
    ("a.dart", "void main(){}\n"),
];

fn broken_settings((name, command, _, _): &Settings, text: &str) -> Result<(), TestCaseError> {
    let fail = |error: std::io::Error| TestCaseError::fail(error.to_string());
    let directory = tempfile::tempdir().map_err(fail)?;
    std::fs::create_dir_all(directory.path().join(".git")).map_err(fail)?;
    for (path, code) in CODE.iter().chain([&(*name, text)]) {
        std::fs::write(directory.path().join(path), code).map_err(fail)?;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(*command)
        .current_dir(directory.path())
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .map_err(fail)?;
    let printed = String::from_utf8_lossy(&output.stderr);
    let ended = matches!(output.status.code(), Some(0..=2)) && !printed.contains("panicked at");
    prop_assert!(ended, "{name} ended the run\n{text:?}\n{printed}");
    let after = std::fs::read(directory.path().join(name)).map_err(fail)?;
    prop_assert_eq!(after, text.as_bytes());
    Ok(())
}

#[test]
fn settings() {
    let defaults = Config::default();
    let config = Config {
        cases: std::env::var_os("PROPTEST_CASES").map_or(32, |_| defaults.cases),
        rng_seed: match defaults.rng_seed {
            RngSeed::Random => RngSeed::Fixed(1),
            fixed @ RngSeed::Fixed(_) => fixed,
        },
        failure_persistence: None,
        ..defaults
    };
    TestRunner::new(config)
        .run(&(any::<Index>(), case()), |(which, case)| {
            let settings = which.get(SETTINGS);
            let language = Language {
                name: "settings",
                extension: "yaml",
                comment: (" # ", "\n"),
                nest: settings.2,
            };
            broken_settings(settings, &language.build(&case, &[settings.3]))
        })
        .unwrap_or_else(|error| panic!("{error}"));
}
