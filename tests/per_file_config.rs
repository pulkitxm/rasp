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
fn a_config_that_cannot_be_used_names_the_way_to_leave_its_folder_out() {
    let repo = monorepo(&[
        ("fixtures/broken/rasp.toml", "autofx = true\n"),
        ("fixtures/broken/cart.ts", TODO),
    ]);
    for command in [&["check"][..], &["fmt", "--check"], &["spell"]] {
        let run = repo.rasp("", command);
        assert_eq!(run.code, Some(2), "{}", run.both());
        assert!(
            run.stderr
                .contains("add `fixtures/broken/**` to `exclude` under [files]"),
            "{}",
            run.both()
        );
    }
    let config = repo.root.join("rasp.toml");
    let own = std::fs::read_to_string(&config).unwrap_or_default();
    let exclude = "[files]\nexclude = [\"fixtures/broken/**\"]\n";
    std::fs::write(config, format!("{own}\n{exclude}")).unwrap();
    let run = repo.rasp("", &["spell"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let run = repo.rasp("fixtures/broken", &["spell"]);
    assert!(!run.stderr.contains("to `exclude`"), "{}", run.both());
}

#[test]
fn lint_ends_at_a_broken_config_in_a_folder_without_a_file_to_lint() {
    let repo = monorepo(&[
        ("web/rasp.toml", "[lint\n"),
        ("web/README.md", "# Tea\n"),
        ("till.js", "export {};\n"),
    ]);
    for args in [&["lint"][..], &["lint", "web"]] {
        let run = repo.rasp("", args);
        assert_eq!(run.code, Some(2), "{args:?}: {}", run.both());
        assert!(
            run.stderr.contains("add `web/**` to `exclude`"),
            "{args:?}: {}",
            run.both()
        );
    }
    let run = repo.rasp("", &["lint", "till.js"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let config = repo.root.join("rasp.toml");
    let own = std::fs::read_to_string(&config).unwrap_or_default();
    let exclude = "[files]\nexclude = [\"web/**\"]\n";
    std::fs::write(config, format!("{own}\n{exclude}")).unwrap();
    let run = repo.rasp("", &["lint"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[test]
fn the_way_to_leave_a_folder_out_works_for_a_name_with_brackets() {
    let repo = monorepo(&[("app/[slug]/rasp.toml", "autofx = true\n")]);
    let run = repo.rasp("", &["spell"]);
    assert_eq!(run.code, Some(2), "{}", run.both());
    let advice = run.stderr.split("add `").nth(1).unwrap_or_default();
    let glob = advice.split('`').next().unwrap_or_default();
    let config = repo.root.join("rasp.toml");
    let own = std::fs::read_to_string(&config).unwrap_or_default();
    let exclude = format!("{own}\n[files]\nexclude = [\"{glob}\"]\n");
    std::fs::write(config, exclude).unwrap();
    let run = repo.rasp("", &["spell"]);
    assert_eq!(run.code, Some(0), "{glob}: {}", run.both());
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
        (".eslintignore", "old/\n"),
        ("old/o.js", "debugger;\n"),
        ("web/rasp.toml", "[files]\nexclude = [\"made/**\"]\n"),
        ("web/made/m.ts", "debugger;\n"),
        ("web/w.ts", "debugger;\n"),
    ]);
    let run = repo.rasp("", &["doctor", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    let text = report.to_string();
    for shown in ["src/a.ts", ".storybook/m.js", "web/w.ts"] {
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
fn a_config_counts_wherever_its_files_are_checked() {
    let broken = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"fixtures/**\"]\n"),
        ("fixtures/bad/rasp.toml", "bogus = 1\n"),
        ("fixtures/bad/a.ts", "export const a = 1;\n"),
    ]);
    let run = broken.rasp("", &["check"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    for exclude in ["gen", "**/gen", "*en", "*.toml", "rasp.toml"] {
        let root =
            format!("[files]\nexclude = [\"{exclude}\"]\n[rules]\ntodo-comments = \"error\"\n");
        let repo = Repo::new(&[
            ("rasp.toml", &root),
            (
                "gen/rasp.toml",
                "[rules]\ntodo-comments = \"off\"\n[lint.python.lint]\nignore = [\"F401\"]\n",
            ),
            ("gen/x.py", "import os\n"),
            ("gen/cart.ts", TODO),
        ]);
        for args in [&["check"][..], &["check", "gen"], &["lint", "--fix"]] {
            let run = repo.rasp("", args);
            assert_eq!(run.code, Some(0), "{exclude} {args:?}: {}", run.both());
        }
        let leaves_out_the_folder = !exclude.contains("toml");
        let run = repo.rasp("", &["lint", "gen/x.py"]);
        assert_eq!(
            run.code,
            Some(i32::from(leaves_out_the_folder)),
            "{exclude}: {}",
            run.both()
        );
        let text = std::fs::read_to_string(repo.root.join("gen/x.py")).unwrap();
        assert_eq!(text, "import os\n", "{exclude}");
    }
}

#[test]
fn doctor_reads_both_sides_of_a_comparison_with_the_config_of_today() {
    let repo = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"legacy/**\"]\n"),
        ("legacy/a.js", "debugger;\n"),
        ("src/b.js", "export const b = 1;\n"),
    ]);
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
            .args(args)
            .current_dir(&repo.root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "first"]);
    std::fs::write(repo.root.join("rasp.toml"), "").unwrap();
    let run = repo.rasp("", &["doctor", "--base", "HEAD", "--format", "json"]);
    let report: serde_json::Value =
        serde_json::from_str(&run.stdout).unwrap_or_else(|error| panic!("{error}: {}", run.both()));
    let old: Vec<&serde_json::Value> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|found| found["path"] == "legacy/a.js")
        .collect();
    assert!(!old.is_empty(), "{}", run.both());
    assert!(old.iter().all(|found| found["status"] != "new"), "{old:?}");
}

#[test]
fn a_package_formats_python_below_a_folder_name_that_is_skipped_elsewhere() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("vendor/pay/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("vendor/pay/a.py", "a = \"x\"\n"),
        ("web/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("web/dist/b.py", "b = \"x\"\n"),
    ]);
    for path in ["vendor/pay", "web/dist/b.py"] {
        let run = repo.rasp("", &["fmt", "--check", path]);
        assert_eq!(run.code, Some(1), "{path}: {}", run.both());
    }
    let run = repo.rasp("", &["fmt", "vendor/pay", "web/dist/b.py"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert_eq!(read(&repo, "vendor/pay/a.py"), "a = 'x'\n");
    assert_eq!(read(&repo, "web/dist/b.py"), "b = 'x'\n");
}

#[test]
fn python_in_markdown_follows_the_config_of_its_file() {
    let page = "# Pay\n\n```python\na = \"x\"\n```\n";
    let quoted = page.replace("\"x\"", "'x'");
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("README.md", page),
        ("web/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("web/README.md", page),
    ]);
    let run = repo.rasp("", &["fmt"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert_eq!(read(&repo, "README.md"), page);
    assert_eq!(read(&repo, "web/README.md"), quoted);
    for dir in ["", "web"] {
        let run = repo.rasp(dir, &["fmt", "--check"]);
        assert_eq!(run.code, Some(0), "{dir}: {}", run.both());
    }
}

#[test]
fn python_reports_of_several_configs_are_one_document() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a.py", "a  = 1\n"),
        ("web/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("web/b.py", "b  = 1\n"),
    ]);
    let report = |format: &str| {
        let run = repo.rasp("", &["fmt", "--check", "--output-format", format]);
        assert_eq!(run.code, Some(1), "{}", run.both());
        assert!(run.stdout.contains("a.py"), "{}", run.both());
        assert!(run.stdout.contains("b.py"), "{}", run.both());
        run.stdout
    };
    let json = |format: &str| -> serde_json::Value {
        let text = report(format);
        let mut documents = serde_json::Deserializer::from_str(&text).into_iter();
        let first = documents.next().unwrap();
        first.unwrap_or_else(|error| panic!("{format}: {error}: {text}"))
    };
    let sarif = json("sarif");
    assert_eq!(sarif["runs"].as_array().unwrap().len(), 1);
    assert_eq!(sarif["runs"][0]["results"].as_array().unwrap().len(), 2);
    assert_eq!(json("gitlab").as_array().unwrap().len(), 2);
    assert_eq!(json("rdjson")["diagnostics"].as_array().unwrap().len(), 2);
    let junit = report("junit");
    assert_eq!(junit.matches("<testsuites").count(), 1, "{junit}");
    assert_eq!(junit.matches("</testsuites>").count(), 1, "{junit}");
    assert!(junit.contains("failures=\"2\""), "{junit}");
}

#[test]
fn ruff_globs_match_from_the_folder_of_their_config() {
    let source = "import os\n";
    let repo = Repo::new(&[
        ("rasp.toml", "[lint.python]\nselect = [\"F\"]\n"),
        ("tests/a.py", source),
        (
            "web/rasp.toml",
            "[lint.python.per-file-ignores]\n\"tests/**\" = [\"F401\"]\n",
        ),
        ("web/tests/b.py", source),
        ("web/src/c.py", source),
    ]);
    for dir in ["", "web", "web/src"] {
        let up = "../".repeat(dir.split('/').filter(|part| !part.is_empty()).count());
        let target = format!("{up}.");
        let run = repo.rasp(dir, &["lint", &target]);
        assert_eq!(run.code, Some(1), "{}", run.both());
        assert!(run.both().contains("a.py"), "{dir}: {}", run.both());
        assert!(run.both().contains("c.py"), "{dir}: {}", run.both());
        assert!(!run.both().contains("b.py"), "{dir}: {}", run.both());
    }
}

#[cfg(unix)]
fn recorder(repo: &Repo, name: &str, reply: &str) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = repo.root.parent().unwrap();
    let (tool, log) = (folder.join(name), folder.join(format!("{name}.log")));
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> '{}'\nprintf '%s' '{reply}'\n",
        log.display()
    );
    std::fs::write(&tool, script).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    (tool, log)
}

#[cfg(unix)]
#[test]
fn a_linter_path_starts_at_the_folder_of_its_config() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        (
            "packages/api/rasp.toml",
            "[lint.cpp]\ncompile_commands = \"out\"\n",
        ),
        ("packages/api/out/compile_commands.json", "[]\n"),
        ("packages/api/src/a.cpp", "int a() { return 1; }\n"),
        ("b.cpp", "int b() { return 1; }\n"),
    ]);
    let (tool, log) = recorder(&repo, "clang-tidy", "");
    let database = repo.root.join("packages/api/out");
    for dir in ["", "packages/api", "packages/api/src"] {
        drop(std::fs::remove_file(&log));
        let run = repo.rasp_with(dir, &["lint"], "", |command| {
            _ = command
                .env("RASP_NO_CACHE", "1")
                .env("RASP_CLANG_TIDY", &tool);
        });
        assert!(
            !run.both().contains("compile_commands.json"),
            "{}",
            run.both()
        );
        let seen = std::fs::read_to_string(&log).unwrap();
        for line in seen.lines().filter(|line| line.contains(".cpp")) {
            let here = line.contains(&format!("-p {}", database.display()));
            assert_eq!(here, line.contains("a.cpp"), "{dir}: {line}");
        }
        assert!(seen.contains("a.cpp"), "{dir}: {seen}");
    }
}

#[cfg(unix)]
#[test]
fn packages_with_the_same_linter_settings_share_one_run() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a.sh", "#!/bin/sh\necho a\n"),
        ("web/rasp.toml", "[rules]\ntodo-comments = \"off\"\n"),
        ("web/b.sh", "#!/bin/sh\necho b\n"),
        ("api/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("api/c.sh", "#!/bin/sh\necho c\n"),
    ]);
    let (tool, log) = recorder(&repo, "shellcheck", "{\"comments\":[]}");
    let run = repo.rasp_with("", &["lint"], "", |command| {
        _ = command
            .env("RASP_NO_CACHE", "1")
            .env("RASP_SHELLCHECK", &tool);
    });
    let seen = std::fs::read_to_string(&log).unwrap_or_else(|_| panic!("{}", run.both()));
    let runs = seen.lines().filter(|line| line.contains(".sh")).count();
    assert_eq!(runs, 1, "{seen}");
}

#[test]
fn python_outside_the_package_of_the_run_follows_its_own_config() {
    let repo = Repo::new(&[
        ("a.py", "import os\n"),
        ("p/rasp.toml", "[lint.python.lint]\nselect = [\"E501\"]\n"),
        ("p/b.py", "import os\n"),
    ]);
    let absolute = repo.root.join("a.py");
    for path in ["../a.py", absolute.to_str().unwrap()] {
        let run = repo.rasp("p", &["lint", path]);
        assert_eq!(run.code, Some(1), "{path}: {}", run.both());
        assert!(run.both().contains("F401"), "{path}: {}", run.both());
    }
    let run = repo.rasp("", &["lint", "p"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[cfg(unix)]
#[test]
fn a_linked_python_file_follows_the_config_of_the_real_file() {
    let repo = Repo::new(&[
        ("p/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("p/a.py", "f(\"a\")\n"),
    ]);
    std::os::unix::fs::symlink("p/a.py", repo.root.join("top.py")).unwrap();
    let run = repo.rasp("", &["fmt"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert_eq!(read(&repo, "p/a.py"), "f('a')\n");
    let run = repo.rasp("", &["fmt", "--check"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[cfg(unix)]
#[test]
fn an_exclude_holds_below_a_folder_whose_name_is_a_glob() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a*b/rasp.toml", "[files]\nexclude = [\"src/gen\"]\n"),
        ("a*b/src/gen/x.ts", TODO),
    ]);
    assert!(repo.findings("", &[]).is_empty());
}

#[test]
fn a_config_that_is_wrong_is_named() {
    for text in [
        "[files]\nexclude = [\"a[\"]\n",
        "[rules]\nnope = \"off\"\n",
        "bogus = 1\n",
    ] {
        let repo = Repo::new(&[("rasp.toml", ""), ("p/rasp.toml", text), ("p/a.ts", TODO)]);
        let run = repo.rasp("", &["check"]);
        assert_eq!(run.code, Some(2), "{}", run.both());
        let shown = run.both().replace('\\', "/");
        assert!(shown.contains("p/rasp.toml"), "{shown}");
    }
}

#[test]
fn a_git_selection_does_not_count_as_a_typed_path() {
    let source = "import os\n";
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a.py", source),
        ("pkg/rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        ("pkg/gen/b.py", source),
        ("pkg/c.py", source),
    ]);
    let added = Command::new("git")
        .args(["add", "."])
        .current_dir(&repo.root)
        .status()
        .unwrap();
    assert!(added.success());
    let run = repo.rasp("", &["lint", "--staged"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(run.both().contains("a.py"), "{}", run.both());
    assert!(run.both().contains("c.py"), "{}", run.both());
    assert!(!run.both().contains("b.py"), "{}", run.both());
    let run = repo.rasp("", &["lint", "--staged", "--fix"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let kept = std::fs::read_to_string(repo.root.join("pkg/gen/b.py")).unwrap();
    assert_eq!(kept, source);
}

#[test]
fn a_too_deep_file_does_not_bring_back_excluded_ones() {
    let deep = format!("a = {}1{}\n", "(".repeat(3000), ")".repeat(3000));
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a.py", &deep),
        ("pkg/rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        ("pkg/gen/b.py", "b  = 1\n"),
        ("pkg/c.py", "c  = 1\n"),
    ]);
    let run = repo.rasp("", &["fmt", "."]);
    assert_eq!(run.code, Some(2), "{}", run.both());
    let read = |path: &str| std::fs::read_to_string(repo.root.join(path)).unwrap();
    assert_eq!(read("pkg/gen/b.py"), "b  = 1\n");
    assert_eq!(read("pkg/c.py"), "c = 1\n");
}

#[test]
fn a_typed_path_is_checked_even_when_its_config_excludes_it() {
    let repo = Repo::new(&[
        ("rasp.toml", "[lint.python]\nexclude = [\"gen\"]\n"),
        ("gen/a.py", "import os\na  = 1\n"),
        ("pkg/rasp.toml", "[lint.python]\nline-length = 40\n"),
        ("pkg/a.py", "a = 1\n"),
    ]);
    let run = repo.rasp("", &["lint", "gen/a.py", "pkg/a.py"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(run.both().contains("F401"), "{}", run.both());
    let run = repo.rasp("", &["fmt", "--check", "gen/a.py", "pkg/a.py"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    let run = repo.rasp("", &["lint"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[test]
fn a_python_lint_report_of_several_configs_is_one_document() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a.py", "import os\n"),
        ("pkg/rasp.toml", "[lint.python]\nline-length = 40\n"),
        ("pkg/b.py", "import sys\n"),
    ]);
    let run = repo.rasp("", &["lint", "--output-format", "rdjson"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    let mut documents =
        serde_json::Deserializer::from_str(&run.stdout).into_iter::<serde_json::Value>();
    let first = documents.next().unwrap().unwrap();
    assert_eq!(first["diagnostics"].as_array().unwrap().len(), 2);
    assert!(!matches!(documents.next(), Some(Ok(_))), "{}", run.stdout);
}

#[test]
fn a_typed_path_below_an_excluded_folder_is_checked() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("p/rasp.toml", "[lint.python]\nextend-exclude = [\"gen\"]\n"),
        ("p/gen/a.py", "import  os\n"),
        ("p/ok.py", "a = 1\n"),
    ]);
    for path in ["p/gen/a.py", "p/gen"] {
        let run = repo.rasp("", &["lint", path]);
        assert_eq!(run.code, Some(1), "{path}: {}", run.both());
        assert!(run.both().contains("F401"), "{path}: {}", run.both());
        let run = repo.rasp("", &["fmt", "--check", path]);
        assert_eq!(run.code, Some(1), "{path}: {}", run.both());
    }
    for args in [
        &["lint", "p"][..],
        &["lint", "--force-exclude", "p/ok.py"],
        &["lint", "--force-exclude", "p/gen/a.py"],
        &["lint", "--force-exclude"],
        &["fmt", "--check", "--force-exclude", "p/ok.py"],
    ] {
        let run = repo.rasp("", args);
        assert_eq!(run.code, Some(0), "{args:?}: {}", run.both());
    }
}

#[cfg(unix)]
#[test]
fn a_path_through_a_link_leaves_out_what_the_real_one_does() {
    let repo = Repo::new(&[
        ("rasp.toml", "[lint.python]\nexclude = [\"old\"]\n"),
        ("old/a.py", "import  os\n"),
        ("b.py", "b = 1\n"),
        ("p/rasp.toml", "[lint.python]\nextend-exclude = [\"gen\"]\n"),
        ("p/gen/a.py", "import  os\n"),
        ("p/ok.py", "a = 1\n"),
    ]);
    let beside = tempfile::tempdir().unwrap();
    let link = beside.path().join("link");
    std::os::unix::fs::symlink(&repo.root, &link).unwrap();
    for (args, path, code) in [
        (&["lint"][..], "p", 0),
        (&["lint"], "p/gen", 1),
        (&["lint"], "p/gen/a.py", 1),
        (&["lint", "--force-exclude"], "p/gen/a.py", 0),
        (&["lint", "--force-exclude"], "old/a.py", 0),
        (&["lint"], "", 0),
        (&["fmt", "--check"], "p", 0),
        (&["fmt", "--check"], "p/gen", 1),
        (&["fmt", "--check", "--force-exclude"], "p/gen/a.py", 0),
        (&["fmt", "--check", "--force-exclude"], "old/a.py", 0),
    ] {
        for folder in [&repo.root, &link] {
            let path = folder.join(path);
            let args = [args, &[path.to_str().unwrap()]].concat();
            let run = repo.rasp("", &args);
            assert_eq!(run.code, Some(code), "{args:?}: {}", run.both());
        }
    }
}

#[test]
fn python_source_folders_start_at_their_config() {
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "[lint.python]\nsrc = [\"pkg/lib\"]\nnamespace-packages = [\"pkg/ns\"]\n[lint.python.lint]\nselect = [\"F\", \"I\", \"INP\"]\n",
        ),
        (
            "pkg/rasp.toml",
            "[lint.python]\nsrc = [\"lib\"]\nnamespace-packages = [\"ns\"]\n",
        ),
        ("pkg/__init__.py", ""),
        ("pkg/lib/mylib/__init__.py", ""),
        (
            "pkg/use.py",
            "import requests\n\nimport mylib\n\nprint(mylib, requests)\n",
        ),
        ("pkg/ns/n.py", "x = 1\n"),
    ]);
    for (dir, args) in [
        ("", &["lint"][..]),
        ("", &["lint", "pkg"]),
        ("pkg", &["lint"]),
    ] {
        let run = repo.rasp(dir, args);
        assert_eq!(run.code, Some(0), "{dir} {args:?}: {}", run.both());
    }
}

#[test]
fn allowed_folders_of_a_rule_start_at_their_config() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        (
            "p/rasp.toml",
            "[rules]\ndebug-leftovers = { level = \"error\", allow_paths = [\"scripts/\"] }\n",
        ),
        ("p/scripts/a.js", "console.log(1);\n"),
        ("p/b.js", "console.log(1);\n"),
    ]);
    for (dir, file) in [("", "p/b.js"), ("p", "b.js")] {
        let run = repo.rasp(dir, &["check"]);
        assert_eq!(run.code, Some(1), "{}", run.both());
        assert!(run.both().contains(file), "{}", run.both());
        assert!(!run.both().contains("scripts"), "{}", run.both());
    }
}

#[test]
fn an_ignored_config_is_read_by_every_command() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        (".gitignore", "p/rasp.toml\n"),
        ("p/rasp.toml", "[lint.python.lint]\nselect = [\"E501\"]\n"),
        ("p/m.py", "import os\n"),
    ]);
    for args in [&["lint"][..], &["lint", "p"], &["lint", "p/m.py"]] {
        let run = repo.rasp("", args);
        assert_eq!(run.code, Some(0), "{args:?}: {}", run.both());
    }
}

#[test]
fn json_lines_of_several_configs_stay_lines() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a.py", "import os\n"),
        ("pkg/rasp.toml", "[lint.python]\nline-length = 40\n"),
        ("pkg/b.py", "import sys\n"),
    ]);
    let run = repo.rasp("", &["lint", "--output-format", "json-lines"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    let found = run
        .stdout
        .lines()
        .filter(|line| serde_json::from_str::<serde_json::Value>(line).is_ok())
        .count();
    assert!(found >= 2, "{}", run.both());
}

#[test]
fn a_wrong_python_option_names_its_config() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("a.py", "a = 1\n"),
        ("pkg/rasp.toml", "[lint.python]\nbogus = 1\n"),
        ("pkg/b.py", "b = 1\n"),
    ]);
    let run = repo.rasp("", &["lint"]);
    assert_eq!(run.code, Some(2), "{}", run.both());
    let shown = run.both().replace('\\', "/");
    assert!(shown.contains("pkg/rasp.toml"), "{shown}");
}

#[test]
fn a_typed_folder_follows_only_the_excludes_of_the_command() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        (
            "p/rasp.toml",
            "[lint.python.lint]\nexclude = [\"gen/**\"]\n",
        ),
        ("p/gen/a.py", "import  os\n"),
        (
            "q/rasp.toml",
            "[lint.python.format]\nexclude = [\"gen/**\"]\n",
        ),
        ("q/gen/a.py", "import  os\n"),
    ]);
    for (args, code) in [
        (&["fmt", "--check", "p/gen"][..], 1),
        (&["lint", "p/gen"], 0),
        (&["lint", "p/gen/a.py"], 1),
        (&["fmt", "--check", "q/gen"], 0),
        (&["fmt", "--check", "q/gen/a.py"], 1),
        (&["lint", "q/gen"], 1),
    ] {
        let run = repo.rasp("", args);
        assert_eq!(run.code, Some(code), "{args:?}: {}", run.both());
    }
}

#[cfg(unix)]
#[test]
fn a_typed_folder_behind_a_link_is_checked() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("p/rasp.toml", "[lint.python]\nextend-exclude = [\"gen\"]\n"),
        ("p/gen/a.py", "import  os\n"),
    ]);
    std::os::unix::fs::symlink("p", repo.root.join("lp")).unwrap();
    for args in [&["lint", "lp/gen"][..], &["fmt", "--check", "lp/gen"]] {
        let run = repo.rasp("", args);
        assert_eq!(run.code, Some(1), "{args:?}: {}", run.both());
    }
}

#[test]
fn excluded_files_stay_excluded_without_the_force_flag() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("p/rasp.toml", "[lint.python]\nextend-exclude = [\"gen\"]\n"),
        ("p/gen/a.py", "import  os\n"),
        ("p/ok.py", "a = 1\n"),
    ]);
    for args in [
        &["fmt", "--check", "--no-force-exclude"][..],
        &["lint", "--no-force-exclude"],
    ] {
        let run = repo.rasp("", args);
        assert_eq!(run.code, Some(0), "{args:?}: {}", run.both());
    }
}

#[test]
fn a_report_without_files_is_still_a_document() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("p/rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        ("p/gen/a.py", "import os\n"),
    ]);
    for format in ["json", "rdjson", "sarif", "gitlab"] {
        let run = repo.rasp("", &["lint", "--output-format", format, "p/gen"]);
        assert_eq!(run.code, Some(0), "{format}: {}", run.both());
        let document = serde_json::from_str::<serde_json::Value>(&run.stdout);
        assert!(document.is_ok(), "{format}: {}", run.both());
    }
}

#[test]
fn the_source_folders_of_ruff_itself_are_kept() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("p/rasp.toml", "[rules]\n"),
        ("p/pyproject.toml", "[tool.ruff]\nsrc = [\"lib\"]\n"),
        ("p/lib/mine/__init__.py", ""),
        (
            "p/use.py",
            "import requests\n\nimport mine\n\nprint(mine, requests)\n",
        ),
    ]);
    for dir in ["", "p"] {
        let run = repo.rasp(dir, &["lint", "--select", "I"]);
        assert_eq!(run.code, Some(0), "{dir}: {}", run.both());
    }
}

#[test]
fn typed_files_of_any_python_kind_follow_their_own_config() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("p/rasp.toml", "[lint.python.lint]\nignore = [\"F401\"]\n"),
        ("p/one.pyw", "import os\n"),
        ("p/two.pyw", "import os\n"),
        ("p/three.py", "import os\n"),
        ("four.py", "a = 1\n"),
    ]);
    for files in [
        &["p/one.pyw"][..],
        &["p/one.pyw", "p/two.pyw"],
        &["four.py", "p/one.pyw"],
        &["four.py", "p/three.py"],
    ] {
        let args = [&["lint"], files].concat();
        let run = repo.rasp("", &args);
        assert_eq!(run.code, Some(0), "{args:?}: {}", run.both());
    }
}

#[test]
fn a_selection_of_excluded_files_has_no_findings() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("p/rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        ("p/gen/x.py", "import os\n"),
    ]);
    let added = Command::new("git")
        .args(["add", "."])
        .current_dir(&repo.root)
        .status()
        .unwrap();
    assert!(added.success());
    for args in [
        &["lint", "--staged"][..],
        &["lint", "--force-exclude"],
        &["lint", "--staged", "--output-format", "concise"],
    ] {
        let run = repo.rasp("", args);
        assert_eq!(run.code, Some(0), "{args:?}: {}", run.both());
    }
}

#[test]
fn every_output_format_reads_the_config_of_each_typed_file() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("p/rasp.toml", "[lint.python.lint]\nignore = [\"F401\"]\n"),
        ("p/sub/x.py", "import os\n"),
        ("ok.py", "a = 1\n"),
    ]);
    for format in ["json-lines", "grouped", "azure", "concise", "json"] {
        let run = repo.rasp(
            "",
            &[
                "lint",
                "--fix",
                "--output-format",
                format,
                "ok.py",
                "p/sub/x.py",
            ],
        );
        assert_eq!(run.code, Some(0), "{format}: {}", run.both());
        assert_eq!(
            std::fs::read_to_string(repo.root.join("p/sub/x.py")).unwrap(),
            "import os\n",
            "{format}"
        );
    }
}

#[test]
fn files_that_git_ignores_follow_their_own_config() {
    let own = "[lint.python.lint]\nignore = [\"F401\"]\n";
    let flag = Repo::new(&[
        ("rasp.toml", ""),
        (".gitignore", "gen/\n"),
        ("gen/rasp.toml", own),
        ("gen/sub/x.py", "import os\n"),
        ("ok.py", "a = 1\n"),
    ]);
    let run = flag.rasp("", &["lint", "--no-respect-gitignore"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let settings = Repo::new(&[
        ("rasp.toml", ""),
        ("pyproject.toml", "[tool.ruff]\nrespect-gitignore = false\n"),
        (".gitignore", "gen/\n"),
        ("gen/rasp.toml", own),
        ("gen/sub/x.py", "import os\n"),
        ("ok.py", "a = 1\n"),
    ]);
    let run = settings.rasp("", &["lint"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    for ruff in [
        "[tool]\nruff.extend = \"base.toml\"\n",
        "[tool]\nruff = { extend = \"base.toml\" }\n",
        "[tool.ruff]\n\"extend\" = \"base.toml\"\n",
    ] {
        let below = Repo::new(&[
            ("rasp.toml", ""),
            (".gitignore", "gen/\n"),
            ("s/pyproject.toml", ruff),
            ("s/base.toml", "respect-gitignore = false\n"),
            ("s/gen/rasp.toml", own),
            ("s/gen/sub/x.py", "import os\n"),
            ("s/ok.py", "a = 1\n"),
        ]);
        let run = below.rasp("s", &["lint"]);
        assert_eq!(run.code, Some(0), "{ruff}: {}", run.both());
    }
    let other = Repo::new(&[
        ("rasp.toml", "[lint.python]\nextend-include = [\"*.pyw\"]\n"),
        (".gitignore", "p/rasp.toml\n"),
        ("p/rasp.toml", own),
        ("p/x.pyw", "import os\n"),
    ]);
    let run = other.rasp("", &["lint"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[cfg(unix)]
#[test]
fn links_lead_to_the_config_of_the_real_file() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("q/rasp.toml", "[lint.python.lint]\nignore = [\"F401\"]\n"),
        ("q/deep/x.py", "import os\n"),
    ]);
    let link = |to: &str, from: &str| {
        std::os::unix::fs::symlink(to, repo.root.join(from)).unwrap();
    };
    link("q/deep", "link");
    link("q/deep/x.py", "l.py");
    let outside = tempfile::tempdir().unwrap();
    let whole = outside.path().join("whole");
    std::os::unix::fs::symlink(&repo.root, &whole).unwrap();
    for path in ["q/deep", "link", "link/", "l.py", whole.to_str().unwrap()] {
        let run = repo.rasp("", &["lint", path]);
        assert_eq!(run.code, Some(0), "{path}: {}", run.both());
    }
}

#[cfg(unix)]
#[test]
fn a_linked_file_in_a_folder_has_the_config_of_the_real_file() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("b/rasp.toml", "[lint.python.lint]\nignore = [\"F401\"]\n"),
        ("b/sub/x.py", "import os\n"),
        ("a/ok.py", "a = 1\n"),
    ]);
    std::os::unix::fs::symlink("../b/sub/x.py", repo.root.join("a/l.py")).unwrap();
    for paths in [&["a"][..], &["a", "a/ok.py"], &[]] {
        let args = [&["lint", "--fix"], paths].concat();
        let run = repo.rasp("", &args);
        assert_eq!(run.code, Some(0), "{args:?}: {}", run.both());
        let text = std::fs::read_to_string(repo.root.join("b/sub/x.py")).unwrap();
        assert_eq!(text, "import os\n", "{args:?}");
    }
    let excluded = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"x.py\"]\n"),
        ("q/rasp.toml", "[rules]\ntodo-comments = \"off\"\n"),
        ("x.py", "import os\n"),
    ]);
    std::os::unix::fs::symlink("../x.py", excluded.root.join("q/l.py")).unwrap();
    let run = excluded.rasp("", &["lint"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
}

#[test]
fn staged_files_outside_the_package_keep_their_own_config() {
    let ignored = "[lint.python.lint]\nignore = [\"F401\"]\n";
    for (root, package, code) in [(ignored, "", 0), ("", ignored, 1)] {
        let repo = Repo::new(&[
            ("rasp.toml", root),
            ("p/rasp.toml", package),
            ("p/y.py", "a = 1\n"),
            ("ok.py", "import os\n"),
        ]);
        let added = Command::new("git")
            .args(["add", "."])
            .current_dir(&repo.root)
            .status()
            .unwrap();
        assert!(added.success());
        let run = repo.rasp("p", &["lint", "--staged"]);
        assert_eq!(run.code, Some(code), "{}", run.both());
    }
}

#[test]
fn the_sql_dialect_follows_the_config_of_each_file() {
    const MYSQL: &str = "CREATE TABLE `t` (\n    `a` int NOT NULL AUTO_INCREMENT,\n    PRIMARY KEY (`a`)\n) ENGINE = InnoDB;\n";
    const POSTGRES: &str = "SELECT a::text\nFROM t\nWHERE b ->> 'c' = 'd';\n";
    let repo = Repo::new(&[
        ("rasp.toml", "[sql]\ndialect = \"postgres\"\n"),
        ("db/a.sql", POSTGRES),
        ("old/rasp.toml", "[sql]\ndialect = \"mysql\"\n"),
        ("old/a.sql", MYSQL),
        ("old/below/a.sql", MYSQL),
        ("free/rasp.toml", "root = true\n"),
        ("free/a.sql", MYSQL),
    ]);
    for (dir, target) in [("", "."), ("db", ".."), ("old", "..")] {
        for args in [
            &["lint", target][..],
            &["fmt", "--check", target],
            &["check", target],
        ] {
            let run = repo.rasp(dir, args);
            let said = run.both();
            assert!(!said.contains("could not"), "{dir} {args:?}: {said}");
            assert!(!said.contains("old/"), "{dir} {args:?}: {said}");
        }
    }
    let stated = repo.rasp("", &["lint", "."]).stderr;
    assert!(stated.contains("mysql for 1 file"), "{stated}");
    std::fs::write(
        repo.root.join("old/rasp.toml"),
        "[sql]\ndialect = \"postgres\"\n",
    )
    .unwrap();
    let wrong = repo.rasp("", &["lint", "old"]).both().replace('\\', "/");
    let said = "could not lint old/a.sql: it could not be parsed as postgres SQL";
    assert!(wrong.contains(said), "{wrong}");
    let only = repo.rasp("", &["--config", "rasp.toml", "lint", "free"]);
    assert!(!only.both().contains("mysql for"), "{}", only.both());
}

#[test]
fn a_package_can_skip_the_buf_plugins_from_any_directory() {
    let config = "version: v2\nplugins:\n  - plugin: buf-plugin-shop\n";
    let proto = "syntax = \"proto3\";\n\npackage shop.v1;\n";
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("api/rasp.toml", "[lint.protobuf]\nskip_plugins = true\n"),
        ("api/buf.yaml", config),
        ("api/shop/v1/cart.proto", proto),
        ("web/buf.yaml", config),
        ("web/shop/v1/cart.proto", proto),
    ]);
    let lint = |dir: &str, path: &str| {
        repo.rasp_with(dir, &["lint", path], "", |command| {
            _ = command
                .env("RASP_NO_CACHE", "1")
                .env("PATH", "")
                .env_remove("RASP_BUF");
        })
        .both()
    };
    let everything = lint("", ".");
    assert!(
        everything.contains("in api/buf.yaml did not run, because `skip_plugins` is set"),
        "{everything}"
    );
    assert!(
        !everything.contains("in web/buf.yaml did not run, because `skip_plugins` is set"),
        "{everything}"
    );
    assert!(everything.contains("RASP_BUF"), "{everything}");
    for (dir, path) in [("", "api"), ("api", "."), ("api/shop", ".")] {
        let text = lint(dir, path);
        assert!(
            text.contains("because `skip_plugins` is set"),
            "{dir}: {text}"
        );
        assert!(!text.contains("RASP_BUF"), "{dir}: {text}");
    }
}

#[test]
fn unchecked_site_links_follow_the_config_of_their_file() {
    let off = "[rules]\n\"links/broken\" = \"off\"\n\"links/missing-file\" = \"off\"\n\"links/missing-fragment\" = \"off\"\n";
    let page = "# Start\n\n[Prices](/prices)\n";
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("docs/start.md", page),
        ("notes/rasp.toml", off),
        ("notes/start.md", page),
    ]);
    let text = repo.rasp("", &["lint", "."]).both();
    assert!(
        text.contains("1 link starts at the root of a website, like the one at docs/start.md:3"),
        "{text}"
    );
    let text = repo.rasp("", &["lint", "notes"]).both();
    assert!(!text.contains("root of a website"), "{text}");
}

#[test]
fn python_in_markdown_on_stdin_follows_the_config_of_its_path() {
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("web/rasp.toml", "[fmt]\nsingle_quote = true\n"),
        ("web/a.md", ""),
        ("bad/rasp.toml", "nope = ["),
        (".prettierignore", "bad/skipped/\n"),
    ]);
    let block = |code: &str| format!("```python\n{code}\n```\n");
    let text = block("x  = \"a\"");
    for (dir, path, expected) in [
        ("", "web/a.md", "x = 'a'"),
        ("", "web/new.md", "x = 'a'"),
        ("", "web/../web/new.md", "x = 'a'"),
        ("", "missing/../new.md", "x = \"a\""),
        ("web", "../new.md", "x = \"a\""),
        ("", "bad/skipped/a.md", "x  = \"a\""),
    ] {
        let run = repo.rasp_with(dir, &["fmt", "--stdin-filepath", path], &text, |_| {});
        assert_eq!(run.stdout, block(expected), "{dir} {path} {}", run.stderr);
    }
    let run = repo.rasp_with("", &["fmt", "--stdin-filepath", "bad/a.md"], &text, |_| {});
    assert_eq!(run.code, Some(2), "{}", run.both());
}

#[test]
fn an_exclude_of_python_files_counts_from_the_folder_of_its_config() {
    let package = "[lint.python]\nselect = [\"F\"]\nextend-exclude = [\"old\", \".\", \"./\"]\n";
    let unused = "import os\n";
    let repo = Repo::new(&[
        ("rasp.toml", "[lint.python]\nextend-exclude = [\"top\"]\n"),
        ("old/pkg/rasp.toml", package),
        ("old/pkg/a.py", unused),
        ("old/pkg/old/b.py", unused),
        ("old/pkg/deep/old/c.py", unused),
    ]);
    for (dir, args) in [
        ("", &["lint"][..]),
        ("", &["lint", "old/pkg"]),
        ("", &["lint", "old/pkg/a.py"]),
        ("old/pkg", &["lint"]),
    ] {
        let run = repo.rasp(dir, args);
        let said = run.both();
        assert_eq!(run.code, Some(1), "{dir} {args:?}: {said}");
        assert!(said.contains("a.py"), "{dir} {args:?}: {said}");
        assert!(!said.contains("b.py"), "{dir} {args:?}: {said}");
        assert!(!said.contains("c.py"), "{dir} {args:?}: {said}");
    }
}

#[test]
fn the_python_files_of_a_root_true_package_follow_its_own_excludes() {
    let source = "import os\nx  = 'b'\n";
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "[files]\nexclude = [\"**/generated/**\", \"parked\"]\n",
        ),
        ("packages/web/rasp.toml", "root = true\n"),
        ("packages/web/generated/a.py", source),
        ("packages/api/generated/b.py", source),
        ("parked/rasp.toml", "root = true\n"),
        ("parked/c.py", source),
    ]);
    for (dir, target) in [("", "."), ("", "packages"), ("packages/web", ".")] {
        for args in [
            &["lint", target, "--output-format", "concise"][..],
            &["fmt", "--list-different", target],
        ] {
            let run = repo.rasp(dir, args);
            let said = run.both();
            assert_eq!(run.code, Some(1), "{dir} {args:?}: {said}");
            assert!(run.stdout.contains("a.py"), "{dir} {args:?}: {said}");
            assert!(!run.stdout.contains("b.py"), "{dir} {args:?}: {said}");
            assert!(!run.stdout.contains("c.py"), "{dir} {args:?}: {said}");
        }
    }
}

#[test]
fn a_broken_config_in_an_excluded_folder_is_not_read_from_a_folder_beside_it() {
    let repo = Repo::new(&[
        ("rasp.toml", "[files]\nexclude = [\"fixtures/**\"]\n"),
        ("fixtures/bad/rasp.toml", "bogus = 1\n"),
        ("fixtures/bad/a.ts", "export const a = 1;\n"),
        ("fixtures/bad/a.py", "x = 1\n"),
        ("web/rasp.toml", ""),
        ("web/b.ts", "export const b = 1;\n"),
    ]);
    for args in [
        &["check", "../fixtures/bad"][..],
        &["check", "../fixtures"],
        &["fmt", "--check", "../fixtures/bad"],
        &["check"],
    ] {
        let run = repo.rasp("web", args);
        assert!(!run.both().contains("bogus"), "{args:?}: {}", run.both());
        assert_eq!(run.code, Some(0), "{args:?}: {}", run.both());
    }
}

#[test]
fn a_cached_step_runs_again_when_a_config_it_reads_changes() {
    let task = "[tasks.chk]\nstep = \"check\"\ninputs = [\"**/*.js\"]\n";
    let (off, error) = (
        "[rules]\ndebug-leftovers = \"off\"\n",
        "[rules]\ndebug-leftovers = \"error\"\n",
    );
    let (nested, ignored) = ("pkg/rasp.toml", "pkg/rasp.toml\n");
    for (dir, changed, ignore, args) in [
        ("", nested, "", &["run", "chk"][..]),
        ("", nested, ignored, &["run", "chk"]),
        ("", nested, "", &["run", "chk", "--config", "my.toml"]),
        ("own", "rasp.toml", "", &["run", "chk"]),
    ] {
        let repo = Repo::new(&[
            ("rasp.toml", task),
            ("my.toml", task),
            (".gitignore", ignore),
            ("pkg/a.js", "debugger;\n"),
            ("own/rasp.toml", task),
            ("own/b.js", "debugger;\n"),
        ]);
        let write = |rules: &str| {
            let above = if changed == nested { "" } else { task };
            std::fs::write(repo.root.join(changed), format!("{above}{rules}")).unwrap();
        };
        write(off);
        let first = repo.rasp(dir, args);
        assert_eq!(first.code, Some(0), "{}", first.both());
        let second = repo.rasp(dir, args);
        assert!(second.both().contains("cached"), "{}", second.both());
        write(error);
        let third = repo.rasp(dir, args);
        assert_eq!(third.code, Some(1), "{dir} {changed}: {}", third.both());
    }
}

#[test]
fn a_cached_step_runs_again_when_a_file_above_it_that_it_follows_changes() {
    let task = "[tasks.chk]\nstep = \"check\"\ninputs = [\"**/*.js\"]\n";
    let (off, error) = (
        "[rules]\ndebug-leftovers = \"off\"\n",
        "[rules]\ndebug-leftovers = \"error\"\n",
    );
    for (changed, before, after, has_repository) in [
        ("rasp.toml", off, error, false),
        (".raspignore", "a.js\n", "\n", false),
        (".raspignore", "a.js\n", "\n", true),
        ("own/.raspignore", "a.js\n", "\n", true),
        ("own/pkg/.raspignore", "a.js\n", "\n", true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let own = if changed == "rasp.toml" { "" } else { error };
        write("own/rasp.toml", &format!("{task}{own}"));
        write("own/pkg/a.js", "debugger;\n");
        write(changed, before);
        if has_repository {
            std::fs::create_dir_all(root.join("own/.git")).unwrap();
        }
        let run = || {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["run", "chk"])
                .current_dir(root.join("own"))
                .env("RASP_CACHE_DIR", root.join("cache"))
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            let said = [output.stdout, output.stderr].concat();
            (
                output.status.code(),
                String::from_utf8_lossy(&said).into_owned(),
            )
        };
        let (code, said) = run();
        assert_eq!(code, Some(0), "{changed}: {said}");
        let (_, said) = run();
        assert!(said.contains("cached"), "{changed}: {said}");
        write(changed, after);
        let (code, said) = run();
        assert_eq!(code, Some(1), "{changed} {has_repository}: {said}");
    }
}
