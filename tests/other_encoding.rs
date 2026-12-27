use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn latin(text: &str) -> Vec<u8> {
    let other = |byte| if byte == b'~' { 0xe9 } else { byte };
    text.bytes().map(other).collect()
}

fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, bytes) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

fn path_without_dart() -> std::ffi::OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let has_dart = |dir: &std::path::PathBuf| {
        ["dart", "dart.bat", "dart.exe"]
            .iter()
            .any(|name| dir.join(name).exists())
    };
    std::env::join_paths(std::env::split_paths(&path).filter(|dir| !has_dart(dir))).unwrap()
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("RASP_CACHE_DIR", dir.join(".git/cache"))
        .env_remove("RASP_DART")
        .env("PATH", path_without_dart())
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

const ONLY_READ_AS_TEXT: [(&str, &str, &str); 5] = [
    ("a.sql", "-- cafe~\nSELECT 1\n", "sqruff"),
    ("a.swift", "// cafe~\nlet x = 1\n", "swiftlint"),
    ("a.dart", "// cafe~\nint x = 1;\n", "dart"),
    ("a.md", "# cafe~\n\n[a](missing.md)\n", "links"),
    ("a.mdx", "# cafe~\n\n[a](missing.md)\n", "links"),
];

#[test]
fn lint_fails_for_a_file_that_no_linter_could_read_as_text() {
    for (name, text, tool) in ONLY_READ_AS_TEXT {
        if name == "a.sql" && !cfg!(feature = "sql") {
            continue;
        }
        let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for bytes in [latin(text), wide] {
            let dir = project(&[(name, &bytes)]);
            for args in [&["lint"][..], &["lint", name], &["lint", "--fix"]] {
                let output = rasp(dir.path(), args);
                let said = said(&output);
                assert_eq!(output.status.code(), Some(2), "{name} {args:?}: {said}");
                let reason = format!("cannot check {name}: it is not UTF-8 text");
                assert!(said.contains(&reason), "{name} {args:?}: {said}");
                assert!(!said.contains("no problems"), "{name} {args:?}: {said}");
            }
            assert_eq!(std::fs::read(dir.path().join(name)).unwrap(), bytes);
            let output = rasp(dir.path(), &["lint", "--output-format", "json"]);
            let report: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(report["summary"]["complete"], false, "{report}");
            assert_eq!(report["filesChecked"], 0, "{report}");
            assert_eq!(report["skipped"][0]["path"], name, "{report}");
            let off = format!("[rules]\n{tool} = \"off\"\n");
            std::fs::write(dir.path().join("rasp.toml"), off).unwrap();
            let output = rasp(dir.path(), &["lint"]);
            assert_eq!(output.status.code(), Some(0), "{name}: {}", said(&output));
        }
    }
}

#[test]
fn a_file_that_nobody_could_read_does_not_hide_the_findings_in_the_others() {
    let dir = project(&[
        ("a.md", &latin("# cafe~\n")),
        ("b.md", b"# b\n\n[a](missing.md)\n"),
    ]);
    let output = rasp(dir.path(), &["lint"]);
    let said = said(&output);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("links/missing-file"), "{said}");
    assert!(said.contains("cannot check a.md"), "{said}");
}

#[test]
fn a_linter_that_reads_other_encodings_finds_what_it_finds_elsewhere() {
    for (name, text, found) in [
        ("a.py", "# cafe~\nx = 1\n", "a.py"),
        ("a.js", "// cafe~\ndebugger;\n", "a.js"),
        (
            "a.vue",
            "<!-- cafe~ --><template><p>x</p></template>\n",
            "a.vue",
        ),
        ("a.svelte", "<!-- cafe~ --><p>x</p>\n", "a.svelte"),
        ("a.astro", "<!-- cafe~ --><p>x</p>\n", "a.astro"),
        ("a.go", "// cafe~\npackage a\n", "govet/compile"),
        ("a.rb", "# cafe~\nx = 1\n", "rubocop/Lint/Syntax"),
        ("a.proto", "// cafe~\nsyntax = \"proto3\";\n", "buf/COMPILE"),
        ("a.tf", "# cafe~\nlocals {\n  a = 1\n}\n", "tflint/error"),
        (
            "Dockerfile",
            "# cafe~\nFROM a\nRUN cd /b\n",
            "hadolint/DL3003",
        ),
        (
            ".github/workflows/a.yml",
            "# cafe~\non: push\njobs: {}\n",
            "actionlint/",
        ),
        ("a.sh", "#!/bin/sh\n# cafe~\necho $1\n", "shellcheck/SC2086"),
        ("a.php", "<?php\n# cafe~\n$a = 1;\n", "mago/no-hash-comment"),
        (
            "a.c",
            "// cafe~\nint a(void) { return b; }\n",
            "clang-tidy/",
        ),
    ] {
        let is_left_out = match name {
            "a.php" => !cfg!(feature = "php"),
            "a.c" => !cfg!(target_os = "linux"),
            _ => false,
        };
        if is_left_out {
            continue;
        }
        let dir = project(&[(name, &latin(text))]);
        let output = rasp(dir.path(), &["lint"]);
        let said = said(&output);
        assert!(said.contains(found), "{name}: {said}");
        let only_warns = ["Dockerfile", "a.php", "a.sh"].contains(&name);
        assert!(!output.status.success() || only_warns, "{name}: {said}");
        assert!(!said.contains("no problems"), "{name}: {said}");
    }
}

const NAMES: [&str; 34] = [
    "a.sql",
    "a.py",
    "a.js",
    "a.ts",
    "a.vue",
    "a.svelte",
    "a.astro",
    "a.css",
    "a.scss",
    "a.html",
    "a.md",
    "a.mdx",
    "a.yaml",
    "a.sh",
    "Dockerfile",
    "a.go",
    "a.rs",
    "a.rb",
    "a.php",
    "a.java",
    "a.kt",
    "a.swift",
    "a.dart",
    "a.c",
    "a.cpp",
    "a.proto",
    "a.tf",
    "a.graphql",
    "a.hbs",
    "a.txt",
    "Makefile",
    "a.json",
    "a.toml",
    "a.ipynb",
];

#[test]
fn check_runs_its_rules_on_files_in_another_encoding() {
    let conflict = latin("cafe~\n<<<<<<< a\n1\n=======\n2\n>>>>>>> b\n");
    for name in NAMES {
        let dir = project(&[(name, &conflict)]);
        let output = rasp(dir.path(), &["check", name]);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(1), "{name}: {said}");
        assert!(said.contains("conflict-markers"), "{name}: {said}");
    }
}

#[test]
fn check_reports_json_and_toml_with_bytes_that_are_not_utf8() {
    for (name, text, rule) in [
        ("a.json", "{\n  \"a\": \"cafe~\"\n}\n", "json-syntax"),
        ("a.toml", "# b\na = \"cafe~\"\n", "toml-syntax"),
    ] {
        let dir = project(&[(name, &latin(text))]);
        for _ in 1..=2 {
            let output = rasp(dir.path(), &["check"]);
            let said = said(&output);
            assert_eq!(output.status.code(), Some(1), "{name}: {said}");
            assert!(said.contains(rule), "{name}: {said}");
            assert!(said.contains("a byte that is not UTF-8"), "{name}: {said}");
            assert!(said.contains("2:"), "{name}: {said}");
        }
        let off = format!("[rules]\n{rule} = \"off\"\n");
        std::fs::write(dir.path().join("rasp.toml"), off).unwrap();
        let output = rasp(dir.path(), &["check"]);
        assert_eq!(output.status.code(), Some(0), "{name}: {}", said(&output));
        std::fs::remove_file(dir.path().join("rasp.toml")).unwrap();
        std::fs::write(dir.path().join(name), text.replace('~', "\u{e9}")).unwrap();
        let output = rasp(dir.path(), &["check"]);
        assert_eq!(output.status.code(), Some(0), "{name}: {}", said(&output));
    }
    for (name, bytes) in [
        ("a.jsonl", latin("{\"a\": \"cafe~\"}\n")),
        ("a.css", latin("/* cafe~ */\n")),
        (
            "wide.json",
            "\u{feff}{\"a\": 1}\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect(),
        ),
    ] {
        let dir = project(&[(name, &bytes)]);
        let output = rasp(dir.path(), &["check"]);
        assert_eq!(output.status.code(), Some(0), "{name}: {}", said(&output));
    }
}
