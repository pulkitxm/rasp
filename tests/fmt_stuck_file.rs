#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const FORMATTER: &str = r#"#!/bin/sh
echo "$*" >> "$LOG"
case "$*" in *Slow.*) sleep 600 ;; esac
case "$*" in
  *--stdin-name=*)
    cat > /dev/null
    echo formatted
    ;;
  *--in-place*)
    for file in "$@"; do
      case "$file" in *.swift) echo formatted > "$file" ;; esac
    done
    ;;
  *.dart*) ;;
  *)
    cat > /dev/null
    echo formatted
    ;;
esac
"#;

struct Run {
    code: Option<i32>,
    limit: u64,
    texts: Vec<String>,
    report: String,
    log: String,
}

fn fmt(files: &[(&str, &str)]) -> Run {
    let (_, run) = time_limit::enough(
        4,
        |limit| fmt_within(limit, files),
        |run, _| {
            files
                .iter()
                .zip(&run.texts)
                .any(|((rel, _), text)| !rel.starts_with("Slow.") && text != "formatted\n")
        },
    );
    run
}

fn fmt_within(limit: u64, files: &[(&str, &str)]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &Path, text: &str| std::fs::write(rel, text).unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    write(
        &dir.path().join("rasp.toml"),
        &format!("[limits]\ntimeout = {limit}\n"),
    );
    for (rel, text) in files {
        write(&dir.path().join(rel), text);
    }
    let tools = tempfile::tempdir().unwrap();
    let formatter = tools.path().join("formatter");
    write(&formatter, FORMATTER);
    std::fs::set_permissions(&formatter, std::fs::Permissions::from_mode(0o755)).unwrap();
    let log = tools.path().join("runs.log");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env("RASP_DART", &formatter)
        .env("RASP_SWIFT_FORMAT", &formatter)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("LOG", &log)
        .output()
        .unwrap();
    Run {
        limit,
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
    for ext in ["swift", "dart"] {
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
            run.report.contains(&format!(
                "failed Slow.{ext}  formatter timed out after {}s",
                run.limit
            )),
            "{ext}: {}",
            run.report
        );
        assert_eq!(run.code, Some(2), "{}", run.report);
        let halvings = 3;
        let stuck = run.log.lines().filter(|run| run.contains("Slow.")).count();
        assert!(
            (1..=1 + halvings).contains(&stuck),
            "{ext}: {stuck} runs waited for the limit"
        );
    }
}
