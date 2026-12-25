#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn comment(line: usize, code: usize) -> String {
    format!(
        r#"{{"file":"deep flow.sh","line":{line},"endLine":{line},"column":1,"endColumn":2,"level":"info","code":{code},"message":"found","fix":null}}"#
    )
}

fn fake_shellcheck(dir: &Path) -> PathBuf {
    let path = dir.join("shellcheck");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n*--extended-analysis=false*) [ -z \"$BROKEN\" ] || exit 9; echo '{{\"comments\":[{},{},{}]}}'; exit 1 ;;\n*deep*) exec python3 -c 'import time; held = b\"x\" * (600 * 1024 * 1024); time.sleep(30)' ;;\nesac\necho '{{\"comments\":[]}}'\n",
        comment(2, 2046),
        comment(3, 2086),
        comment(3, 2223)
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn a_script_whose_data_flow_is_too_large_is_linted_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in [
        ("rasp.toml", "[limits]\nmemory = 100\n"),
        ("deep flow.sh", "#!/bin/sh\necho $(id)\necho $1\n"),
        ("small.sh", "#!/bin/sh\necho 1\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = fake_shellcheck(tools.path());
    for run in 1..=2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(root)
            .env("RASP_SHELLCHECK", &shellcheck)
            .env("RASP_CACHE_DIR", tools.path().join("cache"))
            .env_remove("RASP_NO_CACHE")
            .env("HOME", tools.path())
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("SHELLCHECK_OPTS")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let rules: Vec<&str> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["rule"].as_str().unwrap())
            .collect();
        assert_eq!(rules, ["shellcheck/SC2046"], "run {run}: {report}");
        assert_eq!(report["summary"]["complete"], false, "run {run}: {report}");
        let failed: Vec<&str> = report["failed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["message"].as_str().unwrap())
            .collect();
        assert_eq!(
            failed,
            [
                "shellcheck could not lint deep flow.sh: shellcheck used more than 100 MiB of memory while it followed the data flow, so only the rules that work without it ran; SC2071 between variables, SC2086, SC2218, SC2223, SC2248, SC2317 to SC2320, SC2324 and SC2329 were left out"
            ],
            "run {run}"
        );
        assert_eq!(output.status.code(), Some(2), "run {run}");
    }
}

#[test]
fn a_second_run_that_breaks_keeps_the_other_scripts_findings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), "[limits]\nmemory = 100\n").unwrap();
    std::fs::write(root.join("deep.sh"), "#!/bin/sh\necho $(id)\n").unwrap();
    let tools = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--no-cache", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_SHELLCHECK", fake_shellcheck(tools.path()))
        .env("BROKEN", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    assert_eq!(
        failed[0]["message"],
        "shellcheck could not lint deep.sh: shellcheck used more than 100 MiB of memory"
    );
}

#[test]
fn a_shellcheck_that_breaks_on_found_files_fails_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("small.sh"), "#!/bin/sh\necho 1\n").unwrap();
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = tools.path().join("shellcheck");
    std::fs::write(&shellcheck, "#!/bin/sh\necho broken >&2\nexit 4\n").unwrap();
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(root)
        .env("RASP_SHELLCHECK", &shellcheck)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("shellcheck failed: broken"), "{text}");
    assert_eq!(output.status.code(), Some(2), "{text}");
}

fn managed_shellcheck() -> PathBuf {
    let managed = std::env::var_os("RASP_TOOLS_DIR").map_or_else(
        || Path::new(env!("CARGO_TARGET_TMPDIR")).join("rasp-tools"),
        PathBuf::from,
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("a.sh"), "#!/bin/sh\n").unwrap();
    let first = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--no-cache", "."])
        .current_dir(dir.path())
        .env("RASP_TOOLS_DIR", &managed)
        .output()
        .unwrap();
    assert!(first.status.success(), "{first:?}");
    std::fs::read_dir(managed)
        .unwrap()
        .map(|entry| entry.unwrap().path().join("shellcheck"))
        .find(|path| path.is_file())
        .unwrap()
}

#[test]
fn scripts_beside_a_heavy_one_are_linted_with_the_scripts_they_read_and_only_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in [
        ("rasp.toml", "[limits]\nmemory = 200\n"),
        ("heavy.sh", "#!/bin/sh\nheavy=1\necho \"$heavy\" $(id)\n"),
        ("lib.sh", "#!/bin/sh\nexport shared=1\n"),
        (
            "reads heavy.sh",
            "#!/bin/sh\n. ./heavy.sh\necho \"$heavy\" $1\n",
        ),
        (
            "reads lib.sh",
            "#!/bin/sh\n. ./lib.sh\necho \"$shared\" $1\n",
        ),
        (
            "reads maybe.sh",
            "#!/bin/sh\n# shellcheck source=lib.sh\n[ -n \"$1\" ] && {\n  . \"$1\"\n}\necho \"$shared\"\n",
        ),
        ("tar.sh", "#!/bin/sh\ntar -c heavy.sh $1\n"),
        ("unknown.sh", "#!/bin/sh\necho \"$nothing\"\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let wrapper = tools.path().join("shellcheck");
    let script = format!(
        r#"#!/bin/sh
echo run >> "$RUNS"
heavy= light=
for arg in "$@"; do
  [ "$arg" = heavy.sh ] && heavy=1
  [ "$arg" = --extended-analysis=false ] && light=1
done
if [ -n "$heavy" ] && [ -z "$light" ]; then
  exec python3 -c 'import time; held = b"x" * (900 * 1024 * 1024); time.sleep(30)'
fi
exec "{}" "$@"
"#,
        managed_shellcheck().display()
    );
    std::fs::write(&wrapper, script).unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let runs = tools.path().join("runs");
    let lint = || {
        drop(std::fs::remove_file(&runs));
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(root)
            .env("RASP_SHELLCHECK", &wrapper)
            .env("RUNS", &runs)
            .env("RASP_CACHE_DIR", tools.path().join("cache"))
            .env_remove("RASP_NO_CACHE")
            .env("HOME", tools.path())
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("SHELLCHECK_OPTS")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let texts = |list: &str, keys: [&str; 2]| -> Vec<String> {
            let items = report[list].as_array().unwrap().iter();
            let mut texts: Vec<String> = items
                .map(|item| {
                    keys.map(|key| item[key].as_str().unwrap_or_default())
                        .join(" ")
                })
                .collect();
            texts.sort();
            texts
        };
        let started = std::fs::read_to_string(&runs).unwrap_or_default();
        (
            texts("diagnostics", ["path", "rule"]),
            texts("failed", ["tool", "message"]),
            started.lines().count(),
        )
    };
    let (found, failed, first) = lint();
    assert_eq!(
        found,
        [
            "heavy.sh shellcheck/SC2046",
            "reads lib.sh shellcheck/SC2086",
            "tar.sh shellcheck/SC2086",
            "unknown.sh shellcheck/SC2154",
        ],
        "{failed:?}"
    );
    assert_eq!(failed.len(), 2, "{failed:?}");
    assert!(
        failed[0].contains("could not lint heavy.sh: shellcheck used more than 200 MiB"),
        "{failed:?}"
    );
    assert!(
        failed[1].contains("could not lint reads heavy.sh: it reads heavy.sh, and shellcheck used"),
        "{failed:?}"
    );
    assert_eq!(first, 9);
    assert_eq!(lint(), (found.clone(), failed, 0));
    let raised = "[limits]\nmemory = 201\n";
    std::fs::write(root.join("rasp.toml"), raised).unwrap();
    let (again, renamed, runs) = lint();
    assert_eq!((again, runs), (found, first));
    assert!(renamed[0].contains("201 MiB"), "{renamed:?}");
}

#[test]
fn a_script_that_crashes_shellcheck_is_named_wherever_it_stands() {
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = tools.path().join("shellcheck");
    let script = r#"#!/bin/sh
echo run >> "$RUNS"
case "$*" in *zz*) echo broken >&2; exit 9 ;; esac
case "$*" in *aa.sh*) echo '{"comments":[{"file":"aa.sh","line":2,"endLine":2,"column":1,"endColumn":2,"level":"info","code":2046,"message":"found","fix":null}]}'; exit 1 ;; esac
echo '{"comments":[]}'
"#;
    std::fs::write(&shellcheck, script).unwrap();
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755)).unwrap();
    for (scripts, starts) in [(256, 260), (257, 11)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for at in 0..scripts - 2 {
            std::fs::write(root.join(format!("b{at:03}.sh")), "#!/bin/sh\necho 1\n").unwrap();
        }
        for name in ["aa.sh", "zz.sh"] {
            std::fs::write(root.join(name), "#!/bin/sh\necho 1\n").unwrap();
        }
        let runs = tools.path().join(format!("runs{scripts}"));
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(root)
            .env("RASP_SHELLCHECK", &shellcheck)
            .env("RUNS", &runs)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let failed = report["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{scripts}: {failed:?}");
        let message = failed[0]["message"].as_str().unwrap();
        assert!(
            message.contains("could not lint zz.sh: shellcheck failed: broken"),
            "{scripts}: {message}"
        );
        let found = report["diagnostics"].as_array().unwrap();
        assert_eq!(found.len(), 1, "{scripts}: {found:?}");
        assert_eq!(output.status.code(), Some(2));
        let started = std::fs::read_to_string(&runs).unwrap();
        let started = started.lines().count();
        assert!(started <= starts, "{scripts}: {started}");
    }
}

#[test]
fn an_error_in_the_config_is_told_once_with_or_without_a_script_that_is_too_large() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), "[limits]\nmemory = 100\n").unwrap();
    std::fs::write(root.join("deep flow.sh"), "#!/bin/sh\necho $(id)\n").unwrap();
    std::fs::write(root.join("small.sh"), "#!/bin/sh\necho 1\n").unwrap();
    std::fs::write(root.join(".shellcheckrc"), "disable = SC1091\n").unwrap();
    let tools = tempfile::tempdir().unwrap();
    let shellcheck = fake_shellcheck(tools.path());
    let text = std::fs::read_to_string(&shellcheck).unwrap();
    let config = root.join(".shellcheckrc");
    let broken = comment(1, 1134).replace("deep flow.sh", &config.to_string_lossy());
    let other = broken.replace("found", "another");
    let every = format!("{broken},{broken},{other}");
    let with_config = text
        .replace(&comment(2, 2046), &format!("{},{every}", comment(2, 2046)))
        .replace("\"comments\":[]", &format!("\"comments\":[{every}]"));
    std::fs::write(&shellcheck, with_config).unwrap();
    let config_only = vec!["shellcheck/SC1134 another", "shellcheck/SC1134 found"];
    let with_script = [&config_only[..], &["shellcheck/SC2046 found"]].concat();
    for (paths, expected) in [(".", &with_script), ("small.sh", &config_only)] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--no-cache", "--output-format", "json", paths])
            .current_dir(&root)
            .env("RASP_SHELLCHECK", &shellcheck)
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let mut rows: Vec<String> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                let text = |key: &str| item[key].as_str().unwrap().to_owned();
                format!("{} {}", text("rule"), text("message"))
            })
            .collect();
        rows.sort_unstable();
        assert_eq!(&rows, expected, "{paths}: {report}");
    }
}
