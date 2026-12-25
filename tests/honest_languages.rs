use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reads {
    Syntax,
    LayoutOnly,
    Nothing,
}
use Reads::{LayoutOnly, Nothing, Syntax};

struct Language {
    file: &'static str,
    fmt: Reads,
    lint: Reads,
    open: &'static str,
    good: &'static str,
    broken: &'static str,
    comment: &'static str,
}

const fn language(
    file: &'static str,
    (fmt, lint): (Reads, Reads),
    open: &'static str,
    good: &'static str,
    broken: &'static str,
    comment: &'static str,
) -> Language {
    Language {
        file,
        fmt,
        lint,
        open,
        good,
        broken,
        comment,
    }
}

const DART_FILE: &str = "lib/a.dart";

static DART: LazyLock<Option<OsString>> = LazyLock::new(|| {
    let on_path = || {
        let name = if cfg!(windows) { "dart.exe" } else { "dart" };
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|dir| dir.join(name))
            .find(|path| path.is_file())
            .map(PathBuf::into_os_string)
    };
    let dart = std::env::var_os("RASP_PARITY_DART")
        .or_else(|| std::env::var_os("RASP_DART"))
        .or_else(on_path);
    assert!(
        dart.is_some() || std::env::var_os("CI").is_none(),
        "RASP_PARITY_DART must point at the official dart binary in CI"
    );
    dart
});

fn languages() -> impl Iterator<Item = &'static Language> {
    LANGUAGES
        .iter()
        .filter(|it| it.file != DART_FILE || DART.is_some())
}

const LANGUAGES: &[Language] = &[
    language(
        "a.py",
        (Syntax, Syntax),
        "",
        "x = 1\n",
        "def f(:\n",
        "# note\n",
    ),
    language(
        "a.pyi",
        (Syntax, Syntax),
        "",
        "x: int\n",
        "def f(:\n",
        "# note\n",
    ),
    language(
        "a.js",
        (Syntax, Syntax),
        "",
        "export const a = 1;\n",
        "const b = ;\n",
        "// note\n",
    ),
    language(
        "a.mjs",
        (Syntax, Syntax),
        "",
        "export const a = 1;\n",
        "const b = ;\n",
        "// note\n",
    ),
    language(
        "a.jsx",
        (Syntax, Syntax),
        "",
        "export const a = <b />;\n",
        "const b = <c>;\n",
        "// note\n",
    ),
    language(
        "a.ts",
        (Syntax, Syntax),
        "",
        "export const a = 1;\n",
        "const b: = 1;\n",
        "// note\n",
    ),
    language(
        "a.tsx",
        (Syntax, Syntax),
        "",
        "export const a = <b />;\n",
        "const b = <c>;\n",
        "// note\n",
    ),
    language(
        "a.vue",
        (Syntax, Syntax),
        "",
        "<template>\n  <p>a</p>\n</template>\n",
        "<script>\nconst b = ;\n</script>\n",
        "<!-- note -->\n",
    ),
    language(
        "a.svelte",
        (Syntax, Syntax),
        "",
        "<p>a</p>\n",
        "<script>\nconst b = ;\n</script>\n",
        "<!-- note -->\n",
    ),
    language(
        "a.astro",
        (Syntax, Syntax),
        "",
        "<p>a</p>\n",
        "<script>\nconst b = ;\n</script>\n",
        "<!-- note -->\n",
    ),
    language(
        "a.html",
        (Syntax, Nothing),
        "",
        "<p>a</p>\n",
        "<p a=\"b</p>\n",
        "<!-- note -->\n",
    ),
    language(
        "a.css",
        (Syntax, Nothing),
        "",
        "a {\n  color: red;\n}\n",
        "b { color: \n",
        "/* note */\n",
    ),
    language(
        "a.scss",
        (Syntax, Nothing),
        "",
        "a {\n  color: red;\n}\n",
        "b { color: \n",
        "// note\n",
    ),
    language(
        "a.less",
        (Syntax, Nothing),
        "",
        "a {\n  color: red;\n}\n",
        "b { color: \n",
        "// note\n",
    ),
    language(
        "a.json",
        (Syntax, Nothing),
        "",
        "{ \"a\": 1 }\n",
        "{ \"b\": }\n",
        "",
    ),
    language(
        "a.jsonc",
        (Syntax, Nothing),
        "",
        "{ \"a\": 1 }\n",
        "{ \"b\": }\n",
        "// note\n",
    ),
    language(
        "a.json5",
        (Syntax, Nothing),
        "",
        "{ a: 1 }\n",
        "{ b: }\n",
        "// note\n",
    ),
    language(
        "a.yaml",
        (Syntax, Nothing),
        "",
        "a: 1\n",
        "b: [1\n",
        "# note\n",
    ),
    language(
        "a.toml",
        (Syntax, Nothing),
        "",
        "a = 1\n",
        "b = \n",
        "# note\n",
    ),
    language(
        "a.graphql",
        (Syntax, Nothing),
        "",
        "type A {\n  a: Int\n}\n",
        "type B {\n",
        "# note\n",
    ),
    language(
        "a.sql",
        (Syntax, Syntax),
        "",
        "select a from b;\n",
        "select from where ((;\n",
        "-- note\n",
    ),
    language(
        "a.sh",
        (Syntax, Syntax),
        "#!/bin/sh\n",
        "echo a\n",
        "if true; then\n",
        "# note\n",
    ),
    language(
        "Dockerfile",
        (Nothing, Syntax),
        "",
        "FROM debian:12\n",
        "FORM (\n",
        "# note\n",
    ),
    language(
        "go/a.go",
        (Syntax, Syntax),
        "package a\n\n",
        "var A = 1\n",
        "func F( {\n",
        "// note\n",
    ),
    language(
        "rs/a.rs",
        (Syntax, Syntax),
        "",
        "fn a() {}\n",
        "fn b( {\n",
        "// note\n",
    ),
    language(
        "Main.java",
        (Syntax, Syntax),
        "",
        "class Main {}\n",
        "class B {\n",
        "// note\n",
    ),
    language(
        "Main.kt",
        (Syntax, Syntax),
        "",
        "val a = 1\n",
        "fun b( {\n",
        "// note\n",
    ),
    language(
        "a.swift",
        (Syntax, Syntax),
        "",
        "let a = 1\n",
        "func b( {\n",
        "// note\n",
    ),
    language(
        "a.c",
        (LayoutOnly, Syntax),
        "",
        "int a;\n",
        "int b( {\n",
        "// note\n",
    ),
    language(
        "a.cpp",
        (LayoutOnly, Syntax),
        "",
        "int a;\n",
        "int b( {\n",
        "// note\n",
    ),
    language(
        "a.php",
        (Syntax, Syntax),
        "<?php\n\n",
        "$a = 1;\n",
        "function b( {\n",
        "// note\n",
    ),
    language(
        "a.rb",
        (Syntax, Syntax),
        "",
        "a = 1\n",
        "def b(\n",
        "# note\n",
    ),
    language(
        DART_FILE,
        (Syntax, Syntax),
        "",
        "int a = 1;\n",
        "void b( {\n",
        "// note\n",
    ),
    language(
        "a.tf",
        (Syntax, Syntax),
        "",
        "locals {\n  a = 1\n}\n",
        "locals {\n",
        "# note\n",
    ),
    language(
        "a.proto",
        (Syntax, Syntax),
        "syntax = \"proto3\";\n\npackage a;\n",
        "message A {}\n",
        "message {\n",
        "// note\n",
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expect {
    Told,
    NotFailed,
    ToldOrClean,
}

type Make = fn(&Language) -> Vec<u8>;
type Run = fn(&Project) -> Told;

const OFFICIALLY_BROKEN: &[(&str, &str, &str)] = &[
    ("empty", "fmt", "go/a.go"),
    ("blank", "fmt", "go/a.go"),
    ("only a comment", "fmt", "a.graphql"),
    ("only a comment", "fmt", "a.json5"),
    ("a byte order mark", "fmt", "Main.java"),
    ("a byte order mark", "lint", "Main.java"),
];

const CONDITIONS: &[(&str, Expect, Make)] = &[
    ("broken at the start", Expect::Told, |it| {
        format!("{}{}{}", it.open, it.broken, it.good).into_bytes()
    }),
    ("broken in the middle", Expect::Told, |it| {
        format!("{}{}{}{}", it.open, it.good, it.broken, it.good).into_bytes()
    }),
    ("broken at the end", Expect::Told, |it| {
        format!("{}{}{}", it.open, it.good, it.broken.trim_end()).into_bytes()
    }),
    ("broken with CRLF and a mark", Expect::Told, |it| {
        format!("\u{feff}{}{}{}", it.open, it.good, it.broken)
            .replace('\n', "\r\n")
            .into_bytes()
    }),
    ("good", Expect::NotFailed, |it| {
        format!("{}{}", it.open, it.good).into_bytes()
    }),
    ("empty", Expect::NotFailed, |_| Vec::new()),
    ("blank", Expect::NotFailed, |_| b" \n\n  \n".to_vec()),
    ("only a comment", Expect::NotFailed, |it| {
        format!("{}{}", it.open, it.comment).into_bytes()
    }),
    ("a byte order mark", Expect::NotFailed, |it| {
        format!("\u{feff}{}{}", it.open, it.good).into_bytes()
    }),
    ("CRLF", Expect::NotFailed, |it| {
        format!("{}{}", it.open, it.good)
            .replace('\n', "\r\n")
            .into_bytes()
    }),
    ("no final newline", Expect::NotFailed, |it| {
        format!("{}{}", it.open, it.good).trim_end().into()
    }),
    ("other bytes in a comment", Expect::ToldOrClean, |it| {
        let mut bytes = format!("{}{}", it.open, it.comment.trim_end()).into_bytes();
        bytes.extend(b" \xe9\xff\n");
        bytes.extend(it.good.as_bytes());
        bytes
    }),
    ("UTF-16", Expect::Told, |it| {
        format!("\u{feff}{}{}{}", it.open, it.good, it.broken)
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect()
    }),
    ("a NUL byte", Expect::Told, |it| {
        format!("{}{}\0{}", it.open, it.good, it.broken).into_bytes()
    }),
];

struct Project {
    root: PathBuf,
    cache: tempfile::TempDir,
    _dir: tempfile::TempDir,
}

impl Project {
    fn new(make: Make) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for it in languages() {
            let path = root.join(it.file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, make(it)).unwrap();
        }
        Self {
            root,
            cache: tempfile::tempdir().unwrap(),
            _dir: dir,
        }
    }

    fn rasp(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        if let Some(dart) = &*DART {
            _ = command.env("RASP_DART", dart);
        }
        let output = command
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache.path())
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Told {
    failed: BTreeSet<String>,
    skipped: BTreeSet<String>,
    found: BTreeSet<String>,
    without_program: BTreeSet<String>,
    checked: usize,
    miscounted: Option<String>,
    code: Option<i32>,
}

impl Told {
    fn read(code: Option<i32>, stdout: &str, stderr: &str) -> Self {
        let report: Value = serde_json::from_str(stdout)
            .unwrap_or_else(|error| panic!("{error}: {stdout}{stderr}"));
        let list = |name: &str| report[name].as_array().unwrap().clone();
        let paths = |name: &str| {
            list(name)
                .iter()
                .map(|item| item["path"].as_str().unwrap().to_owned())
                .collect()
        };
        Self {
            failed: list("failed")
                .iter()
                .flat_map(|failure| named(failure["message"].as_str().unwrap()))
                .collect(),
            skipped: paths("skipped"),
            found: paths("diagnostics"),
            without_program: list("skipped")
                .iter()
                .filter(|file| {
                    let reason = file["reason"].as_str().unwrap();
                    reason.starts_with("not linted without ")
                })
                .map(|file| file["path"].as_str().unwrap().to_owned())
                .collect(),
            checked: report["filesChecked"].as_u64().unwrap().try_into().unwrap(),
            miscounted: None,
            code,
        }
    }
}

fn named(message: &str) -> BTreeSet<String> {
    languages()
        .map(|it| it.file)
        .filter(|file| {
            message
                .split([' ', ':', ',', '`', '"', '\'', '<', '>', '=', '(', ')', '\n'])
                .any(|word| word == *file)
        })
        .map(str::to_owned)
        .collect()
}

fn lint(project: &Project) -> Told {
    let args = ["lint", "--output-format", "json"];
    let (code, stdout, stderr) = project.rasp(&args);
    let mut told = Told::read(code, &stdout, &stderr);
    let with_linter = languages()
        .filter(|it| it.lint != Nothing)
        .filter(|it| !told.failed.contains(it.file) && !told.skipped.contains(it.file))
        .count();
    told.miscounted = (told.checked != with_linter)
        .then(|| format!("counts {} files, not {with_linter}", told.checked));
    told
}

fn check(project: &Project) -> Told {
    let (code, stdout, stderr) = project.rasp(&["check", "--format", "json"]);
    let mut told = Told::read(code, &stdout, &stderr);
    let all = languages().count() - told.skipped.len();
    told.miscounted =
        (told.checked != all).then(|| format!("counts {} files, not {all}", told.checked));
    told
}

fn fmt(project: &Project) -> Told {
    let (code, stdout, stderr) =
        project.rasp(&["fmt", "--check", "--preview", "--output-format", "json"]);
    let report: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("fmt, {error}: {stdout}{stderr}"));
    let mut told = Told {
        code,
        skipped: report["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| file["path"].as_str().unwrap().to_owned())
            .collect(),
        ..Told::default()
    };
    for item in report["diagnostics"].as_array().unwrap() {
        let path = Path::new(item["filename"].as_str().unwrap_or_default());
        let path = path
            .strip_prefix(&project.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let message = item["message"].as_str().unwrap_or_default();
        if message.contains(" is not installed; ") {
            _ = told.without_program.insert(path.clone());
        }
        let paths = match item["code"].as_str() {
            Some("unformatted") => &mut told.found,
            _ => &mut told.failed,
        };
        _ = paths.insert(path);
    }
    told
}

fn problems(told: &Told, expect: Expect, condition: &str, command: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for it in languages() {
        let has = |paths: &BTreeSet<String>| paths.contains(it.file);
        if has(&told.without_program) {
            if std::env::var_os("CI").is_some() {
                problems.push(format!("{} was not read, its program is missing", it.file));
            }
            continue;
        }
        let is_fmt = command == "fmt";
        let reads = if is_fmt { it.fmt } else { it.lint };
        let is_told = has(&told.failed) || has(&told.skipped) || (!is_fmt && has(&told.found));
        let is_known = OFFICIALLY_BROKEN.contains(&(condition, command, it.file));
        let wrong = match expect {
            Expect::Told if reads == Syntax && !is_told => "passed as clean",
            Expect::NotFailed if is_known && has(&told.skipped) => continue,
            Expect::NotFailed if has(&told.failed) != is_known => {
                if is_known {
                    "passed, and the official tool rejects it"
                } else {
                    "failed, and nothing is wrong with it"
                }
            }
            _ => continue,
        };
        problems.push(format!("{} {wrong}", it.file));
    }
    problems
}

const AT_ONCE: usize = 4;
const FORMATS: [&str; 5] = ["concise", "sarif", "github", "junit", "gitlab"];

fn wrong_answers((condition, expect, make): &(&str, Expect, Make)) -> String {
    let mut wrong = String::new();
    let project = Project::new(*make);
    let commands: [(&str, Run); 3] = [("fmt", fmt), ("lint", lint), ("check", check)];
    for (command, run) in commands {
        let first = run(&project);
        let second = run(&project);
        if first != second {
            _ = writeln!(
                wrong,
                "{condition}, {command}: the second run differs: {first:?} {second:?}"
            );
        }
        let all_read = first.failed.is_empty() && first.without_program.is_empty();
        if all_read == (first.code == Some(2)) {
            _ = writeln!(
                wrong,
                "{condition}, {command}: exit {:?} with failures {:?} and no program for {:?}",
                first.code, first.failed, first.without_program
            );
        }
        if let Some(count) = &first.miscounted {
            _ = writeln!(wrong, "{condition}, {command}: {count}: {first:?}");
        }
        if command != "check" {
            for problem in problems(&first, *expect, condition, command) {
                _ = writeln!(wrong, "{condition}, {command}: {problem}");
            }
        }
    }
    wrong
}

#[test]
fn no_language_passes_a_broken_file_and_none_fails_a_good_one() {
    let wrong = Mutex::new(String::new());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            drop(scope.spawn(|| {
                while let Some(condition) = CONDITIONS.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let found = wrong_answers(condition);
                    wrong.lock().unwrap().push_str(&found);
                }
            }));
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "\n{wrong}");
}

#[test]
fn every_output_format_names_the_files_that_json_names() {
    let mut wrong = String::new();
    for (condition, _, make) in CONDITIONS
        .iter()
        .filter(|(name, ..)| ["broken in the middle", "UTF-16"].contains(name))
    {
        let project = Project::new(*make);
        for (command, args, told) in [
            ("fmt", &["fmt", "--check", "--preview"][..], fmt(&project)),
            ("lint", &["lint"], lint(&project)),
        ] {
            for format in FORMATS {
                let args = [args, &["--output-format", format]].concat();
                let (code, stdout, stderr) = project.rasp(&args);
                let text = format!("{stdout}\n{stderr}");
                let named = named(&text);
                let files = match told.skipped.len() {
                    1 => "1 file".to_owned(),
                    count => format!("{count} files"),
                };
                let counts_skipped = text.contains(&format!("{files} skipped"))
                    || text.contains(&format!("Skipped {files}:"));
                let silent: BTreeSet<&String> = told
                    .failed
                    .union(&told.found)
                    .chain(told.skipped.iter().filter(|_| !counts_skipped))
                    .filter(|file| !named.contains(*file))
                    .collect();
                if !silent.is_empty() || code != told.code {
                    _ = writeln!(
                        wrong,
                        "{condition}, {command} as {format}: exit {code:?}, not {:?}; silent about {silent:?}",
                        told.code
                    );
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}
