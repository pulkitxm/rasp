use std::path::Path;
use std::process::Command;

fn found(root: &Path) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--format", "compact"])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    let lines = printed.lines().filter(|line| line.contains("no-comments"));
    lines
        .map(|line| {
            let mut parts = line.split(':');
            let (file, row) = (parts.next().unwrap(), parts.next().unwrap());
            format!("{file}:{row}")
        })
        .collect()
}

#[test]
fn comments_are_found_outside_of_texts_only() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), "[rules]\nno-comments = \"warn\"\n").unwrap();
    for (name, text) in [
        (
            "a.kt",
            "val a = \"\"\"\n  \"src/**\" \"b/**/c\"\n\"\"\"\n// first note\nval b = 1 /* c /* d */ e */\n",
        ),
        (
            "b.swift",
            "let a = \"\"\"\n  \"/*\"\n  \"\"\"\nfunc b() {}\n// second note\n",
        ),
        (
            "c.php",
            "<p>don't # a</p>\n<?php\n$a = '# b';\n$c = <<<D\n// e\nD;\n#[F]\nfunction f() {} # third note\n",
        ),
    ] {
        std::fs::write(root.join(name), text).unwrap();
    }
    let mut lines = found(root);
    lines.sort_unstable();
    assert_eq!(lines, ["a.kt:4", "a.kt:5", "b.swift:5", "c.php:8"]);
}
