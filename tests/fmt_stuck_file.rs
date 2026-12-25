#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const FORMATTER: &str = r#"#!/bin/sh
case "$*" in *-version*) exit 0 ;; esac
echo "$*" >> "$LOG"
case "$*" in *Slow.*) sleep 60 ;; esac
case "$*" in *--stdin-name=*) echo formatted; exit 0 ;; esac
for file in "$@"; do
  case "$file" in
  *.kt|*.java) echo formatted > "$file" ;;
  --reporter=json,output=*) echo '[]' > "${file#--reporter=json,output=}" ;;
  esac
done
"#;

struct Run {
    code: Option<i32>,
    texts: Vec<String>,
    report: String,
    log: String,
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
    let log = tools.path().join("runs.log");
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env("RASP_JAVA", &formatter)
        .env("RASP_DART", &formatter)
        .env("RASP_KTLINT", &formatter)
        .env("RASP_GOOGLE_JAVA_FORMAT", &formatter)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("LOG", &log)
        .output()
        .unwrap();
    Run {
        took: started.elapsed(),
        texts: files
            .iter()
            .map(|(rel, _)| std::fs::read_to_string(dir.path().join(rel)).unwrap())
            .collect(),
        report: String::from_utf8([output.stdout, output.stderr].concat()).unwrap(),
        code: output.status.code(),
        log: std::fs::read_to_string(log).unwrap(),
    }
}

#[test]
fn a_file_that_the_formatter_never_finishes_fails_alone() {
    for ext in ["kt", "java", "dart"] {
        let names: Vec<String> = ["A", "B", "Slow", "Y", "Z"]
            .iter()
            .map(|name| format!("{name}.{ext}"))
            .collect();
        let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x\n")).collect();
        let run = fmt(&files);
        assert_eq!(
            run.texts,
            [
                "formatted\n",
                "formatted\n",
                "x\n",
                "formatted\n",
                "formatted\n"
            ],
            "{ext}: {}",
            run.report
        );
        assert!(
            run.report
                .contains(&format!("failed Slow.{ext}  formatter timed out after 2s")),
            "{ext}: {}",
            run.report
        );
        assert_eq!(run.code, Some(2), "{}", run.report);
        assert!(run.took < Duration::from_secs(20), "{ext}: {:?}", run.took);
    }
}

#[test]
fn a_large_file_is_formatted_in_a_run_of_its_own() {
    for ext in ["kt", "java"] {
        let (small, large) = (format!("A.{ext}"), format!("Large.{ext}"));
        let text = "x\n".repeat(100_000);
        let run = fmt(&[(&small, "x\n"), (&large, &text)]);
        assert_eq!(run.texts, ["formatted\n", "formatted\n"], "{}", run.report);
        assert_eq!(run.code, Some(0), "{}", run.report);
        let alone = |line: &str| line.ends_with(&large) && !line.contains(&format!(" {small} "));
        assert!(run.log.lines().any(alone), "{}", run.log);
    }
}
