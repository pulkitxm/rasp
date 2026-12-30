use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

#[path = "support/work_time.rs"]
mod work_time;

const FOUND: &str = "fast.cpp:1:5: warning: a finding [bugprone-reserved-identifier]";

#[derive(Clone, Copy)]
enum Slow {
    Waits,
    Works,
}

#[cfg(unix)]
fn fake_tidy(dir: &Path, log: &Path, slow: Slow) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join("clang-tidy");
    let slow = match slow {
        Slow::Waits => "sleep 600",
        Slow::Works => "while :; do :; done",
    };
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n*slow.cpp*) echo slow >> '{}'; {slow} ;;\n*fast.cpp*) echo '{FOUND}' ;;\nesac\nexit 0\n",
        log.display()
    );
    std::fs::write(&path, script).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

#[cfg(windows)]
fn fake_tidy(dir: &Path, log: &Path, slow: Slow) -> PathBuf {
    let path = dir.join("clang-tidy.cmd");
    let slow = match slow {
        Slow::Waits => "ping -n 601 127.0.0.1 >nul",
        Slow::Works => "for /L %%i in (0,0,1) do rem",
    };
    let script = format!(
        "@echo off\r\necho %* | findstr /C:\"slow.cpp\" >nul && goto slow\r\necho %* | findstr /C:\"fast.cpp\" >nul && echo {FOUND}\r\nexit /b 0\r\n:slow\r\necho slow>> \"{}\"\r\n{slow}\r\nexit /b 0\r\n",
        log.display()
    );
    std::fs::write(&path, script).unwrap_or_else(|error| panic!("{error}"));
    path
}

fn lint(root: &Path, tidy: &Path, cache: &Path) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_CLANG_TIDY", tidy)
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

fn failed(value: &serde_json::Value) -> Vec<String> {
    value["failed"].as_array().map_or_default(|failed| {
        failed
            .iter()
            .map(|f| f["message"].as_str().unwrap_or_default().to_owned())
            .collect()
    })
}

fn found(value: &serde_json::Value) -> Vec<String> {
    let found = value["diagnostics"].as_array().unwrap();
    let place = |key: &str, found: &serde_json::Value| {
        let text = found[key].as_str().unwrap_or_default();
        text.rsplit(['/', '\\']).next().unwrap().to_owned()
    };
    found
        .iter()
        .map(|found| format!("{} {}", place("path", found), place("rule", found)))
        .collect()
}

struct Lab {
    dir: tempfile::TempDir,
    tools: tempfile::TempDir,
    slow: Slow,
}

impl Lab {
    fn new(limit: u64, slow: Slow) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (rel, text) in [
            ("rasp.toml", format!("[limits]\ntimeout = {limit}\n")),
            ("slow.cpp", "int slow() { return 1; }\n".to_owned()),
            ("fast.cpp", "int fast() { return 2; }\n".to_owned()),
        ] {
            std::fs::write(dir.path().join(rel), text).unwrap();
        }
        let tools = tempfile::tempdir().unwrap();
        Self { dir, tools, slow }
    }

    fn lint(&self) -> (serde_json::Value, usize) {
        let log = self.tools.path().join("runs.log");
        let tidy = fake_tidy(self.tools.path(), &log, self.slow);
        let value = lint(self.dir.path(), &tidy, &self.tools.path().join("cache"));
        let slow_runs = std::fs::read_to_string(log).map_or(0, |log| log.lines().count());
        (value, slow_runs)
    }
}

fn slow_file_is_named(slow: Slow, reason: impl Fn(u64) -> String) {
    let run = |limit| {
        let lab = Lab::new(limit, slow);
        [lab.lint(), lab.lint()]
    };
    let ran_out = |[first, second]: &[(serde_json::Value, usize); 2], limit| {
        let ran_out = format!("fast.cpp: {}", reason(limit));
        let got_no_processor = matches!(slow, Slow::Works)
            && [first, second]
                .iter()
                .flat_map(|(value, _)| failed(value))
                .any(|said| said.contains("timed out after"));
        got_no_processor
            || failed(&first.0).iter().any(|said| said.ends_with(&ran_out))
            || first.1 == 0
            || second.1 <= first.1
    };
    let (limit, runs) = match slow {
        Slow::Waits => time_limit::enough(2, run, ran_out),
        Slow::Works => time_limit::enough_by(2, |limit| work_time::of(|| run(limit)), ran_out),
    };
    for (run, (value, slow_runs)) in (1..).zip(runs) {
        assert_eq!(
            failed(&value),
            [format!(
                "clang-tidy could not lint slow.cpp: {}",
                reason(limit)
            )],
            "run {run}: {value}"
        );
        assert_eq!(
            found(&value),
            ["fast.cpp bugprone-reserved-identifier"],
            "run {run}: {value}"
        );
        assert_eq!(value["summary"]["complete"], false, "{value}");
        assert_eq!(slow_runs, run, "the timed-out file was cached on run {run}");
    }
}

#[test]
fn a_file_past_the_time_limit_is_reported_alone_and_linted_again() {
    slow_file_is_named(Slow::Waits, |limit| {
        format!("clang-tidy timed out after {limit}s")
    });
}

#[test]
fn a_file_that_keeps_clang_tidy_busy_past_the_limit_is_reported_alone_and_linted_again() {
    slow_file_is_named(Slow::Works, |limit| {
        format!("clang-tidy used more than {limit}s of processor time")
    });
}

#[cfg(unix)]
#[test]
fn a_header_whose_only_includer_passes_the_time_limit_is_named_without_its_errors() {
    header_beside_a_slow_includer(
        "int get(Missing *f);\nint next(int a);\n",
        r#"echo "use.h:1:9: error: unknown type name 'Missing' [clang-diagnostic-error]"
  echo "use.h:2:5: warning: next [bugprone-reserved-identifier]"
  exit 1"#,
        &["clang-tidy/bugprone-reserved-identifier"],
    );
}

#[cfg(unix)]
#[test]
fn a_time_limit_of_the_includer_is_named_when_a_check_crashes_on_the_header() {
    header_beside_a_slow_includer(
        "#include \"dep.h\"\nint get(Missing *f);\n",
        r#"case "$*" in
  *-misc-crash*) echo "use.h:2:9: error: unknown type name 'Missing' [clang-diagnostic-error]" ;;
  *--config=*)
    echo "Stack dump:" >&2
    echo "1. ASTMatcher: Processing 'misc-crash' against:" >&2
    kill -SEGV $$
    ;;
  *) echo "use.h:1:10: error: 'dep.h' file not found [clang-diagnostic-error]" ;;
  esac
  exit 1"#,
        &[],
    );
}

#[cfg(unix)]
fn header_beside_a_slow_includer(header: &str, answer: &str, expected: &[&str]) {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    for (rel, text) in [
        ("rasp.toml", "[limits]\ntimeout = 2\n"),
        ("early.cpp", "#include \"use.h\"\n"),
        ("slow.cpp", "#include \"use.h\"\nint slow() { return 1; }\n"),
        ("lib/dep.h", "int dep(int a);\n"),
        ("use.h", header),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let tidy = tools.path().join("clang-tidy");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n*slow.cpp*) sleep 30 ;;\n*early.cpp*)\n  echo \"early.cpp:1:1: error: no type [clang-diagnostic-error]\"\n  exit 1\n  ;;\n*use.h*)\n  {answer}\n  ;;\nesac\n"
    );
    std::fs::write(&tidy, script).unwrap();
    std::fs::set_permissions(&tidy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cache = tools.path().join("cache");
    for run in 1..=2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "use.h"])
            .current_dir(root)
            .env("RASP_CLANG_TIDY", &tidy)
            .env("RASP_CACHE_DIR", &cache)
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let found = value["diagnostics"].as_array().unwrap();
        let rules: Vec<&str> = found
            .iter()
            .map(|found| found["rule"].as_str().unwrap())
            .collect();
        assert_eq!(rules, expected, "{run}: {value}");
        let failed = failed(&value);
        assert_eq!(failed.len(), 1, "{failed:?}");
        assert!(
            failed[0].ends_with("could not lint use.h: clang-tidy timed out after 2s"),
            "{failed:?}"
        );
        assert_eq!(output.status.code(), Some(2), "{value}");
    }
}
