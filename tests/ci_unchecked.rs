use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;
#[cfg(unix)]
#[path = "support/work.rs"]
mod work;

const DOCKERFILE: &str = "FROM debian:12\nRUN make\n";
const WORKFLOW: &str =
    "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make\n";

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        for (rel, text) in [&[(".git/HEAD", "ref: refs/heads/main\n")], files].concat() {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self { _dir: dir, root }
    }

    fn lint(&self, args: &[&str]) -> Run {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_CACHE_DIR", self.root.join(".git/cache"))
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        Run {
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn assert_fails(&self, message: &str) {
        for attempt in 1..=2 {
            let run = self.lint(&[]);
            let shown = format!("run {attempt}: {}{}", run.stdout, run.stderr);
            assert_eq!(run.code, Some(2), "{shown}");
            assert!(run.stderr.contains(&format!("rasp: {message}")), "{shown}");
            assert!(run.stdout.contains("incomplete"), "{shown}");
        }
        let run = self.lint(&["--output-format", "json"]);
        let report: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
        assert_eq!(report["summary"]["complete"], false, "{report}");
        let failed = report["failed"].as_array().unwrap();
        assert!(
            failed.iter().any(|failure| failure["message"]
                .as_str()
                .is_some_and(|text| text.starts_with(message))),
            "{report}"
        );
        assert_eq!(run.code, Some(2), "{report}");
    }
}

#[test]
fn checked_files_pass() {
    let project = Project::new(&[
        ("Dockerfile", DOCKERFILE),
        (".github/workflows/a.yml", WORKFLOW),
    ]);
    let run = project.lint(&[]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_fails_the_run() {
    for file in [
        "a/Dockerfile",
        "a/Dockerfile.dev",
        ".github/workflows/a.yml",
    ] {
        let project = Project::new(&[(file, DOCKERFILE), ("Dockerfile", DOCKERFILE)]);
        let path = project.root.join(file);
        let nobody = <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o000);
        std::fs::set_permissions(&path, nobody).unwrap();
        if std::fs::read(&path).is_ok() {
            let user = Command::new("id").arg("-u").output().unwrap();
            assert_eq!(user.stdout, b"0\n", "only root reads every file");
            return;
        }
        project.assert_fails(&format!("cannot read {file}: permission denied"));
    }
}

#[test]
fn a_broken_config_fails_the_run() {
    let project = Project::new(&[
        (".github/actionlint.yaml", "paths: [\n"),
        (".github/workflows/a.yml", WORKFLOW),
    ]);
    project.assert_fails("actionlint could not lint .github/workflows/a.yml: ");
    let project = Project::new(&[
        (".hadolint.yaml", "ignored: {\n"),
        ("Dockerfile", DOCKERFILE),
    ]);
    project.assert_fails("hadolint failed: ");
}

#[test]
fn a_file_that_cannot_be_parsed_fails_the_run_even_without_its_rule() {
    let rules = "[rules]\n\"hadolint/DL1000\" = \"off\"\n\"actionlint/syntax-check\" = \"off\"\n";
    for (file, text) in [
        ("Dockerfile", "FROM debian:12\nRUNS make\n"),
        (".github/workflows/a.yml", "on: push\njobs: [\n"),
    ] {
        let project = Project::new(&[
            ("rasp.toml", rules),
            (".hadolint.yaml", "ignored: [DL1000]\n"),
            (
                ".github/actionlint.yaml",
                "paths: {'**': {ignore: ['.*']}}\n",
            ),
            (file, text),
        ]);
        for _ in 1..=2 {
            let run = project.lint(&[]);
            assert_eq!(run.code, Some(1), "{}{}", run.stdout, run.stderr);
            assert!(run.stdout.contains(file), "{}", run.stdout);
        }
        for level in [
            "[rules]\nhadolint = \"off\"\nactionlint = \"off\"\n",
            "[rules]\nhadolint = \"off\"\nactionlint = \"off\"\n\"hadolint/DL3059\" = \"off\"\n\"actionlint/events\" = \"off\"\n",
            "[[overrides]]\nfiles = [\"**/*\"]\n[overrides.rules]\nhadolint = \"off\"\nactionlint = \"off\"\n",
        ] {
            std::fs::write(project.root.join("rasp.toml"), level).unwrap();
            let run = project.lint(&[]);
            assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
        }
        for level in [
            "[rules]\nhadolint = \"off\"\nactionlint = \"off\"\n\"hadolint/DL3007\" = \"error\"\n\"actionlint/events\" = \"error\"\n",
            "[rules]\nhadolint = \"warn\"\nactionlint = \"warn\"\n",
            "[rules]\n\"hadolint/DL1000\" = \"warn\"\n\"actionlint/syntax-check\" = \"warn\"\n",
        ] {
            std::fs::write(project.root.join("rasp.toml"), level).unwrap();
            let run = project.lint(&[]);
            assert_eq!(run.code, Some(1), "{level}{}{}", run.stdout, run.stderr);
        }
    }
}

#[test]
fn text_that_is_nested_too_deeply_fails_the_run_even_without_its_rule() {
    let deep = |count: usize, open: &str, close: &str| {
        format!("{}1{}", open.repeat(count), close.repeat(count))
    };
    let list = format!("env:\n  A: {}\n{WORKFLOW}", deep(250, "[", "]"));
    let step = |value: &str| WORKFLOW.replace("run: make", &format!("run: make {value}"));
    let expression = step(&format!("${{{{ {} }}}}", deep(120, "(", ")")));
    let json = step(&format!(
        "${{{{ fromJSON('{}')[0] }}}}",
        deep(300, "[", "]")
    ));
    for text in [list, expression, json] {
        let project = Project::new(&[
            (
                "rasp.toml",
                "[rules]\n\"actionlint/syntax-check\" = \"off\"\n\"actionlint/expression\" = \"off\"\n",
            ),
            (".github/workflows/a.yml", &text),
        ]);
        project.assert_fails(
            "actionlint could not lint .github/workflows/a.yml: its YAML, an expression or a JSON text is nested too deeply to be checked",
        );
    }
}

#[test]
fn a_python_step_over_the_length_limit_fails_the_run() {
    let mut workflow = WORKFLOW.replace("- run: make", "- shell: python\n        run: |");
    for line in 0..9_000 {
        writeln!(workflow, "          a{line} = 1").unwrap();
    }
    let project = Project::new(&[(".github/workflows/a.yml", &workflow)]);
    project.assert_fails(
        "actionlint could not lint .github/workflows/a.yml: the Python script at line 7 was not checked: ",
    );
}

#[test]
fn a_dockerfile_with_too_many_scripts_fails_the_run_even_without_its_rule() {
    let mut source = String::from("FROM debian:12\n");
    let long = "x".repeat(60_000);
    for index in 0..150 {
        writeln!(source, "RUN echo {index} {long}").unwrap();
    }
    let project = Project::new(&[
        (".hadolint.yaml", "ignored: [DL1000]\n"),
        ("rasp.toml", "[rules]\n\"hadolint/DL1000\" = \"off\"\n"),
        ("Dockerfile", &source),
    ]);
    project.assert_fails(
        "hadolint could not lint Dockerfile: its RUN instructions and variables are too many, so the scripts of ",
    );
}

#[test]
fn commands_that_take_too_much_work_fail_the_run_even_without_the_rule() {
    let deep = format!("{}a{}", "$(".repeat(70), ")".repeat(70));
    let source =
        format!("FROM debian:12\n# hadolint ignore=DL1000\nRUN [ a ] > {deep} && sudo ls\n");
    let project = Project::new(&[
        (".hadolint.yaml", "ignored: [DL1000]\n"),
        ("Dockerfile", &source),
    ]);
    project.assert_fails(
        "hadolint could not lint Dockerfile: the commands of 1 RUN take too much work to read, the first at line 3",
    );
}

#[test]
fn a_workflow_that_expands_without_end_fails_the_run_even_without_its_rule() {
    let mut bomb = String::from("a0: &a0 [x, x]\n");
    for level in 1..60 {
        writeln!(bomb, "a{level}: &a{level} [*a{0}, *a{0}]", level - 1).unwrap();
    }
    bomb.push_str(&WORKFLOW.replace(
        "    runs-on",
        "    strategy: {matrix: {v: [*a59]}}\n    runs-on",
    ));
    let project = Project::new(&[
        (
            "rasp.toml",
            "[rules]\n\"actionlint/syntax-check\" = \"off\"\n",
        ),
        (
            ".github/actionlint.yaml",
            "paths: {'**': {ignore: ['.*']}}\n",
        ),
        (".github/workflows/a.yml", &bomb),
    ]);
    project.assert_fails(
        "actionlint could not lint .github/workflows/a.yml: it is too large to check completely",
    );
}

#[cfg(unix)]
#[test]
fn a_pipe_that_is_named_like_a_dockerfile_is_not_read() {
    let project = Project::new(&[("Dockerfile", "FROM debian:12\n")]);
    let pipe = project.root.join("Dockerfile.pipe");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    let output = work::output(20, command.arg("lint").current_dir(&project.root));
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

#[cfg(unix)]
#[test]
fn a_named_workflow_in_a_linked_folder_is_checked() {
    let project = Project::new(&[("ci/b.yml", "on: push\njobs: [\n"), (".github/keep", "")]);
    std::os::unix::fs::symlink("../ci", project.root.join(".github/workflows")).unwrap();
    let run = project.lint(&[".github/workflows/b.yml"]);
    assert_eq!(run.code, Some(1), "{}{}", run.stdout, run.stderr);
    assert!(run.stdout.contains(".github/workflows/b.yml"));
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_with_another_name_is_checked() {
    for (link, target, text) in [
        ("Dockerfile", "docker/image", "FROM debian:12\nRUNS make\n"),
        (".github/workflows/b.yml", "ci/b.yml", "on: push\njobs: [\n"),
    ] {
        let project = Project::new(&[(target, text), (".github/workflows/.keep", "")]);
        std::os::unix::fs::symlink(project.root.join(target), project.root.join(link)).unwrap();
        for args in [&[][..], &[link]] {
            let run = project.lint(args);
            assert_eq!(run.code, Some(1), "{}{}", run.stdout, run.stderr);
            assert!(run.stdout.contains(link), "{}", run.stdout);
        }
        for args in [&["init", "-q"][..], &["add", target, link]] {
            let git = Command::new("git")
                .args(args)
                .current_dir(&project.root)
                .status();
            assert!(git.unwrap().success());
        }
        let run = project.lint(&["--staged"]);
        assert_eq!(run.code, Some(1), "{}{}", run.stdout, run.stderr);
        assert!(run.stdout.contains(link), "{}", run.stdout);
    }
}
