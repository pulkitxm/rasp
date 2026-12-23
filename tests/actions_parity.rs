use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn official(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{env} must point at the official {name} binary in CI"
    );
    None
}

const FILES: &[(&str, &str)] = &[
    (
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  build:\n    runs-on: ubuntu-nightly\n    steps:\n      - uses: actions/checkout@v4\n      - run: echo ${{ github.event.issue.title }} $FOO\n      - run: echo ${{ matrix.missing }}\n",
    ),
    (
        ".github/workflows/release.yaml",
        "on:\n  push:\n    tags: ['v*']\njobs:\n  publish:\n    needs: build\n    runs-on: ubuntu-latest\n    timeout-minutes: abc\n    steps:\n      - uses: actions/setup-node\n      - run: |\n          cd dist\n          ls $HOME/*\n",
    ),
];

type Key = (String, u64, u64, String);

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in FILES {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn actionlint_findings(
    actionlint: &Path,
    shellcheck: &Path,
    root: &Path,
    files: &[String],
) -> BTreeSet<Key> {
    let output = Command::new(actionlint)
        .arg("-format={{json .}}")
        .arg("-pyflakes=")
        .arg(format!("-shellcheck={}", shellcheck.display()))
        .args(files)
        .current_dir(root)
        .output()
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "actionlint printed invalid JSON ({e}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["filepath"].as_str().unwrap().replace('\\', "/"),
                f["line"].as_u64().unwrap(),
                f["column"].as_u64().unwrap(),
                format!("actionlint/{}", f["kind"].as_str().unwrap()),
            )
        })
        .collect()
}

fn inline_files() -> Vec<String> {
    FILES.iter().map(|(rel, _)| (*rel).to_owned()).collect()
}

fn rasp_findings(root: &Path) -> BTreeSet<Key> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env_remove("RASP_SHELLCHECK")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    assert!(
        output.status.code().is_some_and(|code| code < 2),
        "rasp lint failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["rule"].as_str().unwrap().starts_with("actionlint/"))
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn lint_matches_actionlint() {
    let (Some(actionlint), Some(shellcheck)) = (
        official("RASP_PARITY_ACTIONLINT", "actionlint"),
        official("RASP_PARITY_SHELLCHECK", "shellcheck"),
    ) else {
        return;
    };
    let (_dir, root) = project();
    let want = actionlint_findings(&actionlint, &shellcheck, &root, &inline_files());
    assert!(
        want.iter().any(|k| k.3 == "actionlint/shellcheck"),
        "the corpus triggers shellcheck through actionlint"
    );
    assert!(want.len() > 4, "the corpus triggers actionlint");
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn lint_respects_actionlint_config_and_rasp_rules() {
    let (Some(actionlint), Some(shellcheck)) = (
        official("RASP_PARITY_ACTIONLINT", "actionlint"),
        official("RASP_PARITY_SHELLCHECK", "shellcheck"),
    ) else {
        return;
    };
    let (_dir, root) = project();
    std::fs::write(
        root.join(".github/actionlint.yaml"),
        "self-hosted-runner:\n  labels:\n    - ubuntu-nightly\n",
    )
    .unwrap();
    let want = actionlint_findings(&actionlint, &shellcheck, &root, &inline_files());
    assert!(
        want.iter().all(|k| k.3 != "actionlint/runner-label"),
        "config applies"
    );
    assert_eq!(rasp_findings(&root), want);
    std::fs::write(
        root.join("rasp.toml"),
        "[rules]\n\"actionlint/expression\" = \"off\"\n",
    )
    .unwrap();
    let filtered: BTreeSet<Key> = want
        .into_iter()
        .filter(|k| k.3 != "actionlint/expression")
        .collect();
    assert_eq!(rasp_findings(&root), filtered);
}

#[test]
fn a_shared_local_action_is_reported_in_every_workflow_that_uses_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    let action = root.join(".github/actions/build/action.yml");
    std::fs::create_dir_all(action.parent().unwrap()).unwrap();
    std::fs::write(
        action,
        "name: Build\nruns:\n  using: composite\n  steps:\n    - run: echo hi\n      shell: bash\n",
    )
    .unwrap();
    let workflows = root.join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    let names: BTreeSet<String> = (1..=16)
        .map(|n| format!(".github/workflows/w{n}.yml"))
        .collect();
    for name in &names {
        std::fs::write(
            root.join(name),
            "on: push\njobs:\n  build:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: ./.github/actions/build\n",
        )
        .unwrap();
    }
    let reported: BTreeSet<String> = rasp_findings(&root)
        .into_iter()
        .filter(|key| key.3 == "actionlint/action")
        .map(|key| key.0)
        .collect();
    assert_eq!(reported, names);
}

const REFERENCE_RUNS: usize = 60;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            _ = std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn workflows(root: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(root.join(".github/workflows"))
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| !entry.file_type().unwrap().is_dir())
        .map(|entry| {
            format!(
                ".github/workflows/{}",
                entry.file_name().into_string().unwrap()
            )
        })
        .collect();
    files.sort();
    files
}

fn check_project(name: &str, actionlint: &Path, shellcheck: &Path) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/actions")
            .join(name),
        &root,
    );
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(status.success());
    let ours = rasp_findings(&root);
    let own = |file: &String| -> BTreeSet<Key> {
        ours.iter()
            .filter(|key| key.0 == *file && key.3 != "actionlint/pyflakes")
            .cloned()
            .collect()
    };
    let files = workflows(&root);
    std::thread::scope(|scope| {
        for batch in files.chunks(files.len().div_ceil(4).max(1)) {
            let (own, root) = (&own, &root);
            drop(scope.spawn(move || {
                for file in batch {
                    let want = own(file);
                    let same = (0..REFERENCE_RUNS).any(|_| {
                        actionlint_findings(
                            actionlint,
                            shellcheck,
                            root,
                            std::slice::from_ref(file),
                        ) == want
                    });
                    assert!(
                        same,
                        "{name}/{file}: rasp {want:#?}, actionlint {:#?}",
                        actionlint_findings(
                            actionlint,
                            shellcheck,
                            root,
                            std::slice::from_ref(file)
                        )
                    );
                }
            }));
        }
    });
    ours.len()
}

#[test]
fn lint_matches_actionlint_on_its_own_test_workflows() {
    let (Some(actionlint), Some(shellcheck)) = (
        official("RASP_PARITY_ACTIONLINT", "actionlint"),
        official("RASP_PARITY_SHELLCHECK", "shellcheck"),
    ) else {
        return;
    };
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/actions");
    let mut found = 0;
    for entry in std::fs::read_dir(fixtures).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            let name = entry.file_name().into_string().unwrap();
            found += check_project(&name, &actionlint, &shellcheck);
        }
    }
    assert!(found > 600, "the fixtures trigger {found} findings");
}

#[test]
fn problems_of_a_local_action_are_reported_where_a_workflow_first_uses_it() {
    if official("RASP_PARITY_SHELLCHECK", "shellcheck").is_none() {
        return;
    }
    let (_dir, root) = project();
    let write = |rel: &str, text: &str| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        ".github/actions/plan/action.yml",
        "name: Plan\ninputs:\n  to:\n    description: Where\n    required: true\nruns:\n  using: composite\n  steps:\n    - run: ls\n      shell: bash\n",
    );
    write(".github/workflows/called.yml", "on: [workflow_call\n");
    let jobs: Vec<String> = ["a", "b", "c", "d", "e", "f"]
        .map(|job| {
            format!(
                "  {job}:\n    runs-on: ubuntu-latest\n    steps:\n      # - uses: ./.github/actions/plan\n      - name: Plan\n        uses: ./.github/actions/plan\n        with:\n          to: x\n  call-{job}:\n    uses: ./.github/workflows/called.yml\n"
            )
        })
        .to_vec();
    let text = format!(
        "on: push\njobs:\n{}  last:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: ./.github/actions/plan\n",
        jobs.concat()
    );
    write(".github/workflows/local.yml", &text);
    for _ in 0..6 {
        let found: Vec<(u64, u64, String)> = rasp_findings(&root)
            .into_iter()
            .filter(|(path, ..)| path == ".github/workflows/local.yml")
            .map(|(_, line, column, rule)| (line, column, rule))
            .collect();
        assert_eq!(
            found,
            [
                (8, 15, "actionlint/action".to_owned()),
                (12, 11, "actionlint/workflow-call".to_owned()),
                (66, 15, "actionlint/action".to_owned()),
            ]
        );
    }
}
