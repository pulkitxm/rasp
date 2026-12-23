use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

struct Language {
    file: &'static str,
    open: &'static str,
    good: &'static str,
    broken: &'static str,
    comment: &'static str,
}

const fn language(
    file: &'static str,
    open: &'static str,
    good: &'static str,
    broken: &'static str,
    comment: &'static str,
) -> Language {
    Language {
        file,
        open,
        good,
        broken,
        comment,
    }
}

const LANGUAGES: &[Language] = &[
    language("a.py", "", "x = 1\n", "def f(:\n", "# note\n"),
    language("a.pyi", "", "x: int\n", "def f(:\n", "# note\n"),
    language(
        "a.js",
        "",
        "export const a = 1;\n",
        "const b = ;\n",
        "// note\n",
    ),
    language(
        "a.mjs",
        "",
        "export const a = 1;\n",
        "const b = ;\n",
        "// note\n",
    ),
    language(
        "a.jsx",
        "",
        "export const a = <b />;\n",
        "const b = <c>;\n",
        "// note\n",
    ),
    language(
        "a.ts",
        "",
        "export const a = 1;\n",
        "const b: = 1;\n",
        "// note\n",
    ),
    language(
        "a.tsx",
        "",
        "export const a = <b />;\n",
        "const b = <c>;\n",
        "// note\n",
    ),
    language(
        "a.vue",
        "",
        "<template>\n  <p>a</p>\n</template>\n",
        "<script>\nconst b = ;\n</script>\n",
        "<!-- note -->\n",
    ),
    language("a.svelte", "", "<p>a</p>\n", "{#if a}\n", "<!-- note -->\n"),
    language(
        "a.astro",
        "",
        "<p>a</p>\n",
        "<p>{a</p>\n",
        "<!-- note -->\n",
    ),
    language(
        "a.html",
        "",
        "<p>a</p>\n",
        "<p a=\"b</p>\n",
        "<!-- note -->\n",
    ),
    language(
        "a.css",
        "",
        "a {\n  color: red;\n}\n",
        "b { color: \n",
        "/* note */\n",
    ),
    language(
        "a.scss",
        "",
        "a {\n  color: red;\n}\n",
        "b { color: \n",
        "// note\n",
    ),
    language(
        "a.less",
        "",
        "a {\n  color: red;\n}\n",
        "b { color: \n",
        "// note\n",
    ),
    language("a.json", "", "{ \"a\": 1 }\n", "{ \"b\": }\n", ""),
    language("a.jsonc", "", "{ \"a\": 1 }\n", "{ \"b\": }\n", "// note\n"),
    language("a.json5", "", "{ a: 1 }\n", "{ b: }\n", "// note\n"),
    language("a.yaml", "", "a: 1\n", "b: [1\n", "# note\n"),
    language("a.toml", "", "a = 1\n", "b = \n", "# note\n"),
    language(
        "a.graphql",
        "",
        "type A {\n  a: Int\n}\n",
        "type B {\n",
        "# note\n",
    ),
    language(
        "a.sql",
        "",
        "select a from b;\n",
        "select from where ((;\n",
        "-- note\n",
    ),
    language(
        "a.sh",
        "#!/bin/sh\n",
        "echo a\n",
        "if true; then\n",
        "# note\n",
    ),
    language("Dockerfile", "", "FROM debian:12\n", "FORM (\n", "# note\n"),
    language(
        "go/a.go",
        "package a\n\n",
        "var A = 1\n",
        "func F( {\n",
        "// note\n",
    ),
    language("rs/a.rs", "", "fn a() {}\n", "fn b( {\n", "// note\n"),
    language(
        "Main.java",
        "",
        "class Main {}\n",
        "class B {\n",
        "// note\n",
    ),
    language("Main.kt", "", "val a = 1\n", "fun b( {\n", "// note\n"),
    language("a.swift", "", "let a = 1\n", "func b( {\n", "// note\n"),
    language("a.c", "", "int a;\n", "int b( {\n", "// note\n"),
    language("a.cpp", "", "int a;\n", "int b( {\n", "// note\n"),
    language(
        "a.php",
        "<?php\n\n",
        "$a = 1;\n",
        "function b( {\n",
        "// note\n",
    ),
    language("a.rb", "", "a = 1\n", "def b(\n", "# note\n"),
    language("lib/a.dart", "", "int a = 1;\n", "void b( {\n", "// note\n"),
    language(
        "a.tf",
        "",
        "locals {\n  a = 1\n}\n",
        "locals {\n",
        "# note\n",
    ),
    language(
        "a.proto",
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
        for it in LANGUAGES {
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
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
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
    code: Option<i32>,
}

fn named(message: &str) -> BTreeSet<String> {
    LANGUAGES
        .iter()
        .map(|it| it.file)
        .filter(|file| {
            message
                .split([' ', ':', ',', '`', '(', ')', '\n'])
                .any(|word| word == *file)
        })
        .map(str::to_owned)
        .collect()
}

fn lint(project: &Project) -> Told {
    let (code, stdout, stderr) = project.rasp(&["lint", "--output-format", "json"]);
    let report: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("lint, {error}: {stdout}{stderr}"));
    let mut told = Told {
        code,
        ..Told::default()
    };
    for failure in report["failed"].as_array().unwrap() {
        told.failed
            .extend(named(failure["message"].as_str().unwrap()));
    }
    for (list, paths) in [
        ("skipped", &mut told.skipped),
        ("diagnostics", &mut told.found),
    ] {
        paths.extend(
            report[list]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["path"].as_str().unwrap().to_owned()),
        );
    }
    told
}

fn fmt(project: &Project) -> Told {
    let (code, stdout, stderr) =
        project.rasp(&["fmt", "--check", "--preview", "--output-format", "json"]);
    let report: Vec<Value> = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("fmt, {error}: {stdout}{stderr}"));
    let mut told = Told {
        code,
        ..Told::default()
    };
    for item in report {
        let path = Path::new(item["filename"].as_str().unwrap_or_default());
        let path = path
            .strip_prefix(&project.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let paths = match item["code"].as_str() {
            Some("skipped") => &mut told.skipped,
            Some("unformatted") => &mut told.found,
            _ => &mut told.failed,
        };
        _ = paths.insert(path);
    }
    told
}

fn problems(told: &Told, expect: Expect, formats: bool) -> BTreeMap<&'static str, String> {
    let mut problems = BTreeMap::new();
    for it in LANGUAGES {
        let has = |paths: &BTreeSet<String>| paths.contains(it.file);
        let is_told = has(&told.failed) || has(&told.skipped) || (!formats && has(&told.found));
        let wrong = match expect {
            Expect::Told => !is_told,
            Expect::NotFailed => has(&told.failed),
            Expect::ToldOrClean => false,
        };
        if wrong {
            drop(problems.insert(
                it.file,
                if expect == Expect::Told {
                    "passed as clean".to_owned()
                } else {
                    "failed without a reason in the file".to_owned()
                },
            ));
        }
    }
    problems
}

#[test]
fn no_language_passes_a_broken_file_and_none_fails_a_good_one() {
    let mut wrong = String::new();
    for (condition, expect, make) in CONDITIONS {
        let project = Project::new(*make);
        let commands: [(&str, Run); 2] = [("fmt", fmt), ("lint", lint)];
        for (command, run) in commands {
            let first = run(&project);
            let second = run(&project);
            if first != second {
                _ = writeln!(wrong, "{condition}, {command}: the second run differs");
            }
            if first.failed.is_empty() == (first.code == Some(2)) {
                _ = writeln!(
                    wrong,
                    "{condition}, {command}: exit {:?} with failures {:?}",
                    first.code, first.failed
                );
            }
            for (file, why) in problems(&first, *expect, command == "fmt") {
                _ = writeln!(wrong, "{condition}, {command}: {file} {why}");
            }
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}
