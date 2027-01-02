#![cfg(unix)]

use std::path::Path;
use std::process::Command;

use serde_yaml_ng::Value;
use tempfile::TempDir;

fn steps() -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("action.yml");
    let action: Value = serde_yaml_ng::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    action["runs"]["steps"].as_sequence().unwrap().clone()
}

fn step(name: &str) -> Value {
    let named = |step: &Value| step["name"].as_str().unwrap().starts_with(name);
    steps().into_iter().find(named).unwrap()
}

struct Runner {
    folder: TempDir,
}

impl Runner {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        for name in ["temp", "bin", "home"] {
            std::fs::create_dir_all(folder.path().join(name)).unwrap();
        }
        Self { folder }
    }

    fn with_program(&self, name: &str, script: &str) {
        let path = self.folder.path().join("bin").join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        let made = Command::new("chmod").arg("+x").arg(&path).status().unwrap();
        assert!(made.success());
    }

    fn run(&self, name: &str, env: &[(&str, &str)]) -> (bool, String) {
        let root = self.folder.path();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let folders = std::iter::once(root.join("bin")).chain(std::env::split_paths(&path));
        let out = Command::new("bash")
            .args(["-c", step(name)["run"].as_str().unwrap()])
            .current_dir(root)
            .env("PATH", std::env::join_paths(folders).unwrap())
            .env("HOME", root.join("home"))
            .env("RUNNER_TEMP", root.join("temp"))
            .env("RUNNER_OS", "Linux")
            .env("RUNNER_ARCH", "X64")
            .env("GITHUB_PATH", root.join("path"))
            .env("GITHUB_OUTPUT", root.join("output"))
            .env_remove("RASP_STRICT")
            .envs(env.iter().copied())
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (
            out.status.success(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    }
}

const INPUTS: [(&str, &str); 5] = [
    ("RASP_INPUT_AUDIT", "false"),
    ("RASP_INPUT_CACHE", "true"),
    ("RASP_INPUT_DOCTOR", "false"),
    ("RASP_INPUT_RUN", "true"),
    ("RASP_INPUT_TRUST_LOCAL", "false"),
];

#[test]
fn an_input_that_is_neither_true_nor_false_fails_before_anything_is_left_out() {
    let runner = Runner::new();
    assert_eq!(
        steps()[0]["name"].as_str(),
        Some("Check the inputs"),
        "before the steps that ask for them"
    );
    let check = |input: &str, value: &str| {
        let given = INPUTS.map(|(name, usual)| (name, if name == input { value } else { usual }));
        runner.run("Check the inputs", &given)
    };
    for (input, _) in INPUTS {
        for value in ["true", "false", "True", "FALSE", ""] {
            let (passes, text) = check(input, value);
            assert!(passes && text.is_empty(), "{input}={value}: {text}");
        }
        for value in ["yes", "1", "on", "no", " true", "true\nfalse", "a\n::x"] {
            let (passes, text) = check(input, value);
            assert!(!passes, "{input}={value}");
            assert_eq!(text.lines().count(), 1, "{text}");
            assert!(text.starts_with("::error title=rasp::"), "{text}");
        }
    }
    assert!(check("RASP_INPUT_TRUST_LOCAL", "same-os").0);
    let (_, text) = check("RASP_INPUT_RUN", "yes");
    assert!(
        text.contains("run takes true or false, not \"yes\""),
        "{text}"
    );
    let (_, text) = check("RASP_INPUT_TRUST_LOCAL", "yes");
    assert!(text.contains("takes true, same-os or false"), "{text}");
}

#[test]
fn an_empty_input_means_the_default_in_every_condition() {
    for step in steps() {
        let name = step["name"].as_str().unwrap();
        let condition = step["if"].as_str().unwrap_or_default();
        let count = |text: String| condition.matches(&text).count();
        for on in ["run", "cache"] {
            let asks = count(format!("inputs.{on} "));
            let leaves_out = count(format!("inputs.{on} != 'false'"));
            assert_eq!(asks, leaves_out, "{name}: {condition}");
        }
        for off in ["doctor", "audit"] {
            let asks = count(format!("inputs.{off} "));
            let asked_for = count(format!("inputs.{off} == 'true'"));
            assert_eq!(asks, asked_for, "{name}: {condition}");
        }
    }
}

#[test]
fn arguments_on_several_lines_all_reach_rasp() {
    let runner = Runner::new();
    runner.with_program("rasp", "printf '<%s>' \"$@\"");
    for (step, input, before) in [
        ("rasp run", "RASP_ARGS", "<run><ci>"),
        (
            "rasp doctor",
            "RASP_DOCTOR_ARGS",
            "<doctor><--post><github>",
        ),
    ] {
        for (given, after) in [
            ("", ""),
            ("-j 2", "<-j><2>"),
            ("--a=*\n--b c\n", "<--a=*><--b><c>"),
            ("\n  --a\n\n  --b\n", "<--a><--b>"),
        ] {
            let env = [
                ("RASP_PIPELINE", "ci"),
                ("RASP_STRICT_INPUT", ""),
                (input, given),
            ];
            let (passes, text) = runner.run(step, &env);
            assert!(passes, "{text}");
            assert_eq!(text, format!("{before}{after}"), "{step} {given:?}");
        }
    }
}

#[test]
fn a_download_that_stands_still_ends() {
    let runner = Runner::new();
    runner.with_program("curl", "echo \"curl $*\" >> calls\ncase \"$*\" in\n  *SHA256SUMS*) exit 28 ;;\n  *) : > temp/rasp-download/rasp-x86_64-unknown-linux-musl.tar.xz ;;\nesac");
    let env = [
        ("RASP_VERSION", "0.1.10"),
        ("RASP_ACTION", "."),
        ("RASP_BINARY", ""),
        ("RASP_REPOSITORY", "acme/rasp"),
    ];
    let (passes, text) = runner.run("Install rasp", &env);
    assert!(!passes, "{text}");
    assert!(
        text.contains("::error title=rasp::https://github.com/acme/rasp/releases/download/v0.1.10/SHA256SUMS cannot be downloaded"),
        "{text}"
    );
    let calls = std::fs::read_to_string(runner.folder.path().join("calls")).unwrap();
    assert_eq!(calls.lines().count(), 2, "{calls}");
    for call in calls.lines() {
        for limit in ["--connect-timeout 20", "--speed-time 30", "--retry 3"] {
            assert!(call.contains(limit), "{call}");
        }
    }
}

#[test]
fn runners_with_another_processor_keep_their_own_cache() {
    let of = |arch: &str| {
        let runner = Runner::new();
        let env = [
            ("RUNNER_ARCH", arch),
            ("RASP_CACHE_KEY", ""),
            ("RASP_PIPELINE", "ci"),
            ("RASP_INSTALLED", "0.2.0"),
        ];
        let (passes, text) = runner.run("Locate the rasp cache", &env);
        assert!(passes, "{text}");
        let output = std::fs::read_to_string(runner.folder.path().join("output")).unwrap();
        let key = |line: &&str| line.starts_with("versioned=");
        output.lines().find(key).unwrap().to_owned()
    };
    assert_eq!(of("X64"), "versioned=rasp-Linux-X64-ci-0.2.0");
    assert_eq!(of("ARM64"), "versioned=rasp-Linux-ARM64-ci-0.2.0");
}
