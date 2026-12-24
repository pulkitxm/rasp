#![cfg(unix)]

use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const HEAVY_WITH_DATAFLOW: &str = r#"#!/bin/sh
case "$*" in
*--extended-analysis=false*) ;;
*)
  exec python3 -c 'import time; held = b"x" * (600 * 1024 * 1024); time.sleep(30)'
  ;;
esac
printf '{"comments":['
separator=
for code in 2034 2064 2086 2223; do
  printf '%s{"file":"heavy.sh","line":2,"endLine":2,"column":1,"endColumn":4,"level":"warning","code":%s,"message":"m","fix":null}' "$separator" "$code"
  separator=,
done
printf ']}'
exit 1
"#;

const RULES: [&str; 12] = [
    "SC2064", "SC2071", "SC2086", "SC2218", "SC2223", "SC2248", "SC2317", "SC2318", "SC2319",
    "SC2320", "SC2324", "SC2329",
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
                "shellcheck could not lint heavy.sh: shellcheck used more than 200 MiB of memory in its dataflow analysis, so ",
            ) && RULES.iter().all(|rule| message.contains(rule))
        }),
        "{report}"
    );
    assert_eq!(output.status.code(), Some(1), "{report}");
}

fn official() -> Option<PathBuf> {
    let shellcheck = std::env::var_os("RASP_PARITY_SHELLCHECK").map(PathBuf::from);
    assert!(
        shellcheck.is_some() || std::env::var_os("CI").is_none(),
        "RASP_PARITY_SHELLCHECK must point at the official tool in CI"
    );
    shellcheck
}

const RULES_ACROSS_FILES: [&str; 15] = [
    "SC2004", "SC2030", "SC2031", "SC2034", "SC2119", "SC2120", "SC2128", "SC2153", "SC2154",
    "SC2164", "SC2178", "SC2179", "SC2310", "SC2311", "SC2312",
];

type Comment = (u64, u64, u64, String);

fn comments(shellcheck: &Path, scripts: &[&str], analysis: &str) -> BTreeSet<Comment> {
    let output = Command::new(shellcheck)
        .args(["--norc", "--format=json1", "--enable=all"])
        .arg(format!("--extended-analysis={analysis}"))
        .args(scripts)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shell"))
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    report["comments"].as_array().map_or_default(|comments| {
        comments
            .iter()
            .filter(|comment| comment["file"].as_str() == scripts.first().copied())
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
    let Some(shellcheck) = official() else {
        return;
    };
    let full = comments(&shellcheck, &["dataflow.sh"], "true");
    let without = comments(&shellcheck, &["dataflow.sh"], "false");
    let differ: BTreeSet<String> = full
        .symmetric_difference(&without)
        .map(|(code, ..)| format!("SC{code}"))
        .collect();
    assert_eq!(differ.iter().map(String::as_str).collect::<Vec<_>>(), RULES);
    assert!(full.intersection(&without).count() > 0);
}

#[test]
fn only_the_named_rules_depend_on_a_sourced_script() {
    let Some(shellcheck) = official() else {
        return;
    };
    let full = comments(&shellcheck, &["sources.sh", "sourced.sh"], "false");
    let without = comments(&shellcheck, &["sources.sh"], "false");
    let differ: BTreeSet<String> = full
        .symmetric_difference(&without)
        .map(|(code, ..)| format!("SC{code}"))
        .filter(|rule| rule != "SC1091" && !RULES.contains(&rule.as_str()))
        .collect();
    assert_eq!(
        differ.iter().map(String::as_str).collect::<Vec<_>>(),
        RULES_ACROSS_FILES
    );
}

#[test]
fn scripts_beside_a_heavy_one_are_checked_as_if_it_were_light() {
    let Some(shellcheck) = official() else {
        return;
    };
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let log = tools.path().join("runs.log");
    let stops_heavy = write(
        tools.path().join("shellcheck"),
        &format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\nhold() {{\n  exec python3 -c 'import time; held = b\"x\" * (600 * 1024 * 1024); time.sleep(30)'\n}}\ncase \"$*\" in\n*worse.sh*) hold ;;\n*--extended-analysis=false*) ;;\n*heavy.sh*) hold ;;\nesac\nexec '{}' \"$@\"\n",
            log.display(),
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
            ("uses.sh", format!("#!/bin/sh\n. ./{worse}\necho `date`\n")),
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
    for (other, stopped) in [("worse.sh", 3), ("mild.sh", 1)] {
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
        assert_eq!(
            failed.iter().any(|message| {
                message.contains("could not lint uses.sh: a script that it sources was stopped")
            }),
            other == "worse.sh",
            "{heavy}"
        );
        assert!(texts(&light, "diagnostics", "rule").contains(&"shellcheck/SC2317"));
        assert_eq!(heavy["diagnostics"], light["diagnostics"]);
    }
    let runs = std::fs::read_to_string(log).unwrap_or_else(|error| panic!("{error}"));
    let again = |run: &&str| run.contains("--extended-analysis=false") && run.contains("worse.sh");
    assert_eq!(runs.lines().filter(again).count(), 1, "{runs}");
}

#[test]
fn a_script_that_sources_a_heavy_one_gets_no_false_findings_and_is_named() {
    let Some(shellcheck) = official() else {
        return;
    };
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let stops_heavy = write(
        tools.path().join("shellcheck"),
        &format!(
            "#!/bin/sh\ncase \"$*\" in\n*--extended-analysis=false*) ;;\n*heavy.sh*) exec python3 -c 'import time; held = b\"x\" * (600 * 1024 * 1024); time.sleep(30)' ;;\nesac\nexec '{}' \"$@\"\n",
            shellcheck.display()
        ),
    );
    std::fs::set_permissions(&stops_heavy, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    let lint = |shellcheck: &Path, memory: u32| {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let root = dir.path();
        std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
        for (rel, text) in [
            ("rasp.toml", format!("[limits]\nmemory = {memory}\n")),
            (
                "heavy.sh",
                "#!/bin/bash\nname=1\necho \"$given\"\ncalled\ncount=1\ncount+=1\necho \"$count\"\n"
                    .to_owned(),
            ),
            (
                "user.sh",
                "#!/bin/bash\ngiven=2\ncalled() { echo called; }\n. ./heavy.sh\necho \"$name\"\nunused=1\n"
                    .to_owned(),
            ),
            (
                "apart.sh",
                "#!/bin/bash\nlow=1\nhigh=2\nif [ $low > $high ]; then echo $1; fi\nlow+=1\n".to_owned(),
            ),
            (
                "indirect.sh",
                "#!/bin/bash\n. ./user.sh\necho $count\n".to_owned(),
            ),
            (
                "quiet.sh",
                "#!/bin/bash\n# shellcheck disable=SC1091\n. ./heavy.sh\necho $count\n".to_owned(),
            ),
            (
                "declared.sh",
                "#!/bin/bash\n# shellcheck source=heavy.sh disable=SC1091\n. \"$1\"\necho $count\n".to_owned(),
            ),
            (
                "runs.sh",
                "#!/bin/bash\n./heavy.sh\necho $1\n".to_owned(),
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
    let light = lint(&shellcheck, 4096);
    let heavy = lint(&stops_heavy, 300);
    assert_eq!(texts(&light, "failed", "message"), [""; 0], "{light}");
    let failed = texts(&heavy, "failed", "message");
    assert_eq!(failed.len(), 5, "{heavy}");
    let stopped = "a script that it sources was stopped";
    for (script, reason) in [
        ("heavy.sh", "in its dataflow analysis"),
        ("user.sh", stopped),
        ("indirect.sh", stopped),
        ("quiet.sh", stopped),
        ("declared.sh", stopped),
    ] {
        assert!(
            failed.iter().any(|message| {
                message.contains(&format!("could not lint {script}"))
                    && message.contains(reason)
                    && RULES.iter().all(|rule| message.contains(rule))
            }),
            "{heavy}"
        );
    }
    let of = |report: &serde_json::Value, script: &str| -> Vec<serde_json::Value> {
        report["diagnostics"].as_array().map_or_default(|found| {
            let own = |found: &&serde_json::Value| found["path"] == script;
            found.iter().filter(own).cloned().collect()
        })
    };
    assert!(texts(&light, "diagnostics", "rule").contains(&"shellcheck/SC2071"));
    assert!(texts(&light, "diagnostics", "rule").contains(&"shellcheck/SC2034"));
    assert!(of(&light, "quiet.sh").is_empty(), "{light}");
    assert!(!of(&light, "runs.sh").is_empty(), "{light}");
    for script in [
        "apart.sh",
        "user.sh",
        "indirect.sh",
        "quiet.sh",
        "declared.sh",
        "runs.sh",
    ] {
        assert_eq!(of(&heavy, script), of(&light, script), "{heavy}");
    }
}

fn scripts_around_a_heavy_one() -> Vec<(String, String)> {
    let sources = [
        "\\. ./a/lib/set.sh",
        ". \\\n  ./a/lib/set.sh",
        ". a/lib/\"set\".sh",
        "2>/dev/null . a/lib/set.sh",
        "x=\"a b\" . a/lib/set.sh",
        ". ./link.sh",
        ". ./now/lib/set.sh",
        "# shellcheck source=a/lib/set.sh\n. \"$1\"",
    ];
    let mut files = vec![
        (
            "a/lib/set.sh".to_owned(),
            "#!/bin/sh\ncount=1\ndie() { exit 1; }\n".to_owned(),
        ),
        ("b/lib/set.sh".to_owned(), "#!/bin/sh\nother=1\n".to_owned()),
        (
            "same.sh".to_owned(),
            "#!/bin/sh\n. ./b/lib/set.sh\necho $1 \"$other\"\n".to_owned(),
        ),
        (
            "usage.sh".to_owned(),
            "#!/bin/sh\necho 'run (source a/lib/set.sh)'\n# then; . a/lib/set.sh\necho $1\n"
                .to_owned(),
        ),
    ];
    for (user, source) in [
        ("one.sh", "loud0.sh"),
        ("two.sh", "one.sh"),
        ("three.sh", "two.sh"),
    ] {
        files.push((
            user.to_owned(),
            format!("#!/bin/sh\n. ./{source}\ndie\necho never\n"),
        ));
    }
    for (at, source) in sources.iter().enumerate() {
        let body = format!("{source}\necho $count\ndie\necho never\n");
        files.push((format!("loud{at}.sh"), format!("#!/bin/sh\n{body}")));
        files.push((
            format!("quiet{at}.sh"),
            format!("#!/bin/sh\n# shellcheck disable=SC1091,SC2034\n{body}"),
        ));
    }
    files
}

#[test]
fn every_way_to_source_a_heavy_script_is_found_and_no_other_script_is_named() {
    let Some(shellcheck) = official() else {
        return;
    };
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let stops_heavy = write(
        tools.path().join("shellcheck"),
        &format!(
            "#!/bin/sh\nhold() {{\n  exec python3 -c 'import time; held = b\"x\" * (600 * 1024 * 1024); time.sleep(30)'\n}}\ncase \"$ALONE $*\" in\n1*usage.sh*a/lib/set.sh*) hold ;;\n*--extended-analysis=false*) ;;\n*a/lib/set.sh*) hold ;;\nesac\nexec '{}' \"$@\"\n",
            shellcheck.display()
        ),
    );
    std::fs::set_permissions(&stops_heavy, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    let files = scripts_around_a_heavy_one();
    let lint = |shellcheck: &Path, memory: u32, alone: &str| {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let root = dir.path();
        for folder in [".git", "a/lib", "b/lib"] {
            std::fs::create_dir_all(root.join(folder)).unwrap_or_else(|error| panic!("{error}"));
        }
        drop(write(
            root.join("rasp.toml"),
            &format!("[limits]\nmemory = {memory}\n"),
        ));
        for (rel, text) in &files {
            drop(write(root.join(rel), text));
        }
        for (target, link) in [("a/lib/set.sh", "link.sh"), ("a", "now")] {
            std::os::unix::fs::symlink(target, root.join(link))
                .unwrap_or_else(|error| panic!("{error}"));
        }
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(root)
            .env("RASP_SHELLCHECK", shellcheck)
            .env("RASP_NO_CACHE", "1")
            .env("ALONE", alone)
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        serde_json::from_slice::<serde_json::Value>(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}"))
    };
    let light = lint(&shellcheck, 4096, "");
    assert_eq!(texts(&light, "failed", "message"), [""; 0], "{light}");
    let of = |report: &serde_json::Value, script: &str| -> BTreeSet<String> {
        report["diagnostics"].as_array().map_or_default(|found| {
            found
                .iter()
                .filter(|found| found["path"] == script)
                .map(|found| format!("{} {}", found["line"], found["rule"]))
                .collect()
        })
    };
    for alone in ["", "1"] {
        let heavy = lint(&stops_heavy, 300, alone);
        let named: BTreeSet<&str> = files
            .iter()
            .map(|(rel, _)| rel.as_str())
            .filter(|rel| {
                texts(&heavy, "failed", "message")
                    .iter()
                    .any(|message| message.contains(&format!("could not lint {rel}:")))
            })
            .collect();
        let users = files
            .iter()
            .map(|(rel, _)| rel.as_str())
            .filter(|rel| !["b/lib/set.sh", "same.sh", "usage.sh"].contains(rel));
        assert_eq!(named, users.collect(), "{heavy}");
        for (script, _) in &files {
            let (expected, found) = (of(&light, script), of(&heavy, script));
            assert!(
                found.is_subset(&expected),
                "{script}: {found:?} {expected:?}"
            );
            assert!(
                named.contains(script.as_str()) || found == expected,
                "{script}: {found:?} {expected:?}"
            );
        }
    }
}

#[test]
fn scripts_too_heavy_only_together_are_checked_with_what_they_source() {
    let Some(shellcheck) = official() else {
        return;
    };
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let light = "#!/bin/sh\necho $1\n";
    let user = "#!/bin/sh\n. ./set.sh\necho $count\ndie\necho never\n";
    let set = "#!/bin/sh\ncount=1\ndie() { exit 1; }\n";
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    drop(write(root.join("rasp.toml"), "[limits]\nmemory = 300\n"));
    for (rel, text) in [
        ("light.sh", light),
        ("user.sh", user),
        ("other.sh", user),
        ("set.sh", set),
    ] {
        drop(write(root.join(rel), text));
    }
    let lint = |holds: &str| {
        let wrapper = write(
            tools.path().join("shellcheck"),
            &format!(
                "#!/bin/sh\ncase \"$*\" in\n{holds}) exec python3 -c 'import time; held = b\"x\" * (600 * 1024 * 1024); time.sleep(30)' ;;\nesac\nexec '{}' \"$@\"\n",
                shellcheck.display()
            ),
        );
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|error| panic!("{error}"));
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(root)
            .env("RASP_SHELLCHECK", wrapper)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        serde_json::from_slice::<serde_json::Value>(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}"))
    };
    let whole = lint("none");
    assert_eq!(texts(&whole, "diagnostics", "path").len(), 4, "{whole}");
    for holds in ["*light.sh*set.sh*", "*other.sh*user.sh*"] {
        let apart = lint(holds);
        assert_eq!(texts(&apart, "failed", "message"), [""; 0], "{apart}");
        assert_eq!(apart["diagnostics"], whole["diagnostics"], "{apart}");
    }
    let never = lint("*user.sh*set.sh*|*set.sh*user.sh*");
    let failed = texts(&never, "failed", "message");
    assert_eq!(failed.len(), 1, "{never}");
    assert!(
        failed.iter().all(|message| {
            message.contains("could not lint user.sh: ")
                && message.contains("together with the scripts that it sources")
                && RULES_ACROSS_FILES.iter().all(|rule| message.contains(rule))
        }),
        "{never}"
    );
    assert!(
        !texts(&never, "diagnostics", "path").contains(&"user.sh"),
        "{never}"
    );
}
