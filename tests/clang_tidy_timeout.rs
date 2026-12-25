use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(unix)]
fn fake_tidy(dir: &Path, log: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join("clang-tidy");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *slow.cpp*) echo slow >> '{}'; sleep 30 ;; esac\nexit 0\n",
        log.display()
    );
    std::fs::write(&path, script).unwrap_or_else(|error| panic!("{error}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    path
}

#[cfg(windows)]
fn fake_tidy(dir: &Path, log: &Path) -> PathBuf {
    let path = dir.join("clang-tidy.cmd");
    let script = format!(
        "@echo off\r\necho %* | findstr /C:\"slow.cpp\" >nul || exit /b 0\r\necho slow>> \"{}\"\r\nping -n 31 127.0.0.1 >nul\r\nexit /b 0\r\n",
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

#[test]
fn a_file_past_the_time_limit_is_reported_alone_and_linted_again() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (rel, text) in [
        ("rasp.toml", "[limits]\ntimeout = 5\n"),
        ("slow.cpp", "int slow() { return 1; }\n"),
        ("fast.cpp", "int fast() { return 2; }\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap_or_else(|error| panic!("{error}"));
    }
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let log = tools.path().join("runs.log");
    let tidy = fake_tidy(tools.path(), &log);
    let cache = tools.path().join("cache");
    for run in 1..=2 {
        let started = Instant::now();
        let value = lint(root, &tidy, &cache);
        assert!(
            started.elapsed() < Duration::from_secs(28),
            "run {run}: {value}"
        );
        assert_eq!(
            failed(&value),
            ["clang-tidy could not lint slow.cpp: clang-tidy timed out after 5s"],
            "run {run}: {value}"
        );
        assert_eq!(value["summary"]["complete"], false, "{value}");
        let slow_runs = std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .count();
        assert_eq!(slow_runs, run, "the timed-out file was cached on run {run}");
    }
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
        ("slow.cpp", "#include \"use.h\"\nint slow() { return 1; }\n"),
        ("lib/dep.h", "int dep(int a);\n"),
        ("use.h", header),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let tidy = tools.path().join("clang-tidy");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n*slow.cpp*) sleep 30 ;;\n*use.h*)\n  {answer}\n  ;;\nesac\n"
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
            failed[0].contains("use.h: it does not compile on its own")
                && failed[0].contains("in slow.cpp (clang-tidy timed out after 2s)"),
            "{failed:?}"
        );
        assert_eq!(output.status.code(), Some(2), "{value}");
    }
}
