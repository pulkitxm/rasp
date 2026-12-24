#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const RUSTFMT: &str = r#"#!/bin/sh
echo run >> "$LOG"
case "$*" in *--print-config*) exit ;; esac
last=
for file in "$@"; do last="$file"; done
case "$last" in *.rs) ;; *) sed 's/  */ /g'; exit ;; esac
"#;

fn runs(together: &str, sources: &[(String, &str)]) -> (usize, Vec<String>, Option<i32>) {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let rustfmt = tools.path().join("rustfmt");
    std::fs::write(&rustfmt, format!("{RUSTFMT}{together}\n")).unwrap();
    std::fs::set_permissions(&rustfmt, std::fs::Permissions::from_mode(0o755)).unwrap();
    for (rel, text) in sources {
        let path = project.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let log = tools.path().join("runs");
    let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(project.path())
        .env("RASP_RUSTFMT", &rustfmt)
        .env("RASP_NO_CACHE", "1")
        .env("LOG", &log)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
        .status;
    let read = |root: &Path, rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    (
        std::fs::read_to_string(log).unwrap().lines().count(),
        sources
            .iter()
            .map(|(rel, _)| read(project.path(), rel))
            .collect(),
        status.code(),
    )
}

const IN_PLACE: &str = r#"for file in "$@"; do
  case "$file" in *.rs) sed 's/  */ /g' "$file" > "$file.new" && mv "$file.new" "$file" ;; esac
done"#;

#[test]
fn many_files_take_few_runs_and_a_run_that_did_nothing_is_not_trusted() {
    let sources: Vec<(String, &str)> = (0..100)
        .map(|at| (format!("src folder/{at}.rs"), "fn  a() {}\n"))
        .collect();
    for (together, few) in [(IN_PLACE, true), ("exit 0", false), ("exit 1", false)] {
        let (runs, texts, status) = runs(together, &sources);
        assert_eq!(status, Some(0), "{together}");
        assert!(texts.iter().all(|text| text == "fn a() {}\n"), "{together}");
        assert_eq!(runs <= 10, few, "{together}: {runs}");
        assert_eq!(runs >= 100, !few, "{together}: {runs}");
    }
}

#[test]
fn a_file_that_names_module_files_runs_alone() {
    let sources = [
        ("a.rs".to_owned(), "mod  b;\n"),
        ("b.rs".to_owned(), "fn  b() {}\n"),
        ("c.rs".to_owned(), "fn  c() {}\n"),
    ];
    let follows = format!("case \"$*\" in */a.rs*) exit 9 ;; esac\n{IN_PLACE}");
    let (runs, texts, status) = runs(&follows, &sources);
    assert_eq!(status, Some(0));
    assert_eq!(texts, ["mod b;\n", "fn b() {}\n", "fn c() {}\n"]);
    assert!(runs <= 4, "{runs}");
}
