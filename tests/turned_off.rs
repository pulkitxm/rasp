use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::Builder::new()
            .prefix("turned off ")
            .tempdir()
            .unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap().join("project");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self { _dir: dir, root }
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn lint(&self, args: &[&str]) -> (Option<i32>, Value) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json"])
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.root.with_file_name("cache"))
            .env_remove("GITHUB_ACTIONS")
            .env_remove("RASP_STRICT")
            .output()
            .unwrap();
        let report = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!("{error}: {}", String::from_utf8_lossy(&output.stderr));
        });
        (output.status.code(), report)
    }
}

fn found(report: &Value) -> Vec<(&str, &str)> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["path"].as_str().unwrap(),
                item["rule"].as_str().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_script_can_source_one_that_shellcheck_is_off_for() {
    let quiet = "#!/bin/sh\ngreeting=`date`\n";
    let project = Project::new(&[
        ("lib/x.sh", quiet),
        ("a.sh", "#!/bin/sh\n. lib/x.sh\necho \"$greeting\"\n"),
        (
            "rasp.toml",
            "[[overrides]]\nfiles = [\"lib/**\"]\nrules = { shellcheck = \"off\" }\n",
        ),
    ]);
    for args in [&[][..], &[], &["--strict"], &["--fix"]] {
        let (code, report) = project.lint(args);
        assert_eq!(code, Some(0), "{args:?}: {report}");
        assert!(found(&report).is_empty(), "{args:?}: {report}");
        assert_eq!(report["filesChecked"], 1, "{args:?}: {report}");
        let skipped = report["skipped"].as_array().unwrap();
        assert_eq!(skipped.len(), 1, "{args:?}: {report}");
        assert_eq!(skipped[0]["path"], "lib/x.sh", "{args:?}: {report}");
        assert_eq!(skipped[0]["byDesign"], true, "{args:?}: {report}");
        assert_eq!(project.read("lib/x.sh"), quiet);
    }
}

#[test]
fn a_workflow_gets_shellcheck_back_from_an_override() {
    let workflow =
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: a=1\n";
    let (ci, deploy) = (".github/workflows/ci.yml", ".github/workflows/deploy.yml");
    for back_on in [
        "actionlint = \"warn\"",
        "\"actionlint/shellcheck\" = \"warn\"",
    ] {
        let config = format!(
            "[rules]\n\"actionlint/shellcheck\" = \"off\"\n\n[[overrides]]\nfiles = [\"{deploy}\"]\nrules = {{ {back_on} }}\n"
        );
        let project = Project::new(&[(ci, workflow), (deploy, workflow), ("rasp.toml", &config)]);
        for _ in 0..2 {
            let (code, report) = project.lint(&[]);
            assert_eq!(code, Some(0), "{back_on}: {report}");
            assert_eq!(
                found(&report),
                [(deploy, "actionlint/shellcheck")],
                "{back_on}: {report}"
            );
        }
        std::fs::write(project.root.join("rasp.toml"), "").unwrap();
        let (_, report) = project.lint(&[]);
        assert_eq!(found(&report).len(), 2, "{back_on}: {report}");
    }
}
