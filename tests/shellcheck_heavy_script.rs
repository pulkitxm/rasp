#![cfg(unix)]

use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const HEAVY_WITH_DATAFLOW: &str = r#"#!/bin/sh
case "$*" in
*--extended-analysis=false*) ;;
*)
  exec python3 -c 'import time; held = b"x" * (600 * 1024 * 1024); time.sleep(30)'
  ;;
esac
printf '{"comments":['
separator=
for code in 2034 2086 2223; do
  printf '%s{"file":"heavy.sh","line":2,"endLine":2,"column":1,"endColumn":4,"level":"warning","code":%s,"message":"m","fix":null}' "$separator" "$code"
  separator=,
done
printf ']}'
exit 1
"#;

const RULES: [&str; 9] = [
    "SC2086", "SC2223", "SC2248", "SC2317", "SC2318", "SC2319", "SC2320", "SC2324", "SC2329",
];

fn write(path: PathBuf, text: &str) -> PathBuf {
    std::fs::write(&path, text).unwrap_or_else(|error| panic!("{error}"));
    path
}

fn texts<'a>(value: &'a serde_json::Value, list: &str, key: &str) -> Vec<&'a str> {
    value[list].as_array().map_or_default(|items| {
        items
            .iter()
            .map(|item| item[key].as_str().unwrap_or_default())
            .collect()
    })
}

#[test]
fn a_script_too_heavy_for_the_dataflow_analysis_keeps_every_other_finding() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    drop(write(root.join("rasp.toml"), "[limits]\nmemory = 200\n"));
    drop(write(root.join("heavy.sh"), "#!/bin/sh\nx=1\n"));
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let shellcheck = write(tools.path().join("shellcheck"), HEAVY_WITH_DATAFLOW);
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_SHELLCHECK", &shellcheck)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        texts(&report, "diagnostics", "rule"),
        ["shellcheck/SC2034"],
        "{report}"
    );
    let failed = texts(&report, "failed", "message");
    assert_eq!(failed.len(), 1, "{report}");
    assert!(
        failed.iter().all(|message| {
            message.starts_with(
                "shellcheck could not lint heavy.sh: shellcheck used more than 200 MiB of memory while it followed the data flow, so only the rules that work without it ran; ",
            ) && ["SC2086", "SC2223", "SC2248", "SC2317 to SC2320", "SC2324", "SC2329"]
                .iter()
                .all(|rules| message.contains(rules))
        }),
        "{report}"
    );
    assert_eq!(output.status.code(), Some(2), "{report}");
}

fn beside_a_hanging_script(limit: u64) -> (serde_json::Value, String) {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let limits = format!("[limits]\ntimeout = {limit}\n");
    drop(write(root.join("rasp.toml"), &limits));
    for name in ["a.sh", "b.sh", "hang.sh"] {
        drop(write(root.join(name), "#!/bin/sh\nx=1\n"));
    }
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let log = tools.path().join("runs.log");
    let shellcheck = write(
        tools.path().join("shellcheck"),
        "#!/bin/sh\necho \"$*\" >> \"$LOG\"\ncase \"$*\" in *hang.sh*) exec sleep 600 ;; esac\necho '{\"comments\": []}'\n",
    );
    std::fs::set_permissions(&shellcheck, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_SHELLCHECK", &shellcheck)
        .env("RASP_NO_CACHE", "1")
        .env("LOG", &log)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    let runs = std::fs::read_to_string(&log).unwrap_or_else(|error| panic!("{error}"));
    (report, runs)
}

#[test]
fn a_hanging_script_is_not_waited_for_beside_the_others_again() {
    let (limit, (report, runs)) =
        time_limit::enough(3, beside_a_hanging_script, |(report, _), _| {
            texts(report, "failed", "message").len() > 1
        });
    let failed = texts(&report, "failed", "message");
    assert_eq!(failed.len(), 1, "{report}");
    let wanted = format!("shellcheck could not lint hang.sh: shellcheck timed out after {limit}s");
    assert!(
        failed.iter().all(|message| message.starts_with(&wanted)),
        "{report}"
    );
    let again: Vec<&str> = runs
        .lines()
        .filter(|run| run.contains("--extended-analysis=false -- "))
        .collect();
    assert_eq!(again.len(), 1, "{runs}");
    assert!(again.iter().all(|run| !run.contains("a.sh")), "{runs}");
}

type Comment = (u64, u64, u64, String);

fn comments(shellcheck: &Path, script: &Path, analysis: &str) -> BTreeSet<Comment> {
    let output = Command::new(shellcheck)
        .args(["--norc", "--format=json1", "--enable=all"])
        .arg(format!("--extended-analysis={analysis}"))
        .arg(script)
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    report["comments"].as_array().map_or_default(|comments| {
        comments
            .iter()
            .map(|comment| {
                (
                    comment["code"].as_u64().unwrap_or_default(),
                    comment["line"].as_u64().unwrap_or_default(),
                    comment["column"].as_u64().unwrap_or_default(),
                    comment["message"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    })
}

#[test]
fn only_the_named_rules_depend_on_the_dataflow_analysis() {
    let Some(shellcheck) = std::env::var_os("RASP_PARITY_SHELLCHECK").map(PathBuf::from) else {
        return;
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shell/dataflow.sh");
    let full = comments(&shellcheck, &script, "true");
    let without = comments(&shellcheck, &script, "false");
    let differ: BTreeSet<String> = full
        .symmetric_difference(&without)
        .map(|(code, ..)| format!("SC{code}"))
        .collect();
    assert_eq!(differ.iter().map(String::as_str).collect::<Vec<_>>(), RULES);
    assert!(full.intersection(&without).count() > 0);
}

#[test]
fn scripts_beside_a_heavy_one_are_checked_as_if_it_were_light() {
    let Some(shellcheck) = std::env::var_os("RASP_PARITY_SHELLCHECK").map(PathBuf::from) else {
        return;
    };
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let stops_heavy = write(
        tools.path().join("shellcheck"),
        &format!(
            "#!/bin/sh\nhold() {{\n  exec python3 -c 'import time; held = b\"x\" * (600 * 1024 * 1024); time.sleep(30)'\n}}\ncase \"$*\" in\n*worse.sh*) hold ;;\n*--extended-analysis=false*) ;;\n*heavy.sh*) hold ;;\nesac\nexec '{}' \"$@\"\n",
            shellcheck.display()
        ),
    );
    std::fs::set_permissions(&stops_heavy, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    let lint = |shellcheck: &Path, memory: u32, worse: &str| {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let root = dir.path();
        for folder in [".git", "lib dir"] {
            std::fs::create_dir_all(root.join(folder)).unwrap_or_else(|error| panic!("{error}"));
        }
        for (rel, text) in [
            ("rasp.toml", format!("[limits]\nmemory = {memory}\n")),
            (
                "heavy.sh",
                "#!/bin/sh\n. './lib dir/set.sh'\necho \"$name $lost\"\n".to_owned(),
            ),
            (
                "lib dir/set.sh",
                "#!/bin/sh\nname=1\ndie() { exit 1; }\n".to_owned(),
            ),
            (worse, "#!/bin/sh\necho worse\n".to_owned()),
            (
                "names.sh",
                "#!/bin/sh\nfind . -name heavy.sh\necho $1 `date`\n".to_owned(),
            ),
            (
                "reads.sh",
                "#!/bin/sh\r\ncase $1 in\n*) . './lib dir/set.sh'; echo $name \"$none\" ;;\nesac\ndie\necho never"
                    .to_owned(),
            ),
        ] {
            drop(write(root.join(rel), &text));
        }
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(root)
            .env("RASP_SHELLCHECK", shellcheck)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
        report
    };
    for (other, stopped) in [("worse.sh", 2), ("mild.sh", 1)] {
        let light = lint(&shellcheck, 4096, other);
        let heavy = lint(&stops_heavy, 300, other);
        assert_eq!(texts(&light, "failed", "message"), [""; 0], "{light}");
        let failed = texts(&heavy, "failed", "message");
        assert_eq!(failed.len(), stopped, "{heavy}");
        assert!(
            failed.iter().any(|message| {
                message.contains("could not lint heavy.sh") && message.contains("SC2086")
            }),
            "{heavy}"
        );
        assert!(texts(&light, "diagnostics", "rule").contains(&"shellcheck/SC2317"));
        assert_eq!(heavy["diagnostics"], light["diagnostics"]);
    }
}
