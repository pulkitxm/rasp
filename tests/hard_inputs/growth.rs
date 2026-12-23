use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::cases::{Case, WIDE};

const SMALL: usize = 8 << 10;
const STEP: usize = 3;
const STEEPEST: u64 = 5;

const FORMATTED: &[(&str, &str)] = &[
    ("a.html", "open_double_braces"),
    ("a.html", "open_triple_braces"),
    ("a.html", "open_hash_braces"),
    ("a.html", "open_percent_braces"),
    ("a.html", "only_open_double_braces"),
    ("a.html", "mixed_open_braces"),
    ("a.html", "server_mixed_comments"),
    ("a.html", "template_script_backslashes"),
    ("a.html", "template_open_styles"),
    ("a.html", "fluid"),
    ("a.js", "semicolons"),
    ("a.md", "alternating_lists"),
    ("a.md", "open_cdata"),
    ("a.md", "open_declarations"),
    ("a.md", "open_directives"),
    ("a.md", "open_html_comments"),
    ("a.md", "open_instructions"),
    ("a.md", "open_ignore_ranges"),
    ("a.md", "open_liquid_code"),
    ("a.md", "other_liquid_ends"),
    ("a.md", "stars_both"),
    ("a.md", "stars_closed"),
    ("a.svelte", "attributes"),
    ("a.svelte", "class_directives"),
    ("a.svelte", "open_tags"),
    ("a.vue", "filters"),
    ("a.yaml", "open_quotes"),
    ("a.yaml", "outdented_double_quotes"),
    ("a.yaml", "outdented_quote_lines"),
    ("a.yaml", "outdented_quotes"),
];

const CHECKED: &[(&str, &str)] = &[
    ("a.js", "console_logs_one_line"),
    ("a.js", "dash_comment"),
    ("a.js", "secrets_one_line"),
    ("a.md", "dashes_one_line"),
    ("a.txt", "dashes_one_line"),
    ("a.txt", "invisible_one_line"),
];

const LINTED: &[(&str, &str)] = &[
    ("a.js", "and_chain"),
    ("a.js", "and_or_chain"),
    ("a.js", "call_chain"),
    ("a.js", "crlf"),
    ("a.js", "declarators"),
    ("a.js", "destructuring"),
    ("a.js", "else_if_chain"),
    ("a.js", "equals_or_chain"),
    ("a.js", "import_names"),
    ("a.js", "label_loops"),
    ("a.js", "parameters"),
    ("a.js", "unused_functions"),
    ("a.ts", "generics"),
];

fn optimised_binary() -> OsString {
    std::env::var_os("RASP_LINEAR_TIME")
        .unwrap_or_else(|| panic!("RASP_LINEAR_TIME must name an optimised rasp"))
}

fn instructions(rasp: &OsStr, case: &Case, args: &[&str], bytes: usize) -> u64 {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path().join("project");
    let log = dir.path().join("instructions");
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(root.join(case.file), case.text(bytes))
        .unwrap_or_else(|error| panic!("{error}"));
    let status = Command::new("valgrind")
        .args(["--tool=cachegrind", "--cache-sim=no"])
        .arg("--cachegrind-out-file=/dev/null")
        .arg(format!("--log-file={}", log.display()))
        .arg(rasp)
        .args(args)
        .current_dir(&root)
        .env("HOME", dir.path())
        .env("RASP_NO_CACHE", "1")
        .env("RAYON_NUM_THREADS", "1")
        .env("RASP_OFFLINE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = format!("rasp {} on {} {}", args.join(" "), case.file, case.name);
    assert!(
        matches!(status.code(), Some(0..=2)),
        "{shown} ended with {status}"
    );
    count(&log).unwrap_or_else(|| panic!("{shown}: valgrind counted nothing"))
}

fn count(log: &Path) -> Option<u64> {
    let report = std::fs::read_to_string(log).ok()?;
    let line = report.lines().find(|line| line.contains("I refs:"))?;
    let digits: String = line
        .rsplit(':')
        .next()?
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn steep(rasp: &OsStr, case: &Case, args: &[&str]) -> Option<String> {
    let [small, middle, large] = [SMALL, SMALL * STEP, SMALL * STEP * STEP]
        .map(|bytes| instructions(rasp, case, args, bytes));
    let first = middle.saturating_sub(small).max(1);
    let second = large.saturating_sub(middle);
    (second > first * STEEPEST).then(|| {
        format!(
            "{} {}: {first} more instructions, then {second} more",
            case.file, case.name
        )
    })
}

fn assert_linear(args: &[&str], cases: &[&Case]) {
    let rasp = optimised_binary();
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            drop(scope.spawn(|| {
                while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let steep = steep(&rasp, case, args);
                    found
                        .lock()
                        .unwrap_or_else(|error| panic!("{error}"))
                        .extend(steep);
                }
            }));
        }
    });
    let found = found.into_inner().unwrap_or_else(|error| panic!("{error}"));
    assert!(
        found.is_empty(),
        "{STEP} times the input may take {STEP} times the instructions of rasp {}, not more:\n{}",
        args.join(" "),
        found.join("\n")
    );
}

fn listed(names: &[(&str, &str)]) -> Vec<&'static Case> {
    names
        .iter()
        .map(|(file, name)| {
            WIDE.iter()
                .find(|case| case.file == *file && case.name == *name)
                .unwrap_or_else(|| panic!("no case {name} for {file}"))
        })
        .collect()
}

#[test]
fn every_listed_case_exists() {
    for names in [FORMATTED, CHECKED, LINTED] {
        assert_eq!(listed(names).len(), names.len());
    }
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn fmt_grows_with_the_file() {
    assert_linear(&["fmt", "--check", "."], &listed(FORMATTED));
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn check_grows_with_the_file() {
    assert_linear(&["check"], &listed(CHECKED));
}

#[test]
#[ignore = "needs valgrind and an optimised rasp in RASP_LINEAR_TIME"]
fn lint_grows_with_the_file() {
    assert_linear(&["lint"], &listed(LINTED));
}

#[test]
#[ignore = "measures every case for half an hour"]
fn every_case_grows_with_the_file() {
    let every: Vec<&Case> = WIDE.iter().collect();
    assert_linear(&["fmt", "--check", "."], &every);
    assert_linear(&["check"], &every);
}
