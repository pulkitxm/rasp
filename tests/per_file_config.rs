use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

const TODO: &str = "// TODO: drop the v1 cart once checkout moves\nexport const cart = \"v1\";\n";

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Run {
    fn both(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

struct Repo {
    _temp: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new(files: &[(&str, &str)]) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("shop");
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let out = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let root = dunce::canonicalize(root).unwrap();
        Self { _temp: temp, root }
    }

    fn rasp(&self, dir: &str, args: &[&str]) -> Run {
        self.rasp_with(dir, args, "", |command| {
            _ = command.env("RASP_NO_CACHE", "1");
        })
    }

    fn rasp_with(
        &self,
        dir: &str,
        args: &[&str],
        stdin: &str,
        adjust: impl FnOnce(&mut Command),
    ) -> Run {
        let input = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(input.path(), stdin).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        adjust(&mut command);
        let out = command
            .args(args)
            .stdin(input.reopen().unwrap())
            .current_dir(self.root.join(dir))
            .env("NO_COLOR", "1")
            .env("GIT_CEILING_DIRECTORIES", self.root.parent().unwrap())
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("RASP_CACHE_DIR")
            .env_remove("CI")
            .output()
            .unwrap();
        Run {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn findings(&self, dir: &str, args: &[&str]) -> BTreeSet<(String, String, String)> {
        let mut all = vec!["check", "--format", "json"];
        all.extend_from_slice(args);
        let run = self.rasp(dir, &all);
        assert!(matches!(run.code, Some(0 | 1)), "{}", run.both());
        let report: serde_json::Value = serde_json::from_str(&run.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", run.both()));
        let root = PathBuf::from(report["root"].as_str().unwrap());
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|found| {
                let path = root.join(found["path"].as_str().unwrap());
                let path = path
                    .strip_prefix(&self.root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                (
                    path,
                    found["rule"].as_str().unwrap().to_owned(),
                    found["severity"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }
}

fn under(
    found: &BTreeSet<(String, String, String)>,
    prefix: &str,
) -> BTreeSet<(String, String, String)> {
    found
        .iter()
        .filter(|(path, _, _)| path.starts_with(prefix))
        .cloned()
        .collect()
}

fn todo(path: &str, severity: &str) -> (String, String, String) {
    (
        path.to_owned(),
        "todo-comments".to_owned(),
        severity.to_owned(),
    )
}

fn monorepo(extra: &[(&str, &str)]) -> Repo {
    let mut files = vec![
        (
            "package.json",
            "{\"name\":\"shop\",\"private\":true,\"workspaces\":[\"packages/*\"]}\n",
        ),
        ("packages/web/package.json", "{\"name\":\"web\"}\n"),
        ("packages/api/package.json", "{\"name\":\"api\"}\n"),
        ("packages/web/src/cart.ts", TODO),
        ("packages/api/src/cart.ts", TODO),
    ];
    files.extend_from_slice(extra);
    Repo::new(&files)
}

#[test]
fn a_package_config_applies_to_its_files_from_any_directory() {
    let repo = monorepo(&[
        ("rasp.toml", "[rules]\ntodo-comments = \"error\"\n"),
        (
            "packages/web/rasp.toml",
            "[rules]\ntodo-comments = \"warn\"\n",
        ),
    ]);
    let expected: BTreeSet<_> = [
        todo("packages/api/src/cart.ts", "error"),
        todo("packages/web/src/cart.ts", "warn"),
    ]
    .into();
    assert_eq!(repo.findings("", &[]), expected);
    assert_eq!(
        repo.findings("packages/web", &[]),
        under(&expected, "packages/web/")
    );
    assert_eq!(
        repo.findings("packages/api", &[]),
        expected,
        "a package without a config runs from the root config"
    );
    assert_eq!(
        repo.findings("", &["packages/web/src/cart.ts"]),
        under(&expected, "packages/web/")
    );
}

#[test]
fn a_root_override_keeps_matching_inside_a_package_with_its_own_config() {
    let repo = monorepo(&[
        (
            "rasp.toml",
            "[rules]\ntodo-comments = \"error\"\n\n[[overrides]]\nfiles = [\"packages/web/**\"]\nrules = { todo-comments = \"warn\" }\n",
        ),
        ("packages/web/rasp.toml", "[rules]\nno-crlf = \"error\"\n"),
    ]);
    let expected: BTreeSet<_> = [
        todo("packages/api/src/cart.ts", "error"),
        todo("packages/web/src/cart.ts", "warn"),
    ]
    .into();
    assert_eq!(repo.findings("", &[]), expected);
    assert_eq!(
        repo.findings("packages/web", &[]),
        under(&expected, "packages/web/")
    );
    assert_eq!(
        repo.findings("packages/web/src", &[]),
        under(&expected, "packages/web/")
    );
}

#[test]
fn a_package_with_root_true_inherits_nothing_from_any_directory() {
    let repo = monorepo(&[
        ("rasp.toml", "[rules]\ntodo-comments = \"error\"\n"),
        ("packages/web/rasp.toml", "root = true\n"),
    ]);
    let expected: BTreeSet<_> = [todo("packages/api/src/cart.ts", "error")].into();
    assert_eq!(repo.findings("", &[]), expected);
    assert_eq!(repo.findings("packages/web", &[]), BTreeSet::new());
}

#[test]
fn excludes_match_from_the_config_that_declares_them() {
    let repo = monorepo(&[
        (
            "rasp.toml",
            "[rules]\ntodo-comments = \"error\"\n\n[files]\nexclude = [\"packages/web/legacy/**\"]\n",
        ),
        (
            "packages/web/rasp.toml",
            "[files]\nexclude = [\"generated/**\"]\n",
        ),
        ("packages/web/legacy/old.ts", TODO),
        ("packages/web/generated/api.ts", TODO),
        ("packages/api/generated/api.ts", TODO),
    ]);
    let expected: BTreeSet<_> = [
        todo("packages/api/generated/api.ts", "error"),
        todo("packages/api/src/cart.ts", "error"),
        todo("packages/web/src/cart.ts", "error"),
    ]
    .into();
    assert_eq!(repo.findings("", &[]), expected);
    assert_eq!(
        repo.findings("packages/web", &[]),
        under(&expected, "packages/web/")
    );
}

#[test]
fn a_config_inside_an_excluded_directory_is_never_read() {
    let repo = monorepo(&[
        (
            "rasp.toml",
            "[rules]\ntodo-comments = \"error\"\n\n[files]\nexclude = [\"fixtures/**\"]\n",
        ),
        ("fixtures/broken/rasp.toml", "autofx = true\n"),
        ("fixtures/broken/cart.ts", TODO),
    ]);
    let run = repo.rasp("", &["check"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(!run.both().contains("fixtures"), "{}", run.both());
    assert!(!run.both().contains("invalid config"), "{}", run.both());
}

#[test]
fn an_invalid_package_config_fails_a_root_run() {
    let repo = monorepo(&[("packages/web/rasp.toml", "[agents]\nautofx = true\n")]);
    let run = repo.rasp("", &["check"]);
    assert_eq!(run.code, Some(2), "{}", run.both());
    assert!(
        run.stderr.contains("unknown field `autofx`"),
        "{}",
        run.both()
    );
    let stderr = run.stderr.replace('\\', "/");
    assert!(stderr.contains("packages/web/rasp.toml"), "{}", run.both());
    assert!(!stderr.contains("//?/"), "{}", run.both());
}

#[test]
fn custom_rule_globs_match_from_the_config_that_declares_them() {
    let repo = monorepo(&[(
        "packages/web/rasp.toml",
        "[[custom]]\nid = \"no-v1\"\npattern = \"\\\"v1\\\"\"\nmessage = \"v1 is gone\"\nfiles = [\"src/**\"]\n",
    )]);
    let custom = |path: &str| {
        (
            path.to_owned(),
            "custom/no-v1".to_owned(),
            "error".to_owned(),
        )
    };
    let expected: BTreeSet<_> = [custom("packages/web/src/cart.ts")].into();
    assert_eq!(repo.findings("", &[]), expected);
    assert_eq!(repo.findings("packages/web", &[]), expected);
}

#[test]
fn a_package_fmt_setting_applies_to_its_files_from_any_directory() {
    let repo = monorepo(&[
        ("packages/web/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        (
            "packages/web/src/label.js",
            "export const label = \"cart\";\n",
        ),
        (
            "packages/api/src/label.js",
            "export const label = \"cart\";\n",
        ),
    ]);
    for (dir, file) in [
        ("", "packages/web/src/label.js"),
        ("packages/web", "src/label.js"),
    ] {
        let run = repo.rasp(dir, &["fmt", "--list-different"]);
        assert_eq!(run.code, Some(1), "{dir}: {}", run.both());
        assert!(
            run.stdout.lines().any(|line| line == file),
            "{dir}: {}",
            run.both()
        );
        assert!(
            !run.stdout.contains("api/src/label.js"),
            "{dir}: {}",
            run.both()
        );
    }
    let run = repo.rasp("", &["fmt", "packages/web/src/label.js"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let text = std::fs::read_to_string(repo.root.join("packages/web/src/label.js")).unwrap();
    assert_eq!(text, "export const label = 'cart';\n");
    let text = std::fs::read_to_string(repo.root.join("packages/api/src/label.js")).unwrap();
    assert_eq!(text, "export const label = \"cart\";\n");
}

#[test]
fn a_root_fmt_override_keeps_matching_inside_a_package() {
    let repo = monorepo(&[
        (
            "rasp.toml",
            "[[fmt.overrides]]\nfiles = [\"packages/web/**\"]\noptions = { single_quote = true }\n",
        ),
        ("packages/web/rasp.toml", "[rules]\nno-crlf = \"error\"\n"),
        (
            "packages/web/src/label.js",
            "export const label = \"cart\";\n",
        ),
    ]);
    let run = repo.rasp("packages/web", &["fmt", "--list-different"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(run.stdout.contains("src/label.js"), "{}", run.both());
}

#[test]
fn a_package_python_fmt_setting_reaches_ruff_from_any_directory() {
    let repo = monorepo(&[
        ("packages/web/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("packages/web/src/label.py", "label = \"cart\"\n"),
        ("packages/api/src/label.py", "label = \"cart\"\n"),
    ]);
    for (dir, file) in [
        ("", "packages/web/src/label.py"),
        ("packages/web", "src/label.py"),
    ] {
        let run = repo.rasp(dir, &["fmt", "--list-different"]);
        let listed = run.stdout.replace('\\', "/");
        assert_eq!(run.code, Some(1), "{dir}: {}", run.both());
        assert!(
            listed.lines().any(|line| line == file),
            "{dir}: {}",
            run.both()
        );
        assert!(
            !listed.contains("api/src/label.py"),
            "{dir}: {}",
            run.both()
        );
    }
    let run = repo.rasp("", &["fmt"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let text = std::fs::read_to_string(repo.root.join("packages/web/src/label.py")).unwrap();
    assert_eq!(text, "label = 'cart'\n");
    let text = std::fs::read_to_string(repo.root.join("packages/api/src/label.py")).unwrap();
    assert_eq!(text, "label = \"cart\"\n");
}

#[test]
fn a_package_python_lint_setting_reaches_ruff_from_any_directory() {
    let repo = monorepo(&[
        (
            "packages/web/rasp.toml",
            "[lint.python]\nextend-select = [\"T20\"]\n",
        ),
        ("packages/web/src/app.py", "print(\"cart\")\n"),
        ("packages/api/src/app.py", "print(\"cart\")\n"),
    ]);
    for (dir, file) in [
        ("", "packages/web/src/app.py"),
        ("packages/web", "src/app.py"),
    ] {
        for format in [None, Some("concise")] {
            let mut args = vec!["lint"];
            args.extend(format.iter().flat_map(|format| ["--output-format", format]));
            let run = repo.rasp(dir, &args);
            let shown = run.stdout.replace('\\', "/");
            assert_eq!(run.code, Some(1), "{dir} {format:?}: {}", run.both());
            assert!(shown.contains(file), "{dir} {format:?}: {}", run.both());
            assert!(shown.contains("T201"), "{dir} {format:?}: {}", run.both());
            assert!(
                !shown.contains("packages/api"),
                "{dir} {format:?}: {}",
                run.both()
            );
        }
    }
}

fn doctor(repo: &Repo, dir: &str, args: &[&str]) -> BTreeSet<String> {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("doctor")
        .args(["--format", "json"])
        .args(args)
        .current_dir(repo.root.join(dir))
        .env("NO_COLOR", "1")
        .env("RASP_HOME", repo.root.join("no-such-home"))
        .env("GIT_CEILING_DIRECTORIES", repo.root.parent().unwrap())
        .env_remove("RASP_OFFLINE")
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|error| {
        panic!(
            "{error}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|found| found["rule"] == "eslint/no-debugger")
        .map(|found| {
            format!(
                "{}:{}",
                found["path"].as_str().unwrap().replace('\\', "/"),
                found["rule"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn doctor_applies_a_package_exclude_from_any_directory() {
    let debugger = "export function total(prices) {\n  debugger;\n  return prices.length;\n}\n";
    let repo = monorepo(&[
        (
            "packages/web/rasp.toml",
            "[files]\nexclude = [\"legacy/**\"]\n",
        ),
        ("packages/web/src/total.js", debugger),
        ("packages/web/legacy/total.js", debugger),
        ("packages/api/src/total.js", debugger),
    ]);
    let found = |paths: &[&str]| -> BTreeSet<String> {
        paths
            .iter()
            .map(|path| format!("{path}:eslint/no-debugger"))
            .collect()
    };
    assert_eq!(
        doctor(&repo, "", &[]),
        found(&["packages/api/src/total.js", "packages/web/src/total.js"])
    );
    assert_eq!(doctor(&repo, "packages/web", &[]), found(&["src/total.js"]));
    assert_eq!(
        doctor(&repo, "", &["packages/web"]),
        found(&["packages/web/src/total.js"])
    );
}

fn read(repo: &Repo, path: &str) -> String {
    std::fs::read_to_string(repo.root.join(path)).unwrap()
}

const MESSY: &str = "export const a = \"x\"  ;\n";

#[test]
fn a_nested_repository_keeps_the_excludes_and_options_of_the_root() {
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "[files]\nexclude = [\"deps/a/**\"]\n[fmt]\nsingle_quote = true\n",
        ),
        ("deps/a/.git", "gitdir: ../../.git/modules/a\n"),
        ("deps/a/x.ts", MESSY),
        ("deps/b/.git", "gitdir: ../../.git/modules/b\n"),
        ("deps/b/x.ts", MESSY),
        ("src/x.ts", MESSY),
    ]);
    let run = repo.rasp("", &["fmt"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert_eq!(read(&repo, "deps/a/x.ts"), MESSY);
    assert_eq!(read(&repo, "deps/b/x.ts"), "export const a = 'x';\n");
    assert_eq!(read(&repo, "src/x.ts"), "export const a = 'x';\n");
}

#[test]
fn a_config_whose_own_path_is_excluded_is_never_read() {
    let repo = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"fixtures/**\"]\n"),
        ("fixtures/rasp.toml", "root = true\nnot toml"),
        ("fixtures/x.ts", MESSY),
        ("src/x.ts", TODO),
    ]);
    let run = repo.rasp("", &["check"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let run = repo.rasp("", &["fmt"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert_eq!(read(&repo, "fixtures/x.ts"), MESSY);
}

#[test]
fn python_on_stdin_follows_the_config_of_its_path() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("web/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("web/a.py", "a = \"x\"\n"),
    ]);
    for args in [
        ["fmt", "--stdin-filepath", "web/a.py"],
        ["fmt", "--stdin-filename", "web/a.py"],
    ] {
        let run = repo.rasp_with("", &args, "a = \"x\"\n", |_| {});
        assert_eq!(run.stdout, "a = 'x'\n", "{}", run.stderr);
    }
    let run = repo.rasp("", &["fmt"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert_eq!(read(&repo, "web/a.py"), "a = 'x'\n");
}

#[test]
fn an_agent_hook_follows_the_config_of_each_file() {
    let repo = monorepo(&[
        ("web/rasp.toml", "[rules]\ntodo-comments = \"off\"\n"),
        ("web/a.ts", TODO),
    ]);
    let payload = serde_json::json!({
        "hook_event_name": "PostToolUse",
        "tool_name": "Write",
        "cwd": repo.root,
        "tool_input": { "file_path": repo.root.join("web/a.ts") }
    });
    let run = repo.rasp_with(
        "",
        &["hook", "claude", "post-tool"],
        &payload.to_string(),
        |_| {},
    );
    assert!(!run.both().contains("todo-comments"), "{}", run.both());
    let payload = serde_json::json!({
        "hook_event_name": "Stop", "cwd": repo.root, "stop_hook_active": false
    });
    for args in [
        &["config", "user.name", "a"][..],
        &["config", "user.email", "a@example.com"],
        &["commit", "-q", "--allow-empty", "-m", "a"],
    ] {
        let git = Command::new("git")
            .args(args)
            .current_dir(&repo.root)
            .output()
            .unwrap();
        assert!(git.status.success(), "{git:?}");
    }
    let run = repo.rasp_with(
        "",
        &["hook", "claude", "stop"],
        &payload.to_string(),
        |_| {},
    );
    assert!(!run.both().contains("web/a.ts"), "{}", run.both());
}

#[test]
fn a_rule_of_one_config_can_be_picked_in_a_run_over_several() {
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "[[custom]]\nid = \"no-cart\"\npattern = \"cart\"\nmessage = \"no\"\nlevel = \"error\"\n",
        ),
        ("a.ts", TODO),
        ("web/rasp.toml", "root = true\n"),
        ("web/a.ts", TODO),
    ]);
    let found = repo.findings("", &["--rule", "no-cart"]);
    assert!(!found.is_empty() && found.iter().all(|(path, _, _)| path == "a.ts"));
    let run = repo.rasp("", &["check", "--rule", "no-such"]);
    assert_eq!(run.code, Some(2), "{}", run.both());
}

#[test]
fn an_invalid_config_is_reported_when_nothing_is_selected() {
    let repo = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"a[\"]\n"),
        ("a.ts", TODO),
    ]);
    let run = repo.rasp("", &["check", "--staged"]);
    assert_eq!(run.code, Some(2), "{}", run.both());
}

#[test]
fn a_cached_answer_belongs_to_one_config() {
    let repo = Repo::new(&[
        (
            "a/rasp.toml",
            "root = true\n[rules]\ntodo-comments = \"warn\"\n",
        ),
        ("a/x.ts", TODO),
        (
            "b/rasp.toml",
            "root = true\n[rules]\ntodo-comments = \"off\"\n",
        ),
        ("b/x.ts", TODO),
    ]);
    let cache = tempfile::tempdir().unwrap();
    for _ in 0..3 {
        let run = repo.rasp_with("", &["check"], "", |command| {
            _ = command.env("XDG_CACHE_HOME", cache.path());
        });
        assert!(
            run.stdout.contains("a/x.ts") && !run.stdout.contains("b/x.ts"),
            "{}",
            run.both()
        );
    }
}

#[test]
fn doctor_reads_the_excludes_of_every_config_and_still_finds_hidden_files() {
    let repo = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"gen\"]\n"),
        ("gen/g.ts", "debugger;\n"),
        ("src/a.ts", "debugger;\n"),
        (".storybook/m.js", "debugger;\n"),
        (
            ".github/workflows/c.yml",
            "<<<<<<< HEAD\na: 1\n=======\na: 2\n>>>>>>> b\n",
        ),
        (".eslintignore", "old/\n"),
        ("old/o.js", "debugger;\n"),
        ("web/rasp.toml", "[files]\nexclude = [\"made/**\"]\n"),
        ("web/made/m.ts", "debugger;\n"),
        ("web/w.ts", "debugger;\n"),
    ]);
    let run = repo.rasp("", &["doctor", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    let text = report.to_string();
    for shown in [
        "src/a.ts",
        ".storybook/m.js",
        "web/w.ts",
        "conflict-markers",
    ] {
        assert!(text.contains(shown), "{shown}: {text}");
    }
    for hidden in ["gen/g.ts", "old/o.js", "web/made/m.ts"] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
}

#[test]
fn standard_input_with_a_parent_folder_in_its_path_uses_the_config_of_that_file() {
    let repo = Repo::new(&[
        ("app/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("app/a.ts", "let a = 1;\n"),
        ("lib/a.ts", "let a  = \"1\"\n"),
    ]);
    for (dir, path) in [("app", "../lib/a.ts"), ("", "app/../lib/a.ts")] {
        for flag in ["--stdin-filepath", "--stdin-filename"] {
            let run = repo.rasp_with(dir, &["fmt", flag, path], "let a  = \"1\"\n", |_| {});
            assert_eq!(run.stdout, "let a = \"1\";\n", "{dir} {path} {flag}");
        }
    }
}

#[test]
fn noqa_comments_stay_out_of_the_files_a_package_excludes() {
    let source = "import os\n";
    let repo = Repo::new(&[
        ("rasp.toml", "[lint.python]\nselect = [\"F\"]\n"),
        ("a.py", source),
        ("py/rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        ("py/b.py", source),
        ("py/gen/m.py", source),
    ]);
    let run = repo.rasp("", &["lint", "--add-noqa"]);
    let read = |path: &str| std::fs::read_to_string(repo.root.join(path)).unwrap();
    assert_eq!(read("py/gen/m.py"), source, "{}", run.both());
    for path in ["a.py", "py/b.py"] {
        assert!(read(path).contains("noqa: F401"), "{path}: {}", run.both());
    }
}

#[test]
fn an_option_value_that_is_also_a_folder_stays_an_option_value() {
    let repo = Repo::new(&[
        ("F/rasp.toml", "[lint.python]\nselect = [\"E\"]\n"),
        ("F/m.py", "import os\n"),
        ("a.py", "x = 1\n"),
    ]);
    for args in [["--select", "F", "F"], ["F", "--select", "F"]] {
        let run = repo.rasp("", &["lint", args[0], args[1], args[2]]);
        assert_eq!(run.code, Some(1), "{}", run.both());
        assert!(run.both().contains("F401"), "{}", run.both());
    }
}

#[test]
fn a_broken_config_below_an_excluded_folder_name_is_never_read() {
    let repo = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"fixtures\"]\n"),
        ("fixtures/bad/rasp.toml", "bogus = 1\n"),
        ("fixtures/bad/a.ts", "export const a = 1;\n"),
    ]);
    let run = repo.rasp("", &["check"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

const UNUSED: &str = "import os\n";

#[test]
fn a_named_folder_outside_the_project_is_linted_with_its_own_config() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("packages/web/rasp.toml", "root = true\n"),
        ("packages/web/a.py", UNUSED),
        ("packages/api/b.py", UNUSED),
        (
            "packages/api/deep/rasp.toml",
            "[lint.python]\nselect = [\"E\"]\n",
        ),
        ("packages/api/deep/c.py", UNUSED),
    ]);
    for target in ["../api", "../../packages/api/"] {
        let run = repo.rasp(
            "packages/web",
            &["lint", target, "--output-format", "concise"],
        );
        assert_eq!(run.code, Some(1), "{}", run.both());
        assert!(run.stdout.contains("b.py"), "{}", run.both());
        assert!(!run.stdout.contains("c.py"), "{}", run.both());
        assert!(!run.stdout.contains("a.py"), "{}", run.both());
    }
}

#[test]
fn a_named_folder_that_git_ignores_keeps_its_config() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        (".gitignore", "/scratch/\n"),
        ("scratch/rasp.toml", "[lint.python]\nselect = [\"E\"]\n"),
        ("scratch/c.py", UNUSED),
        ("a.py", "x = 1\n"),
    ]);
    let run = repo.rasp("", &["lint", "scratch"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[test]
fn the_excludes_of_the_root_do_not_hide_the_python_files_of_a_root_true_package() {
    let repo = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"**/generated/**\"]\n"),
        ("packages/web/rasp.toml", "root = true\n"),
        ("packages/web/generated/a.py", "import os\nx  = 'b'\n"),
        ("packages/api/generated/b.py", "import os\nx  = 'b'\n"),
    ]);
    for (dir, target) in [("", "."), ("", "packages"), ("packages/web", ".")] {
        let run = repo.rasp(dir, &["lint", target, "--output-format", "concise"]);
        assert_eq!(run.code, Some(1), "{dir} {target}: {}", run.both());
        assert!(run.stdout.contains("a.py"), "{}", run.both());
        assert!(!run.stdout.contains("b.py"), "{}", run.both());
        let run = repo.rasp(dir, &["fmt", "--list-different", target]);
        assert_eq!(run.code, Some(1), "{dir} {target}: {}", run.both());
        assert!(run.stdout.contains("a.py"), "{}", run.both());
        assert!(!run.stdout.contains("b.py"), "{}", run.both());
    }
}

#[test]
fn python_blocks_in_markdown_follow_the_config_of_their_file() {
    let double = "```python\nx = \"b\"\n```\n";
    let single = "```python\nx = 'b'\n```\n";
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("README.md", single),
        ("a.py", "x = 1\n"),
        ("web/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("web/README.md", double),
        ("web/b.py", "x = 1\n"),
        ("docs/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("docs/only.md", double),
    ]);
    for dir in ["", "web", "docs", ""] {
        let run = repo.rasp(dir, &["fmt"]);
        assert_eq!(run.code, Some(0), "{dir}: {}", run.both());
        assert_eq!(read(&repo, "web/README.md"), single, "{dir}");
    }
    assert_eq!(read(&repo, "README.md"), double);
    assert_eq!(read(&repo, "docs/only.md"), single);
    for dir in ["", "web", "docs"] {
        let run = repo.rasp(dir, &["fmt", "--check"]);
        assert_eq!(run.code, Some(0), "{dir}: {}", run.both());
    }
}

#[test]
fn a_broken_config_that_the_root_excludes_is_not_read_from_a_folder_beside_it() {
    let repo = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"fixtures/**\"]\n"),
        ("fixtures/bad/rasp.toml", "bogus = 1\n"),
        ("fixtures/bad/a.ts", "export const a = 1;\n"),
        ("fixtures/bad/a.py", "x = 1\n"),
        ("web/b.ts", "export const b = 1;\n"),
        ("web/rasp.toml", ""),
    ]);
    for args in [
        &["check", "../fixtures/bad"][..],
        &["check", "../fixtures"],
        &["lint", "../fixtures/bad"],
        &["fmt", "--check", "../fixtures/bad"],
        &["check"],
    ] {
        let run = repo.rasp("web", args);
        assert!(!run.both().contains("bogus"), "{args:?}: {}", run.both());
        assert_ne!(run.code, Some(2), "{args:?}: {}", run.both());
    }
}

fn codes(repo: &Repo, runs: &[(&str, &[&str])]) -> Vec<(Option<i32>, String)> {
    runs.iter()
        .map(|(dir, args)| {
            let run = repo.rasp(dir, args);
            (run.code, run.both())
        })
        .collect()
}

#[test]
fn a_pattern_that_starts_with_a_dot_stays_in_the_folder_of_its_config() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        (
            "p/rasp.toml",
            "[files]\nexclude = [\"./setup.ts\", \"./setup.py\"]\n[rules]\ntodo-comments = \"error\"\n[[custom]]\nid = \"only-top\"\nmessage = \"m\"\npattern = \"cart\"\nfiles = [\"./top.ts\"]\n",
        ),
        ("p/setup.ts", TODO),
        ("p/src/setup.ts", TODO),
        ("p/src/setup.py", "import os\nx  = 1\n"),
        ("p/top.ts", "export const cart = 1;\n"),
        ("p/src/top.ts", "export const cart = 1;\n"),
    ]);
    let root = repo.findings("", &[]);
    assert_eq!(root, repo.findings("p", &[]));
    assert!(root.contains(&todo("p/src/setup.ts", "error")), "{root:?}");
    assert!(!root.contains(&todo("p/setup.ts", "error")), "{root:?}");
    let custom: Vec<&str> = root
        .iter()
        .filter(|(_, rule, _)| rule.ends_with("only-top"))
        .map(|(path, ..)| path.as_str())
        .collect();
    assert_eq!(custom, ["p/top.ts"]);
    for (code, shown) in codes(
        &repo,
        &[
            ("", &["lint"]),
            ("p", &["lint"]),
            ("", &["fmt", "--check"]),
            ("p", &["fmt", "--check"]),
        ],
    ) {
        assert_eq!(code, Some(1), "{shown}");
    }
}

#[test]
fn a_config_in_an_excluded_folder_is_not_read_and_its_files_stay_checked() {
    for (pattern, severity) in [("legacy", Some("error")), ("old/legacy", None)] {
        let repo = Repo::new(&[
            (
                "rasp.toml",
                &format!(
                    "[files]\nexclude = [\"{pattern}\"]\n[rules]\ntodo-comments = \"error\"\n"
                ),
            ),
            (
                "old/legacy/rasp.toml",
                "[rules]\ntodo-comments = \"warn\"\n",
            ),
            ("old/legacy/a.ts", TODO),
            ("web/b.ts", TODO),
        ]);
        let mut want = BTreeSet::from([todo("web/b.ts", "error")]);
        want.extend(severity.map(|severity| todo("old/legacy/a.ts", severity)));
        let found = repo.findings("", &["--rule", "todo-comments"]);
        assert_eq!(found, want, "{pattern}");
    }
}

#[test]
fn paths_in_the_python_lint_settings_match_from_the_folder_of_their_config() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        (
            "p [1]/rasp.toml",
            "[lint.python]\nselect = [\"F\", \"I\"]\nsrc = [\"lib\"]\nextend-exclude = [\"old/x.py\", \"gone.py\"]\nper-file-ignores = { \"tests/*.py\" = [\"F401\"], \"bare.py\" = [\"F401\"], \"!tests/**\" = [\"F811\"] }\n",
        ),
        ("p [1]/tests/a.py", UNUSED),
        ("p [1]/deep/bare.py", UNUSED),
        ("p [1]/old/x.py", UNUSED),
        ("p [1]/deep/gone.py", UNUSED),
        ("p [1]/lib/mine/__init__.py", ""),
        (
            "p [1]/app.py",
            "import requests\n\nimport mine\n\nprint(mine, requests)\n",
        ),
    ]);
    for (code, shown) in codes(
        &repo,
        &[
            ("", &["lint"]),
            ("p [1]", &["lint"]),
            ("p [1]/tests", &["lint", ".."]),
        ],
    ) {
        assert_eq!(code, Some(0), "{shown}");
    }
    std::fs::write(
        repo.root.join("p [1]/rasp.toml"),
        "[lint.python.lint]\nselect = [\"F\"]\nper-file-ignores = { \"tests/*.py\" = [\"F401\"] }\n",
    )
    .unwrap();
    std::fs::write(repo.root.join("p [1]/other.py"), UNUSED).unwrap();
    for (code, shown) in codes(&repo, &[("", &["lint"]), ("p [1]", &["lint"])]) {
        assert_eq!(code, Some(1), "{shown}");
        assert!(shown.contains("other.py"), "{shown}");
        assert!(!shown.contains("tests/a.py"), "{shown}");
    }
}

#[test]
fn a_named_python_file_is_checked_whatever_ruff_excludes() {
    let repo = Repo::new(&[
        ("a/rasp.toml", "[fmt.python]\nprint_width = 40\n"),
        ("a/a.py", "a = 1\n"),
        ("gen/ruff.toml", "exclude = [\"x.py\"]\n"),
        ("gen/x.py", "import os\nx = 'a'\n"),
    ]);
    for (code, shown) in codes(
        &repo,
        &[
            ("", &["fmt", "--check", "gen/x.py", "a/a.py"]),
            ("", &["lint", "gen/x.py", "a/a.py"]),
        ],
    ) {
        assert_eq!(code, Some(1), "{shown}");
        assert!(shown.contains("x.py"), "{shown}");
    }
}

#[test]
fn a_report_over_several_configs_is_one_document() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("a/a.py", "import os\nx = \"a\"\n"),
        ("b.py", "import os\nx = 'a'\n"),
    ]);
    let named = |text: &str| text.contains("a.py") && text.contains("b.py");
    for args in [
        &["lint", "--output-format", "rdjson"][..],
        &["lint", "--output-format", "sarif"],
        &[
            "fmt",
            "--check",
            "--output-format",
            "json",
            "a/a.py",
            "b.py",
        ],
        &[
            "fmt",
            "--check",
            "--output-format",
            "sarif",
            "a/a.py",
            "b.py",
        ],
        &[
            "fmt",
            "--check",
            "--output-format",
            "gitlab",
            "a/a.py",
            "b.py",
        ],
        &[
            "fmt",
            "--check",
            "--output-format",
            "rdjson",
            "a/a.py",
            "b.py",
        ],
    ] {
        let run = repo.rasp("", args);
        let read: Result<serde_json::Value, _> = serde_json::from_str(&run.stdout);
        assert!(read.is_ok(), "{args:?}: {}", run.both());
        assert!(named(&run.stdout), "{args:?}: {}", run.both());
    }
    let run = repo.rasp(
        "",
        &[
            "fmt",
            "--check",
            "--output-format",
            "junit",
            "a/a.py",
            "b.py",
        ],
    );
    assert_eq!(run.stdout.matches("<?xml").count(), 1, "{}", run.both());
    assert_eq!(run.stdout.matches("</testsuites>").count(), 1);
    assert!(named(&run.stdout), "{}", run.both());
}

#[test]
fn a_linter_takes_its_config_from_the_nearest_folder_from_any_directory() {
    let Some(tflint) = std::env::var_os("RASP_PARITY_TFLINT") else {
        assert!(
            std::env::var_os("CI").is_none(),
            "RASP_PARITY_TFLINT must point at the official tflint binary in CI"
        );
        return;
    };
    let quiet = "rule \"terraform_unused_declarations\" {\n  enabled = false\n}\nrule \"terraform_typed_variables\" {\n  enabled = false\n}\nrule \"terraform_required_version\" {\n  enabled = false\n}\n";
    let unused = "variable \"unused\" {\n  type = string\n}\n";
    let repo = Repo::new(&[
        ("rasp.toml", "[lint.terraform]\nconfig = \"all.hcl\"\n"),
        ("all.hcl", ""),
        (".tflint.hcl", quiet),
        ("inherits/rasp.toml", "[rules]\ntodo-comments = \"off\"\n"),
        ("inherits/main.tf", unused),
        (
            "named/rasp.toml",
            "[lint.terraform]\nconfig = \"own.hcl\"\n",
        ),
        ("named/own.hcl", quiet),
        ("named/main.tf", unused),
        ("found/rasp.toml", "root = true\n"),
        ("found/.tflint.hcl", quiet),
        ("found/main.tf", unused),
        (
            "alone/rasp.toml",
            "root = true\n[rules]\n\"tflint/terraform_unused_declarations\" = \"error\"\n",
        ),
        ("alone/main.tf", unused),
    ]);
    let lint = |dir: &str| {
        let run = repo.rasp_with(dir, &["lint", "--output-format", "json"], "", |command| {
            _ = command
                .env("RASP_NO_CACHE", "1")
                .env("RASP_TFLINT", &tflint);
        });
        let report: serde_json::Value =
            serde_json::from_str(&run.stdout).unwrap_or_else(|_| panic!("{}", run.both()));
        assert!(!run.both().contains("could not"), "{}", run.both());
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|found| found["rule"].as_str() == Some("tflint/terraform_unused_declarations"))
            .map(|found| {
                (
                    repo.root
                        .join(dir)
                        .join(found["path"].as_str().unwrap())
                        .strip_prefix(&repo.root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    found["severity"].as_str().unwrap().to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    let found = |path: &str, severity: &str| (path.to_owned(), severity.to_owned());
    let inherits = found("inherits/main.tf", "warn");
    let alone = found("alone/main.tf", "error");
    assert_eq!(lint(""), [alone.clone(), inherits.clone()]);
    assert_eq!(lint("inherits"), [inherits]);
    assert_eq!(lint("alone"), [alone]);
    assert_eq!(lint("named"), []);
    assert_eq!(lint("found"), []);
}

#[test]
fn a_broken_ruff_config_outside_the_project_is_named() {
    let repo = Repo::new(&[
        ("web/rasp.toml", "root = true\n"),
        ("utils/rasp.toml", "root = true\n"),
        ("utils/a.py", "x = 1\n"),
        ("utils/py/pyproject.toml", "[tool.ruff]\nbogus = 1\n"),
        ("utils/py/b.py", UNUSED),
    ]);
    for args in [["lint", "../utils"], ["fmt", "../utils"]] {
        let run = repo.rasp("web", &args);
        assert_eq!(run.code, Some(2), "{}", run.both());
        assert!(run.both().contains("pyproject.toml"), "{}", run.both());
    }
}

#[test]
fn every_file_keeps_its_line_in_a_report_of_json_lines() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a.py", "x=1\n"),
        ("web/rasp.toml", "[fmt.python]\nprint_width = 60\n"),
        ("web/b.py", "x=1\n"),
    ]);
    let run = repo.rasp(
        "",
        &[
            "fmt",
            "--check",
            "--output-format",
            "json-lines",
            "a.py",
            "web/b.py",
        ],
    );
    for name in ["a.py", "b.py"] {
        assert!(run.stdout.contains(name), "{}", run.both());
    }
}

#[test]
fn a_package_without_python_still_gets_a_report() {
    let repo = Repo::new(&[
        ("web/rasp.toml", "[lint.python]\nselect = [\"F\"]\n"),
        ("web/notes.txt", "a\n"),
    ]);
    let run = repo.rasp("", &["lint", "web", "--output-format", "json"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    drop(
        serde_json::from_str::<serde_json::Value>(&run.stdout)
            .unwrap_or_else(|_| panic!("{}", run.both())),
    );
    assert_ne!(repo.rasp("", &["lint", "web"]).stdout, "");
}

#[test]
fn allowed_paths_of_a_rule_start_from_the_folder_of_their_config() {
    let debug = "console.log(1);\n";
    let allowed = "{ level = \"error\", allow_paths = [\"scripts/\"] }";
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        (
            "pkg/rasp.toml",
            &format!("[rules]\ndebug-leftovers = {allowed}\n"),
        ),
        ("pkg/scripts/a.ts", debug),
        ("pkg/b.ts", debug),
        (
            "over/rasp.toml",
            &format!(
                "[[overrides]]\nfiles = [\"**\"]\nrules = {{ debug-leftovers = {allowed} }}\n"
            ),
        ),
        ("over/scripts/a.ts", debug),
        ("over/b.ts", debug),
    ]);
    let paths = |dir: &str| -> Vec<String> {
        repo.findings(dir, &["--rule", "debug-leftovers"])
            .into_iter()
            .map(|(path, ..)| path)
            .collect()
    };
    assert_eq!(paths(""), ["over/b.ts", "pkg/b.ts"]);
    assert_eq!(paths("pkg").len(), 1);
    assert_eq!(paths("over").len(), 1);
}

#[test]
fn an_exclude_does_not_match_folders_above_its_config() {
    let repo = Repo::new(&[
        ("a/rasp.toml", "root = true\n"),
        (
            "legacy/b/rasp.toml",
            "root = true\n[files]\nexclude = [\"legacy\", \"*.toml\"]\n[rules]\ntodo-comments = \"error\"\n",
        ),
        (
            "legacy/b/sub/rasp.toml",
            "[rules]\ntodo-comments = \"off\"\n",
        ),
        ("legacy/b/sub/a.ts", TODO),
    ]);
    for (dir, target) in [
        ("", "legacy/b/sub"),
        ("a", "../legacy/b/sub"),
        ("legacy/b", "sub"),
        ("legacy/b/sub", "."),
    ] {
        let run = repo.rasp(dir, &["check", "--rule", "todo-comments", target]);
        assert_eq!(run.code, Some(0), "{dir}: {}", run.both());
    }
}

#[test]
fn python_that_only_ruff_finds_keeps_the_config_of_its_folder() {
    let repo = Repo::new(&[
        ("rasp.toml", "[lint.python]\nrespect-gitignore = false\n"),
        (".gitignore", "/gen/\n"),
        ("gen/rasp.toml", "[lint.python]\nselect = [\"F\"]\n"),
        ("gen/b.py", UNUSED),
        ("gen/sub/d.py", UNUSED),
        ("web/rasp.toml", "[lint.python]\nselect = [\"E\"]\n"),
        ("web/c.py", UNUSED),
        ("twin/rasp.toml", "[lint.python]\nselect = [\"F\"]\n"),
        ("twin/e.py", "x = 1\n"),
    ]);
    let run = repo.rasp("", &["lint", "--output-format", "concise"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    for (name, found) in [
        ("gen/b.py", true),
        ("gen/sub/d.py", true),
        ("web/c.py", false),
    ] {
        assert_eq!(run.stdout.contains(name), found, "{name}: {}", run.both());
    }
}

#[test]
fn doctor_compares_both_sides_with_the_config_of_today() {
    let repo = Repo::new(&[
        ("rasp.toml", "bogus = 1\n"),
        ("gen/g.ts", "debugger;\n"),
        ("a.ts", "export const a = 1;\n"),
    ]);
    let git = |args: &[&str]| {
        let done = Command::new("git")
            .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
            .args(args)
            .current_dir(&repo.root)
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    };
    git(&["add", "-A"]);
    git(&["commit", "-qm", "a"]);
    std::fs::write(repo.root.join("rasp.toml"), "").unwrap();
    let run = repo.rasp("", &["doctor", "--base", "HEAD", "--fail-on", "error"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_outside_the_repository_keeps_the_config_of_the_project() {
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "[rules]\ntodo-comments = \"error\"\n[lint.python]\nselect = [\"W\"]\n",
        ),
        ("web/rasp.toml", "[lint.python]\nselect = [\"E\"]\n"),
        ("web/w.py", "x = 1\n"),
    ]);
    let outside = tempfile::tempdir().unwrap();
    for (name, text) in [("o.py", UNUSED), ("o.ts", TODO)] {
        std::fs::write(outside.path().join(name), text).unwrap();
        std::os::unix::fs::symlink(outside.path().join(name), repo.root.join(name)).unwrap();
    }
    for args in [&["lint"][..], &["lint", "o.py"]] {
        let run = repo.rasp("", args);
        assert_eq!(run.code, Some(0), "{args:?}: {}", run.both());
    }
    let run = repo.rasp("", &["check", "o.ts"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
}

#[test]
fn a_linter_without_a_config_runs_from_the_folder_of_the_only_rasp_config() {
    let messy = "SELECT a  from  b\n";
    let repo = Repo::new(&[
        ("app/rasp.toml", ""),
        ("app/.sqruffignore", "skip/\n"),
        ("app/skip/a.sql", messy),
        ("app/b.sql", messy),
    ]);
    for (dir, target) in [("app", "."), ("", "app"), ("", ".")] {
        std::fs::write(repo.root.join("app/b.sql"), messy).unwrap();
        drop(repo.rasp(dir, &["lint", "--fix", target]));
        let text = |name: &str| std::fs::read_to_string(repo.root.join(name)).unwrap();
        assert_eq!(text("app/skip/a.sql"), messy, "{dir} {target}");
        assert_ne!(text("app/b.sql"), messy, "{dir} {target}");
    }
}

#[test]
fn a_cached_task_runs_again_when_the_config_of_a_package_changes() {
    let task = "[tasks.chk]\nstep = \"check\"\ninputs = [\"**/*.js\"]\n";
    for (ignored, args) in [
        ("", &["run", "chk"][..]),
        ("pkg/rasp.toml\n", &["run", "chk"]),
        ("", &["run", "chk", "--config", "my.toml"]),
    ] {
        let repo = Repo::new(&[
            ("rasp.toml", task),
            ("my.toml", task),
            (".gitignore", ignored),
            ("pkg/rasp.toml", "[rules]\ndebug-leftovers = \"off\"\n"),
            ("pkg/a.js", "debugger;\n"),
        ]);
        let first = repo.rasp("", args);
        assert_eq!(first.code, Some(0), "{}", first.both());
        let second = repo.rasp("", args);
        assert!(second.both().contains("cached"), "{}", second.both());
        std::fs::write(
            repo.root.join("pkg/rasp.toml"),
            "[rules]\ndebug-leftovers = \"error\"\n",
        )
        .unwrap();
        let third = repo.rasp("", args);
        assert_eq!(third.code, Some(1), "{ignored} {args:?}: {}", third.both());
    }
}

#[cfg(unix)]
#[test]
fn a_link_into_another_package_is_formatted_with_the_config_of_the_real_file() {
    for name in ["x.py", "x.ts", "x.md"] {
        let text = match name {
            "x.py" | "x.ts" => "print('ab')\n",
            _ => "```python\nprint('ab')\n```\n",
        };
        let repo = Repo::new(&[
            ("a/rasp.toml", "[fmt]\nsingle_quote = true\n"),
            ("a/own.py", "x = 1\n"),
            ("b/rasp.toml", "[fmt]\nsingle_quote = false\n"),
            (&format!("b/{name}"), text),
        ]);
        let link = format!("a/link-{name}");
        std::os::unix::fs::symlink(format!("../b/{name}"), repo.root.join(&link)).unwrap();
        for args in [&["fmt"][..], &["fmt", &link], &["fmt", "a"], &["fmt", "b"]] {
            let run = repo.rasp("", args);
            assert_eq!(run.code, Some(0), "{args:?}: {}", run.both());
            let check = repo.rasp("", &["fmt", "--check"]);
            assert_eq!(check.code, Some(0), "{name} {args:?}: {}", check.both());
        }
        let now = std::fs::read_to_string(repo.root.join("b").join(name)).unwrap();
        assert!(now.contains("print(\"ab\")"), "{name}: {now}");
        assert!(repo.root.join(&link).is_symlink());
    }
}

#[test]
fn a_dead_link_is_named_from_the_folder_of_the_run() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("p/rasp.toml", ""),
        ("p/README.md", "# A\n\n[a](./missing.md)\n"),
    ]);
    let run = repo.rasp("p", &["lint"]);
    assert!(run.both().contains(" missing.md"), "{}", run.both());
    let run = repo.rasp("", &["lint"]);
    assert!(run.both().contains(" p/missing.md"), "{}", run.both());
}

#[test]
fn a_bare_ruff_exclude_of_a_package_does_not_match_the_folders_above_it() {
    let repo = Repo::new(&[
        ("rasp.toml", "[lint.python]\nextend-exclude = [\"top\"]\n"),
        (
            "old/pkg/rasp.toml",
            "[lint.python]\nselect = [\"F\"]\nextend-exclude = [\"old\", \".\", \"./\"]\n",
        ),
        ("old/pkg/a.py", UNUSED),
        ("old/pkg/old/b.py", UNUSED),
        ("old/pkg/top/c.py", UNUSED),
    ]);
    for (dir, args) in [
        ("", &["lint"][..]),
        ("", &["lint", "old/pkg"]),
        ("", &["lint", "old/pkg/a.py"]),
        ("old/pkg", &["lint"]),
    ] {
        let run = repo.rasp(dir, args);
        assert_eq!(run.code, Some(1), "{dir} {args:?}: {}", run.both());
        let said = run.both();
        assert!(said.contains("a.py"), "{dir} {args:?}: {said}");
    }
    let run = repo.rasp("", &["lint"]);
    assert!(!run.both().contains("b.py"), "{}", run.both());
}
