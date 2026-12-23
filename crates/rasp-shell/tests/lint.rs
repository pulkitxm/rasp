#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests fail by panicking"
)]

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use rasp_shell::{Insertion, LintOptions, Severity, lint};

const BLANK: char = '\u{2420}';
const DASH: char = '\u{2425}';
const RETURN: char = '␍';
const MARK: char = '\u{2426}';
const UNREADABLE: [&str; 5] = [
    "accepted 669",
    "accepted 808",
    "accepted 809",
    "accepted 892",
    "syntax 1165",
];

struct Case {
    name: String,
    file: String,
    codes: BTreeSet<String>,
    fixes: bool,
    text: String,
    want: String,
}

fn cases(path: &Path) -> Vec<Case> {
    let text = std::fs::read_to_string(path)
        .expect("case file")
        .replace(BLANK, " ")
        .replace(RETURN, "\r")
        .replace(MARK, "\u{feff}")
        .replace(DASH, "\u{2014}");
    text.split("=== ")
        .skip(1)
        .map(|case| {
            let (head, body) = case.split_once('\n').expect("case header");
            let (text, want) = body.split_once("\n---\n").expect("case separator");
            let mut head = head.split('|');
            let name = head.next().unwrap_or_default().to_owned();
            let file = head.next().unwrap_or("case.sh").to_owned();
            let codes = head.next().unwrap_or_default();
            Case {
                name,
                file,
                codes: codes.split(',').map(str::to_owned).collect(),
                fixes: head.next() == Some("fix"),
                text: format!("{text}\n"),
                want: want.trim_end().to_owned(),
            }
        })
        .collect()
}

fn case_files() -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases/lint");
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .expect("lint cases")
        .map(|entry| entry.expect("lint case").path())
        .collect();
    files.sort();
    files
}

impl Case {
    fn compares(&self, code: &str) -> bool {
        self.codes.contains("all") || self.codes.contains(code)
    }
}

fn ours(case: &Case) -> String {
    let mut out = String::new();
    for found in lint(Path::new(&case.file), &case.text, LintOptions::default()).expect(&case.name)
    {
        if !case.compares(&found.code.to_string()) {
            continue;
        }
        let severity = match found.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
            Severity::Style => "style",
        };
        write!(
            out,
            "{} {}:{}-{}:{} {severity}",
            found.code, found.line, found.column, found.end_line, found.end_column
        )
        .unwrap();
        for part in found.fix.iter().filter(|_| case.fixes) {
            let mark = match part.insertion {
                Insertion::BeforeStart => '<',
                Insertion::AfterEnd => '>',
            };
            write!(
                out,
                " {}@{}:{}-{}:{}{mark}{:?}",
                part.precedence, part.line, part.column, part.end_line, part.end_column, part.text
            )
            .unwrap();
        }
        out.push('\n');
    }
    out.trim_end().to_owned()
}

#[test]
fn findings_match_the_recorded_ones() {
    let mut failures = String::new();
    for file in case_files() {
        for case in cases(&file) {
            if UNREADABLE.contains(&case.name.as_str()) {
                let read = lint(Path::new(&case.file), &case.text, LintOptions::default());
                assert!(read.is_err(), "{}", case.name);
                continue;
            }
            let got = ours(&case);
            if got != case.want {
                write!(
                    failures,
                    "\n{}: {}\n{}\nexpected:\n{}\ngot:\n{got}\n",
                    file.display(),
                    case.name,
                    case.text,
                    case.want
                )
                .unwrap();
            }
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
fn recorded_findings_match_the_official_linter() {
    let Some(program) = std::env::var_os("RASP_PARITY_SHELLCHECK") else {
        return;
    };
    for file in case_files() {
        for case in cases(&file) {
            let got = official(&program, &case);
            assert_eq!(got, case.want, "{}: {}", file.display(), case.name);
        }
    }
}

#[test]
fn deliberate_differences_stay() {
    let program = std::env::var_os("RASP_PARITY_SHELLCHECK");
    for case in cases(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases/lint_ours.txt")) {
        assert_eq!(ours(&case), case.want, "{}", case.name);
        if let Some(program) = &program {
            assert_ne!(official(program, &case), case.want, "{}", case.name);
        }
    }
}

fn official(program: &OsStr, case: &Case) -> String {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(&case.file);
    std::fs::write(&path, &case.text).unwrap();
    let output = Command::new(program)
        .args(["--norc", "--format=json1"])
        .arg(&path)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut got = String::new();
    for found in report
        .get("comments")
        .and_then(|found| found.as_array())
        .unwrap()
    {
        let field = |name: &str| found.get(name).unwrap().to_string().replace('"', "");
        if case.compares(&field("code")) {
            write!(
                got,
                "{} {}:{}-{}:{} {}",
                field("code"),
                field("line"),
                field("column"),
                field("endLine"),
                field("endColumn"),
                field("level")
            )
            .unwrap();
            if case.fixes {
                got.push_str(&official_fix(found));
            }
            got.push('\n');
        }
    }
    got.trim_end().to_owned()
}

fn official_fix(found: &serde_json::Value) -> String {
    let parts = found
        .pointer("/fix/replacements")
        .and_then(|parts| parts.as_array());
    let mut out = String::new();
    for part in parts.into_iter().flatten() {
        let field = |name: &str| part.get(name).unwrap();
        let mark = if field("insertionPoint") == "beforeStart" {
            '<'
        } else {
            '>'
        };
        write!(
            out,
            " {}@{}:{}-{}:{}{mark}{}",
            field("precedence"),
            field("line"),
            field("column"),
            field("endLine"),
            field("endColumn"),
            field("replacement")
        )
        .unwrap();
    }
    out
}

fn calls_with_many_values(many: usize) -> String {
    let functions: String = (0..many).fold(String::new(), |text, at| {
        let next = at + 1;
        text + &format!("f{at}() {{ local v{at}=1; f{next}; v{at}='a b'; f{next}; }}\n")
    });
    let values = (0..many).fold(String::new(), |text, at| text + &format!(" $v{at}"));
    format!("{functions}f{many}() {{ echo{values}; }}\nf0\n")
}

fn calls_between_all(many: usize) -> String {
    let calls = (0..many).fold(String::new(), |text, at| text + &format!(" f{at};"));
    let functions = (0..many).fold(String::new(), |text, at| {
        text + &format!("f{at}() {{ v{at}=$w{at};{calls} }}\n")
    });
    functions + "f0\n"
}

#[test]
fn long_lists_and_deep_nesting_take_linear_time() {
    let many = 40_000;
    let scripts = [
        format!("echo `{}`\n", "a $b\n".repeat(many)),
        format!("echo {}\n", "`a $b` ".repeat(many)),
        format!("declare {}\n", "a=$b ".repeat(many)),
        format!("echo {}\n", "{a,".repeat(many)),
        format!("echo {}\n", "[[:alpha:]".repeat(many)),
        format!("echo {}\n", "a*[b] ".repeat(many)),
        format!("a {}\n", "> f ".repeat(many)),
        "coproc { b\n".repeat(5_000),
        format!("cat <<-$x\na{}b\n$x\n", "\t".repeat(many)),
        format!("{}1{}\n", "echo ${a[".repeat(60), "]}".repeat(60)),
        calls_with_many_values(16),
        calls_between_all(60),
        format!("{}a{}\n", "( ".repeat(1_500), " )".repeat(1_500)).repeat(20),
    ];
    for script in scripts {
        let started = std::time::Instant::now();
        drop(lint(Path::new("a.sh"), &script, LintOptions::default()));
        let start: String = script.chars().take(30).collect();
        assert!(started.elapsed().as_secs() < 30, "{start}");
    }
}

#[test]
fn a_backslash_at_the_end_of_the_file_is_reported() {
    for (script, column) in [("if\\", 3), ("select\\", 7), ("foo a\\", 6), ("\\", 1)] {
        let found = lint(Path::new("a.bash"), script, LintOptions::default()).unwrap();
        let places: Vec<_> = found
            .iter()
            .map(|found| (found.code, found.column))
            .collect();
        assert!(places.contains(&(1073, column)), "{script}: {places:?}");
        assert!(places.contains(&(1072, column + 1)), "{script}: {places:?}");
    }
}

#[test]
fn fixes_that_would_break_the_script_are_left_out() {
    let fixes = |script: &str, code: u16| -> Vec<usize> {
        lint(Path::new("a.bash"), script, LintOptions::default())
            .unwrap()
            .iter()
            .filter(|found| found.code == code)
            .map(|found| found.fix.len())
            .collect()
    };
    assert_eq!(fixes("echo `ls # all`\n", 2006), [0]);
    assert_eq!(fixes("echo `ls\n# all`\n", 2006), [0]);
    assert_eq!(fixes("echo `ls # all\n`\n", 2006), [2]);
    assert_eq!(fixes("echo `ls '#'`\n", 2006), [2]);
    assert_eq!(fixes("while a; do [ b ] & done\n", 2265), [0]);
    assert_eq!(fixes("( [ b ] & )\n", 2265), [0]);
    assert_eq!(fixes("[ b ] &\nc\n", 2265), [0]);
    assert_eq!(fixes("[ b ] &\n", 2265), [0]);
    assert_eq!(fixes("[ b ] & c\n", 2265), [1]);
}

fn fixed(script: &str) -> String {
    let found = lint(Path::new("a.bash"), script, LintOptions::default()).unwrap();
    let mut fixes: Vec<_> = found.iter().flat_map(|found| &found.fix).collect();
    fixes.sort_by_key(|fix| std::cmp::Reverse((fix.start, fix.end)));
    let mut text = script.to_owned();
    for fix in fixes {
        text.replace_range(fix.start..fix.end, fix.text);
    }
    text
}

#[test]
fn fixes_keep_the_meaning() {
    for (script, want) in [
        ("a `b`\n", "a $(b)\n"),
        ("$`b`\n", "$`b`\n"),
        ("cp -rp a b\n", "cp -Rp a b\n"),
        ("cp -\"r\" a b\n", "cp -\"r\" a b\n"),
        ("a $\"(b)\"\n", "a \"$(b)\"\n"),
        ("a $\"{b\"\n", "a $\"{b\"\n"),
        ("x=`(a; b); c`\n", "x=$( (a; b); c)\n"),
        ("x=`echo \\$y`\n", "x=`echo \"\\$y\"`\n"),
        ("x=`echo \\\\\\\\a $y`\n", "x=`echo \\\\\\\\a \"$y\"`\n"),
        ("x=`a \\`b $y\\``\n", "x=`a \\`b \"$y\"\\``\n"),
        ("x=`a \\\n  $y`\n", "x=$(a \\\n  \"$y\")\n"),
        ("x=`a \"\\n\"`\n", "x=$(a \"\\n\")\n"),
        ("x=\"`a \\\"b\\\"`\"\n", "x=\"`a \\\"b\\\"`\"\n"),
        ("x=`a \\\"b\\\"`\n", "x=$(a \\\"b\\\")\n"),
    ] {
        assert_eq!(fixed(script), want, "{script}");
    }
}
