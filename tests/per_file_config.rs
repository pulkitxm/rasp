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
        let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(self.root.join(dir))
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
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
