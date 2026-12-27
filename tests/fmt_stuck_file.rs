#![cfg(unix)]

use std::path::Path;
use std::process::Command;

#[path = "support/fake_formatter.rs"]
mod fake_formatter;
#[path = "support/time_limit.rs"]
mod time_limit;

struct Run {
    code: Option<i32>,
    texts: Vec<String>,
    report: String,
    log: String,
}

fn fmt(files: &[(&str, &str)]) -> (u64, Run) {
    time_limit::enough(
        4,
        |limit| fmt_within(limit, files),
        |run, _| {
            files
                .iter()
                .zip(&run.texts)
                .any(|((rel, _), text)| !rel.starts_with("Slow.") && text != "formatted\n")
        },
    )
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
    let formatter = fake_formatter::that_prints(
        tools.path(),
        "echo \"$*\" >> \"$LOG\"\ncase \"$*\" in *Slow.*) exec sleep 600 ;; esac\ncat > /dev/null\necho formatted",
    );
    let log = tools.path().join("runs.log");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env(fake_formatter::VARIABLE, &formatter)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("LOG", &log)
        .output()
        .unwrap();
    Run {
        texts: files
            .iter()
            .map(|(rel, _)| std::fs::read_to_string(dir.path().join(rel)).unwrap())
            .collect(),
        code: output.status.code(),
        report: String::from_utf8([output.stdout, output.stderr].concat()).unwrap(),
        log: std::fs::read_to_string(log).unwrap(),
    }
}

#[test]
fn a_file_that_the_formatter_never_finishes_fails_alone() {
    let names: Vec<String> = ["A", "B", "Slow", "Y", "Z"]
        .iter()
        .map(|name| format!("{name}.rb"))
        .collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x\n")).collect();
    let (limit, run) = fmt(&files);
    assert_eq!(
        run.texts,
        [
            "formatted\n",
            "formatted\n",
            "x\n",
            "formatted\n",
            "formatted\n"
        ],
        "{}",
        run.report
    );
    assert!(
        run.report
            .contains(&format!("failed Slow.rb  rubocop timed out after {limit}s")),
        "{}",
        run.report
    );
    assert_eq!(run.code, Some(2), "{}", run.report);
    let halvings = 3;
    let stuck = run.log.lines().filter(|run| run.contains("Slow.")).count();
    assert!(
        (1..=1 + halvings).contains(&stuck),
        "{stuck} runs waited for the limit"
    );
}
