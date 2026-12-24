#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;
use std::sync::Mutex;

type Files = &'static [(&'static str, &'static str)];

const FORMATTERS: [(&str, &str, Files); 11] = [
    ("SHFMT", "shfmt", &[("a.sh", "#!/bin/sh\necho   hi\n")]),
    (
        "SWIFT_FORMAT",
        "swift-format",
        &[("a.swift", "let  a = 1\n")],
    ),
    ("JAVA", "ktlint", &[("a.kt", "val  a = 1\n")]),
    (
        "GOOGLE_JAVA_FORMAT",
        "google-java-format",
        &[("A.java", "class  A {}\n")],
    ),
    ("DART", "dart", &[("a.dart", "int  a = 1;\n")]),
    (
        "TERRAFORM",
        "terraform",
        &[("a.tf", "locals {\n  a   = 1\n}\n")],
    ),
    ("RUSTFMT", "rustfmt", &[("a.rs", "fn  main() {}\n")]),
    ("CLANG_FORMAT", "clang-format", &[("a.c", "int  a;\n")]),
    (
        "BUF",
        "buf",
        &[("a.proto", "syntax  = \"proto3\";\npackage a;\n")],
    ),
    ("MAGO", "mago", &[("a.php", "<?php\necho  1;\n")]),
    ("RUBOCOP", "rubocop", &[("a.rb", "puts   1\n")]),
];

const FAILURES: [(&str, &str); 7] = [
    ("a crash", "echo boom >&2\nexit 1"),
    ("a crash after half of the text", "printf 'x'\nexit 1"),
    ("a kill", "kill -KILL $$"),
    ("a kill after half of the text", "printf 'x'\nkill -KILL $$"),
    ("nothing at all", "cat > /dev/null\nexit 0"),
    ("an odd exit code without a word", "exit 77"),
    ("no end", "exec sleep 60"),
];

const EDITS_IN_PLACE: [&str; 1] = ["google-java-format"];
const LIMIT: &str = "[limits]\ntimeout = 1\n";
const JAVA_VERSION: &str =
    "case \" $* \" in *\" -version \"*) echo 'openjdk version \"21.0.1\"' >&2; exit 0;; esac\n";

fn wrong_answers(variable: &str, name: &str, files: Files) -> Vec<String> {
    let mut wrong = Vec::new();
    for (what, body) in FAILURES {
        if what == "nothing at all" && EDITS_IN_PLACE.contains(&name) {
            continue;
        }
        let dir = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (file, text) in files {
            std::fs::write(root.join(file), text).unwrap();
        }
        if what == "no end" {
            std::fs::write(root.join("rasp.toml"), LIMIT).unwrap();
        }
        let tool = cache.path().join("fake");
        let version = if variable == "JAVA" { JAVA_VERSION } else { "" };
        std::fs::write(&tool, format!("#!/bin/sh\n{version}{body}\n")).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        for args in [&["fmt", "--check"][..], &["fmt"], &["fmt", "--check"]] {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(args)
                .current_dir(&root)
                .env("RASP_CACHE_DIR", cache.path().join("cache"))
                .env(format!("RASP_{variable}"), &tool)
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            let said = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let context = format!("{name}, {what}, {args:?}: {said}");
            for (file, text) in files {
                if std::fs::read_to_string(root.join(file)).unwrap() != *text {
                    wrong.push(format!("changed the file: {context}"));
                }
                if output.status.code() != Some(2) || !said.contains(file) {
                    wrong.push(format!("exit {:?}: {context}", output.status.code()));
                }
            }
        }
    }
    wrong
}

#[test]
fn a_formatter_that_gives_no_answer_never_means_formatted() {
    let wrong = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for (variable, name, files) in FORMATTERS {
            let wrong = &wrong;
            drop(scope.spawn(move || {
                let found = wrong_answers(variable, name, files);
                wrong.lock().unwrap().extend(found);
            }));
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
