#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const SMALL: &str = r#"{"comments":[{"file":"small.sh","line":2,"endLine":2,"column":6,"endColumn":8,"level":"info","code":2086,"message":"Double quote to prevent globbing and word splitting.","fix":null}]}"#;

fn fake_shellcheck(dir: &Path, log: &Path) -> PathBuf {
    let path = dir.join("shellcheck");
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$*\" in *big.sh*) sleep 600 ;; esac\ncase \"$*\" in *small.sh*) echo '{SMALL}' ;; *) echo '{{\"comments\":[]}}' ;; esac\nexit 1\n",
        log.display()
    );
    std::fs::write(&path, script).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

fn lint(root: &Path, shellcheck: &Path, cache: &Path) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_SHELLCHECK", shellcheck)
        .env("RASP_CACHE_DIR", cache)
        .env_remove("RASP_NO_CACHE")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "rasp lint printed invalid JSON ({error}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

struct Run {
    value: serde_json::Value,
    alone: usize,
}

fn lint_twice(limit: u64) -> [Run; 2] {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in [
        ("rasp.toml", format!("[limits]\ntimeout = {limit}\n")),
        ("big.sh", "#!/bin/sh\necho big\n".to_owned()),
        ("small.sh", "#!/bin/sh\necho $1\n".to_owned()),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let log = tools.path().join("runs.log");
    let shellcheck = fake_shellcheck(tools.path(), &log);
    std::array::from_fn(|_| {
        let value = lint(root, &shellcheck, &tools.path().join("cache"));
        let alone = std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "--format=json1 -- big.sh")
            .count();
        Run { value, alone }
    })
}

fn failed(run: &Run) -> Vec<&str> {
    run.value["failed"].as_array().map_or_default(|failed| {
        failed
            .iter()
            .map(|f| f["message"].as_str().unwrap_or_default())
            .collect()
    })
}

#[test]
fn a_stopped_batch_keeps_its_other_files_and_names_the_one_at_fault() {
    let (limit, runs) = time_limit::enough(6, lint_twice, |runs, _| {
        let [first, second] = runs;
        runs.iter()
            .any(|run| failed(run).iter().any(|said| said.contains("small.sh:")))
            || first.alone == 0
            || second.alone <= first.alone
    });
    for (at, run) in (1..).zip(runs) {
        let value = &run.value;
        let found: Vec<(&str, &str)> =
            value["diagnostics"]
                .as_array()
                .map_or_default(|diagnostics| {
                    diagnostics
                        .iter()
                        .map(|d| {
                            (
                                d["path"].as_str().unwrap_or_default(),
                                d["rule"].as_str().unwrap_or_default(),
                            )
                        })
                        .collect()
                });
        assert_eq!(
            found,
            [("small.sh", "shellcheck/SC2086")],
            "run {at}: {value}"
        );
        assert_eq!(value["summary"]["complete"], false, "run {at}: {value}");
        assert_eq!(
            failed(&run),
            [format!(
                "shellcheck could not lint big.sh: shellcheck timed out after {limit}s"
            )],
            "run {at}: {value}"
        );
        assert_eq!(run.alone, at, "big.sh was not rerun alone on run {at}");
    }
}

const EMBEDDED: &str = r#"#!/bin/sh
found=
for file in "$@"; do
  case "$file" in -*|json) continue ;; esac
  if grep -q SLOW "$file"; then sleep 600; fi
  if grep -q UNQUOTED "$file"; then
    found="$found,{\"file\":\"$file\",\"line\":2,\"column\":6,\"level\":\"info\",\"code\":2086,\"message\":\"quote it\"}"
  fi
done
echo "[${found#,}]"
exit 1
"#;

fn lint_embedded(limit: u64) -> serde_json::Value {
    let limits = format!("[limits]\ntimeout = {limit}\n");
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    let workflow = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo SLOW\n      - run: echo UNQUOTED\n";
    for (rel, text) in [
        (".git/HEAD", ""),
        ("rasp.toml", limits.as_str()),
        (
            "Dockerfile",
            "FROM alpine:3.20\nRUN echo SLOW\nWORKDIR /app\nRUN echo UNQUOTED\n",
        ),
        (".github/workflows/ci.yml", workflow),
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap_or(root))
            .unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    }
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let shellcheck = tools.path().join("shellcheck");
    std::fs::write(&shellcheck, EMBEDDED).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    lint(root, &shellcheck, &tools.path().join("cache"))
}

#[test]
fn a_stopped_embedded_script_keeps_the_findings_of_the_others() {
    let (limit, value) = time_limit::enough(4, lint_embedded, |value, _| {
        value["diagnostics"].as_array().map_or(0, Vec::len) < 2
    });
    let mut found: Vec<(&str, &str)> =
        value["diagnostics"]
            .as_array()
            .map_or_default(|diagnostics| {
                diagnostics
                    .iter()
                    .map(|d| {
                        (
                            d["path"].as_str().unwrap_or_default(),
                            d["rule"].as_str().unwrap_or_default(),
                        )
                    })
                    .collect()
            });
    found.sort_unstable();
    assert_eq!(
        found,
        [
            (".github/workflows/ci.yml", "actionlint/shellcheck"),
            ("Dockerfile", "hadolint/SC2086")
        ],
        "{value}"
    );
    let mut failed: Vec<&str> = value["failed"].as_array().map_or_default(|failed| {
        failed
            .iter()
            .map(|f| f["message"].as_str().unwrap_or_default())
            .collect()
    });
    failed.sort_unstable();
    assert_eq!(
        failed,
        [(".github/workflows/ci.yml", 6), ("Dockerfile", 2)].map(|(file, line)| format!(
            "shellcheck could not lint {file}: shellcheck timed out after {limit}s on the script at line {line}"
        )),
        "{value}"
    );
}

fn many_steps(root: &Path, count: usize) {
    use std::fmt::Write as _;
    let mut workflow = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n".to_owned();
    for step in 0..count {
        writeln!(workflow, "      - run: echo UNQUOTED {step}")
            .unwrap_or_else(|error| panic!("{error}"));
    }
    for (rel, text) in [
        (".git/HEAD", ""),
        ("rasp.toml", "[limits]\ntimeout = 1\n"),
        (".github/workflows/ci.yml", workflow.as_str()),
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap_or(root))
            .unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    }
}

fn lint_steps(count: usize, script: &str) -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    many_steps(dir.path(), count);
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let shellcheck = tools.path().join("shellcheck");
    std::fs::write(&shellcheck, script).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    lint(dir.path(), &shellcheck, &tools.path().join("cache"))
}

#[test]
fn a_shellcheck_that_always_hangs_or_fails_is_given_up_soon() {
    for (script, reason) in [
        ("sleep 600", "timed out"),
        ("echo broken >&2\nexit 127", "broken"),
    ] {
        let calls = tempfile::NamedTempFile::new().unwrap_or_else(|error| panic!("{error}"));
        let path = calls.path().display();
        let value = lint_steps(200, &format!("#!/bin/sh\necho >> '{path}'\n{script}\n"));
        let calls = std::fs::read_to_string(calls.path()).unwrap_or_else(|error| panic!("{error}"));
        let calls = calls.lines().count();
        assert!((1..=16).contains(&calls), "{calls} calls: {value}");
        assert_eq!(value["summary"]["complete"], false, "{value}");
        let failed = value["failed"].as_array().map_or(0, Vec::len);
        assert!((1..=16).contains(&failed), "{failed}: {value}");
        assert!(value["failed"].to_string().contains(reason), "{value}");
    }
}

#[test]
fn many_scripts_that_crash_shellcheck_do_not_hide_the_others() {
    let script = EMBEDDED.replacen(
        "found=\n",
        "found=\nif grep -qs 'UNQUOTED 1\\?[0-9]$' -- \"$@\"; then kill -SEGV $$; fi\n",
        1,
    );
    let value = lint_steps(30, &script);
    let found = value["diagnostics"].as_array().map_or(0, Vec::len);
    let failed = value["failed"].as_array().map_or(0, Vec::len);
    assert_eq!((found, failed), (10, 20), "{value}");
}

#[test]
fn a_script_with_a_broken_answer_does_not_hide_the_others() {
    let script = EMBEDDED.replacen(
        "found=\n",
        "found=\nif grep -qs 'UNQUOTED 7$' -- \"$@\"; then echo '[{'; exit 1; fi\n",
        1,
    );
    let value = lint_steps(20, &script);
    let found = value["diagnostics"].as_array().map_or(0, Vec::len);
    assert_eq!(found, 19, "{value}");
    let failed = value["failed"].to_string();
    assert!(failed.contains("script at line 13"), "{value}");
}
