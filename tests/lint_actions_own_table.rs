use std::path::PathBuf;
use std::process::Command;

const RASP: &str = env!("CARGO_BIN_EXE_rasp");

const WORKFLOW: &str = "on: push\njobs:\n  ship:\n    runs-on: big-linux\n    steps:\n      - run: echo '${{ vars.REGION }}'\n      - run: echo '${{ vars.COLOR }}'\n      - run: echo '${{ nothing.at.all }}'\n";

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(status.success());
        let project = Self { _dir: dir, root };
        project.write(".github/workflows/ship.yml", WORKFLOW);
        for (path, text) in files {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(RASP)
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    fn found(&self) -> (Vec<u64>, String, String) {
        let (_, out, err) = self.run(&["lint", "--format", "json"]);
        let report: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|error| panic!("{error}: {out}{err}"));
        let found = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| {
                let rule = item["rule"].as_str().unwrap();
                rule.starts_with("actionlint/") && rule != "actionlint/shellcheck"
            })
            .map(|item| item["line"].as_u64().unwrap())
            .collect();
        (found, out, err)
    }
}

#[test]
fn runner_labels_variables_and_ignored_messages_go_in_the_table() {
    for (table, lines) in [
        ("", &[4, 8][..]),
        ("runner_labels = [\"big-*\"]", &[8]),
        (
            "runner_labels = [\"big-linux\"]\nconfig_variables = [\"region\"]",
            &[7, 8],
        ),
        ("config_variables = []", &[4, 6, 7, 8]),
        (
            "ignore = { \".github/workflows/*.yml\" = [\"^undefined variable\"] }",
            &[4],
        ),
        (
            "ignore = { \".github/workflows/other.yml\" = [\".*\"] }",
            &[4, 8],
        ),
    ] {
        let shop = Project::new(&[("rasp.toml", &format!("[lint.actions]\n{table}\n"))]);
        let (found, out, _) = shop.found();
        assert_eq!(found, lines, "{table}: {out}");
        assert!(!out.contains("actionlint.yaml"), "{table}: {out}");
    }
}

#[test]
fn the_table_counts_in_a_folder_without_a_repository() {
    let shop = Project::new(&[(
        "rasp.toml",
        "[lint.actions]\nrunner_labels = [\"big-linux\"]\nconfig_variables = [\"region\"]\n",
    )]);
    std::fs::remove_dir_all(shop.root.join(".git")).unwrap();
    let (found, out, _) = shop.found();
    assert_eq!(found, [7, 8], "{out}");
}

#[test]
fn the_table_wins_over_actionlint_yaml() {
    let old = "self-hosted-runner:\n  labels: [big-linux]\n";
    let shop = Project::new(&[(".github/actionlint.yaml", old)]);
    assert_eq!(shop.found().0, [8]);
    shop.write(
        "rasp.toml",
        "[lint.actions]\nconfig_variables = [\"REGION\", \"COLOR\"]\n",
    );
    let (found, _, err) = shop.found();
    assert_eq!(found, [4, 8]);
    assert_eq!(
        err.matches(
            ".github/actionlint.yaml is no longer read, because rasp.toml has a [lint.actions] table"
        )
        .count(),
        1,
        "{err}"
    );
}

#[test]
fn a_mistake_in_the_table_is_named() {
    for (table, error) in [
        ("labels = []", "unknown field `labels`"),
        (
            "ignore = { \"*.yml\" = [\"(\"] }",
            "invalid regular expression \"(\"",
        ),
        ("ignore = { \"[\" = [\"a\"] }", "invalid glob pattern \"[\""),
    ] {
        let shop = Project::new(&[("rasp.toml", &format!("[lint.actions]\n{table}\n"))]);
        let (code, _, err) = shop.run(&["lint"]);
        assert_eq!(code, Some(2), "{table}: {err}");
        assert!(err.contains(error), "{table}: {err}");
    }
}

#[test]
fn actionlint_yaml_moves_into_rasp_toml() {
    let shop = Project::new(&[(
        ".github/actionlint.yaml",
        "self-hosted-runner:\n  labels:\n    - big-linux\nconfig-variables:\n  - REGION\npaths:\n  .github/workflows/**/*.yml:\n    ignore:\n      - undefined variable .+\n",
    )]);
    assert_eq!(shop.found().0, [7]);
    let (code, out, err) = shop.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        out.contains("finds the same before and after [lint.actions]: 1 finding"),
        "{out}{err}"
    );
    assert!(!shop.root.join(".github/actionlint.yaml").exists());
    assert_eq!(shop.found().0, [7]);
    assert_eq!(
        std::fs::read_to_string(shop.root.join("rasp.toml")).unwrap(),
        "[lint.actions]\nconfig_variables = [\"REGION\"]\nrunner_labels = [\"big-linux\"]\n\n[lint.actions.ignore]\n\".github/workflows/**/*.yml\" = [\"undefined variable .+\"]\n"
    );
}

#[test]
fn a_changed_label_counts_where_shellcheck_is_off() {
    let off = "[rules]\n\"actionlint/shellcheck\" = \"off\"\n\n[lint.actions]\n";
    let shop = Project::new(&[("rasp.toml", off)]);
    let (found, out, _) = shop.found();
    assert_eq!(found, [4, 8], "{out}");
    let label = format!("{off}runner_labels = [\"big-linux\"]\n");
    shop.write("rasp.toml", &label);
    let (found, out, _) = shop.found();
    assert_eq!(found, [8], "{out}");
}

#[test]
fn a_setting_of_actionlint_that_is_no_list_keeps_the_file() {
    let shop = Project::new(&[(
        ".github/actionlint.yaml",
        "self-hosted-runner:\n  labels: big-linux\n",
    )]);
    let (code, out, err) = shop.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        out.contains("not imported self-hosted-runner.labels"),
        "{out}"
    );
    assert!(shop.root.join(".github/actionlint.yaml").exists(), "{out}");
}
