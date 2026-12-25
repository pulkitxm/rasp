#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const FORMATTER: &str = r#"#!/bin/sh
case "$*" in
  *--in-place*)
    for file in "$@"; do
      case "$file" in *.swift) ;; *) continue ;; esac
      if grep -q slow "$file"; then sleep 60; fi
      echo formatted > "$file"
    done
    ;;
  *)
    text=$(cat)
    case "$text" in *slow*) sleep 60 ;; esac
    echo formatted
    ;;
esac
"#;

struct Run {
    texts: Vec<String>,
    report: String,
    code: Option<i32>,
    took: Duration,
}

fn fmt(files: &[(&str, &str)]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &Path, text: &str| std::fs::write(rel, text).unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    write(&dir.path().join("rasp.toml"), "[limits]\ntimeout = 2\n");
    for (rel, text) in files {
        write(&dir.path().join(rel), text);
    }
    let tools = tempfile::tempdir().unwrap();
    let formatter = tools.path().join("formatter");
    write(&formatter, FORMATTER);
    std::fs::set_permissions(&formatter, std::fs::Permissions::from_mode(0o755)).unwrap();
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env("RASP_SWIFT_FORMAT", &formatter)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .output()
        .unwrap();
    Run {
        took: started.elapsed(),
        texts: files
            .iter()
            .map(|(rel, _)| std::fs::read_to_string(dir.path().join(rel)).unwrap())
            .collect(),
        report: String::from_utf8(output.stdout).unwrap(),
        code: output.status.code(),
    }
}

#[test]
fn a_file_that_the_formatter_never_finishes_fails_alone() {
    let run = fmt(&[
        ("a.swift", "x\n"),
        ("b.swift", "x\n"),
        ("stuck.swift", "slow\n"),
        ("y.swift", "x\n"),
        ("z.swift", "x\n"),
    ]);
    assert_eq!(
        run.texts,
        [
            "formatted\n",
            "formatted\n",
            "slow\n",
            "formatted\n",
            "formatted\n"
        ],
        "{}",
        run.report
    );
    assert!(
        run.report
            .contains("stuck.swift  formatter timed out after 2s"),
        "{}",
        run.report
    );
    assert_eq!(run.code, Some(2), "{}", run.report);
    assert!(run.took < Duration::from_secs(20), "{:?}", run.took);
}
