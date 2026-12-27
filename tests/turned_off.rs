use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

#[cfg(unix)]
#[path = "support/time_limit.rs"]
mod time_limit;

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    from: &'static str,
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
        Self {
            _dir: dir,
            root,
            from: "",
        }
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    #[cfg(unix)]
    fn runnable(&self, path: &str) -> String {
        use std::os::unix::fs::PermissionsExt as _;
        let path = self.root.join(path);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.to_str().unwrap().to_owned()
    }

    fn lint(&self, args: &[&str]) -> (Option<i32>, Value) {
        self.lint_with(args, &[])
    }

    fn lint_with(&self, args: &[&str], env: &[(&str, &str)]) -> (Option<i32>, Value) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json"])
            .args(args)
            .current_dir(self.root.join(self.from))
            .env("RASP_CACHE_DIR", self.root.with_file_name("cache"))
            .env_remove("GITHUB_ACTIONS")
            .env_remove("RASP_STRICT")
            .envs(env.iter().copied())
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

const LIB_IS_OFF: &str = "[[overrides]]\nfiles = [\"lib/**\"]\nrules = { shellcheck = \"off\" }\n";

#[test]
fn a_script_can_source_one_that_shellcheck_is_off_for() {
    let quiet = "#!/bin/sh\ngreeting=`date`\n";
    let project = Project::new(&[
        ("lib/x.sh", quiet),
        ("a.sh", "#!/bin/sh\n. lib/x.sh\necho \"$greeting\"\n"),
        ("rasp.toml", LIB_IS_OFF),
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

#[test]
fn a_script_is_found_however_the_one_that_sources_it_writes_its_path() {
    for line in [
        "\\. \"$DIR/lib/my lib.sh\"",
        ". ./lib/my\\ lib.sh",
        ". \\\n  './lib/my lib.sh'",
        "x=`. './lib/my lib.sh'; echo \"$greeting\"`; echo \"$x\"",
        "case \"$1\" in\n  a). \"lib/my lib.sh\" ;;\nesac",
    ] {
        let script = format!("#!/bin/bash\n{line}\necho \"$greeting\"\n");
        let project = Project::new(&[
            ("lib/my lib.sh", "#!/bin/sh\ngreeting=hi\nexport greeting\n"),
            ("a.sh", &script),
            ("rasp.toml", LIB_IS_OFF),
        ]);
        let (_, report) = project.lint(&[]);
        for item in found(&report) {
            assert!(
                !matches!(item.1, "shellcheck/SC1091" | "shellcheck/SC2154"),
                "{line}: {report}"
            );
        }
        assert_eq!(report["filesChecked"], 1, "{line}: {report}");
    }
}

#[test]
fn every_folder_can_have_its_own_script_of_the_same_name() {
    let paths: Vec<(String, String)> = (0..40)
        .map(|n| (format!("p{n:02}/run.sh"), format!("p{n:02}/lib/env.sh")))
        .collect();
    let run = "#!/bin/sh\nset -e\n# shellcheck disable=SC1091\n. \"$(dirname \"$0\" | tr -d '(')\"/lib/env.sh || exit 1\necho \"$greeting\"\n. ./made/later.sh\n";
    let mut files = vec![
        (".shellcheckrc", "source-path=SCRIPTDIR\n"),
        (
            "rasp.toml",
            "[[overrides]]\nfiles = [\"**/lib/**\"]\nrules = { shellcheck = \"off\" }\n",
        ),
    ];
    for (script, lib) in &paths {
        files.push((script, run));
        files.push((lib, "#!/bin/sh\ngreeting=hi\nexport greeting\n"));
    }
    let project = Project::new(&files);
    for _ in 0..2 {
        let (code, report) = project.lint(&[]);
        assert_eq!(code, Some(0), "{report}");
        let wanted: Vec<_> = paths
            .iter()
            .map(|(script, _)| (script.as_str(), "shellcheck/SC1091"))
            .collect();
        assert_eq!(found(&report), wanted, "{report}");
        assert_eq!(report["diagnostics"][0]["line"], 6, "{report}");
        assert_eq!(report["filesChecked"], 40, "{report}");
    }
}

#[cfg(unix)]
#[test]
fn a_slow_script_that_shellcheck_is_off_for_stops_no_other() {
    let fake = "#!/bin/sh\ncase \"$*\" in\n*slow.sh*) exec sleep 600 ;;\nesac\necho '{\"comments\":[{\"file\":\"a.sh\",\"line\":2,\"endLine\":2,\"column\":6,\"endColumn\":8,\"level\":\"info\",\"code\":2086,\"message\":\"quote it\"}]}'\n";
    let run = |limit| {
        let config = format!("[limits]\ntimeout = {limit}\n\n{LIB_IS_OFF}");
        let project = Project::new(&[
            ("lib/slow.sh", "#!/bin/sh\necho hi\n"),
            ("a.sh", "#!/bin/sh\necho $1\n"),
            ("fake", fake),
            ("rasp.toml", &config),
        ]);
        let program = project.runnable("fake");
        project.lint_with(&[], &[("RASP_SHELLCHECK", &program)])
    };
    let (_, (code, report)) = time_limit::enough(1, run, |(code, _), _| *code != Some(0));
    assert_eq!(code, Some(0), "{report}");
    assert_eq!(found(&report), [("a.sh", "shellcheck/SC2086")], "{report}");
    assert!(report["failed"].as_array().unwrap().is_empty(), "{report}");
    assert_eq!(report["summary"]["complete"], true, "{report}");
}

#[test]
fn a_tool_that_is_off_for_one_folder_keeps_its_levels_for_the_others() {
    let script = "#!/bin/sh\necho $1\n";
    let project = Project::new(&[("a.sh", script), ("lib/x.sh", script)]);
    let (_, report) = project.lint(&[]);
    let level = report["diagnostics"][0]["severity"].clone();
    assert_eq!(level, "warn", "{report}");
    std::fs::write(project.root.join("rasp.toml"), LIB_IS_OFF).unwrap();
    let (code, report) = project.lint(&[]);
    assert_eq!(code, Some(0), "{report}");
    assert_eq!(found(&report), [("a.sh", "shellcheck/SC2086")], "{report}");
    assert_eq!(report["diagnostics"][0]["severity"], level, "{report}");
}

#[test]
fn a_workflow_is_not_clean_when_its_shellcheck_cannot_start() {
    let workflow =
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: a=1\n";
    let project = Project::new(&[(".github/workflows/ci.yml", workflow)]);
    let missing = project.root.join("no such program");
    let broken = project.root.with_file_name("broken.exe");
    std::fs::write(&broken, "not a program").unwrap();
    for program in [&missing, &broken] {
        let env = [("RASP_SHELLCHECK", program.to_str().unwrap())];
        let (code, report) = project.lint_with(&[], &env);
        assert_eq!(code, Some(2), "{report}");
        assert_eq!(report["summary"]["complete"], false, "{report}");
        assert_eq!(report["filesChecked"], 0, "{report}");
        let failed = report["failed"].to_string();
        assert!(failed.contains("cannot run"), "{report}");
    }
}

#[cfg(unix)]
#[test]
fn a_workflow_is_checked_by_the_shellcheck_that_is_named_from_the_root() {
    let workflow =
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: a=1\n";
    let fake = "#!/bin/sh\nfor script; do :; done\necho \"[{\\\"file\\\":\\\"$script\\\",\\\"line\\\":1,\\\"column\\\":1,\\\"level\\\":\\\"warning\\\",\\\"code\\\":2034,\\\"message\\\":\\\"unused\\\"}]\"\n";
    let mut project = Project::new(&[
        (".github/workflows/ci.yml", workflow),
        ("bin/shellcheck", fake),
        ("sub/a.txt", "a\n"),
        (
            "rasp.toml",
            "[rules]\nshellcheck = \"off\"\n\"actionlint/shellcheck\" = \"error\"\n",
        ),
    ]);
    drop(project.runnable("bin/shellcheck"));
    project.from = "sub";
    for (program, wanted) in [("bin/shellcheck", 1), ("../bin/shellcheck", 2)] {
        let env = [("RASP_SHELLCHECK", program)];
        let (code, report) = project.lint_with(&[".."], &env);
        assert_eq!(code, Some(wanted), "{env:?}: {report}");
        assert_eq!(report["summary"]["complete"], wanted == 1, "{report}");
    }
}

#[test]
fn a_file_that_is_no_script_of_the_project_is_not_followed() {
    let project = Project::new(&[
        (".gitignore", "made/\n"),
        (
            "lib/env.sh",
            "#!/bin/sh\n. /dev/stdin\ngreeting=hi\nexport greeting\n",
        ),
        ("bin/tool.sh", "#!/bin/sh\necho hi\n"),
        ("made/tool.sh", "name=me\n"),
        (
            "a.sh",
            "#!/bin/sh\n. ./lib/env.sh\n. ./made/tool.sh\n. /dev/stdin\necho \"$greeting\" \"$name\"\n",
        ),
        ("rasp.toml", LIB_IS_OFF),
    ]);
    let wanted = [
        ("a.sh", "shellcheck/SC1091"),
        ("a.sh", "shellcheck/SC1091"),
        ("a.sh", "shellcheck/SC2154"),
    ];
    for _ in 0..2 {
        let (code, report) = project.lint(&[]);
        assert_eq!(code, Some(1), "{report}");
        assert_eq!(found(&report), wanted, "{report}");
        assert_eq!(report["diagnostics"][0]["line"], 3, "{report}");
        assert_eq!(report["diagnostics"][2]["line"], 5, "{report}");
    }
}
