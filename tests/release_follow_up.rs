#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

const GH: &str = r#"#!/usr/bin/env bash
set -euo pipefail
method=GET
while [ $# -gt 0 ]; do
  case "$1" in
    -X) method="$2"; shift ;;
    --jq) filter="$2"; shift ;;
    --input) cp "$2" "$STATE/request"; shift ;;
    repos/*) url="$1" ;;
  esac
  shift
done
echo "$method $url" >> "$STATE/calls"
if [ "$method" = GET ]; then jq -r "$filter" "$STATE/tree"; else echo https://commit; fi
"#;

const HELLO: &str = "b6fc4c620b67d95f953a5c1c1230aaab5db5a1b0";
const TREE: &str = "GET repos/owner/tap/git/trees/main?recursive=1\n";
const PUT: &str = "PUT repos/owner/tap/contents/Formula/rasp.rb\n";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn commit_file(dir: &Path, tree: &str, text: &str) -> Output {
    let gh = dir.join("gh");
    std::fs::write(&gh, GH).unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(dir.join("tree"), tree).unwrap();
    std::fs::write(dir.join("rasp.rb"), text).unwrap();
    Command::new(root().join("scripts/commit-file.sh"))
        .args(["owner/tap", "main", "Formula/rasp.rb"])
        .arg(dir.join("rasp.rb"))
        .arg("Update the \"Rasp\" formula")
        .env(
            "PATH",
            format!("{}:{}", dir.display(), std::env::var("PATH").unwrap()),
        )
        .env("STATE", dir)
        .env("GITHUB_STEP_SUMMARY", dir.join("summary"))
        .output()
        .unwrap()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn a_new_file_is_committed_without_a_previous_version() {
    let dir = tempfile::tempdir().unwrap();
    let output = commit_file(
        dir.path(),
        r#"{"tree": [{"path": "README.md", "sha": "1"}]}"#,
        "hello",
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(&dir.path().join("calls")), format!("{TREE}{PUT}"));
    let request: serde_json::Value =
        serde_json::from_str(&read(&dir.path().join("request"))).unwrap();
    assert_eq!(
        request,
        serde_json::json!({
            "message": "Update the \"Rasp\" formula",
            "branch": "main",
            "content": "aGVsbG8=",
        })
    );
}

#[test]
fn a_changed_file_names_the_version_it_replaces() {
    let dir = tempfile::tempdir().unwrap();
    let tree = r#"{"tree": [{"path": "Formula/rasp.rb", "sha": "0ld"}, {"path": "x/Formula/rasp.rb", "sha": "1"}]}"#;
    let output = commit_file(dir.path(), tree, "hello");
    assert!(output.status.success(), "{output:?}");
    let request: serde_json::Value =
        serde_json::from_str(&read(&dir.path().join("request"))).unwrap();
    assert_eq!(request["sha"], "0ld");
    assert!(read(&dir.path().join("summary")).contains("https://commit"));
}

#[test]
fn a_current_file_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let tree = format!(r#"{{"tree": [{{"path": "Formula/rasp.rb", "sha": "{HELLO}"}}]}}"#);
    let output = commit_file(dir.path(), &tree, "hello");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(&dir.path().join("calls")), TREE);
    assert!(read(&dir.path().join("summary")).contains("already current"));
}

#[test]
fn an_empty_file_is_never_committed() {
    let dir = tempfile::tempdir().unwrap();
    let output = commit_file(dir.path(), r#"{"tree": []}"#, "");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(read(&dir.path().join("calls")), "");
}

const CI: &str = ".github/workflows/ci.yml";
const REUSABLE: &str = ".github/workflows/rasp.yml";

fn pin(dir: &Path, tag: &str) -> Output {
    Command::new(root().join("scripts/pin-release.sh"))
        .arg(tag)
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn the_pin_moves_every_place_that_names_the_release() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
    for file in [CI, REUSABLE] {
        _ = std::fs::copy(root().join(file), dir.path().join(file)).unwrap();
    }
    let output = pin(dir.path(), "v98.7.65");
    assert!(output.status.success(), "{output:?}");
    let changed = |file: &str| -> Vec<String> {
        let (before, after) = (read(&root().join(file)), read(&dir.path().join(file)));
        assert_eq!(before.lines().count(), after.lines().count());
        before
            .lines()
            .zip(after.lines())
            .filter(|(before, after)| before != after)
            .map(|(_, after)| after.trim().to_owned())
            .collect()
    };
    assert_eq!(
        changed(CI),
        ["version: v98.7.65", "test \"$INSTALLED\" = 98.7.65"]
    );
    assert_eq!(changed(REUSABLE), ["- uses: pulkitxm/rasp@v98.7.65"]);
}

#[test]
fn the_pin_stops_when_a_line_is_missing_or_the_tag_is_no_version() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
    std::fs::write(dir.path().join(CI), "jobs: {}\n").unwrap();
    std::fs::write(dir.path().join(REUSABLE), "jobs: {}\n").unwrap();
    let output = pin(dir.path(), "v98.7.65");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(read(&dir.path().join(CI)), "jobs: {}\n");
    assert_eq!(pin(dir.path(), "main").status.code(), Some(2));
}

const PULLS: &str = r#"#!/usr/bin/env bash
set -euo pipefail
args="$*"
method=GET
filter=.
while [ $# -gt 0 ]; do
  case "$1" in
    -X) method="$2"; shift ;;
    --jq) filter="$2"; shift ;;
  esac
  shift
done
case "$args" in
  "pr create "*)
    echo "pr create" >> "$STATE/calls"
    if [ -e "$STATE/refuse" ]; then echo "pull request create failed" >&2; exit 1; fi
    echo https://pull/new ;;
  "pr list "*) jq -r "$filter" "$STATE/pulls" ;;
  *git/ref/heads*) exit 1 ;;
  *git/trees*) ;;
  *) echo "$method" >> "$STATE/calls"; echo https://commit ;;
esac
"#;

fn open_the_pin_pull_request(state: &Path, pulls: &str) -> Output {
    let workflow: serde_yaml_ng::Value = serde_yaml_ng::from_str(&read(
        &root().join(".github/workflows/release-follow-up.yml"),
    ))
    .unwrap();
    let step = workflow["jobs"]["pin"]["steps"]
        .as_sequence()
        .unwrap()
        .iter()
        .find(|step| step["name"] == "Open the pull request")
        .unwrap();
    assert!(step.get("shell").is_none(), "run it with that shell here");

    let repo = state.join("repo");
    std::fs::create_dir_all(repo.join(".github/workflows")).unwrap();
    std::fs::create_dir_all(repo.join("scripts")).unwrap();
    for file in [
        CI,
        REUSABLE,
        "scripts/commit-file.sh",
        "scripts/pin-release.sh",
    ] {
        _ = std::fs::copy(root().join(file), repo.join(file)).unwrap();
    }
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &[
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@b.c",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "a",
        ],
    ] {
        let status = Command::new("git").args(args).current_dir(&repo).status();
        assert!(status.unwrap().success(), "{args:?}");
    }
    let gh = state.join("gh");
    std::fs::write(&gh, PULLS).unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(state.join("pulls"), pulls).unwrap();
    Command::new("bash")
        .args(["-e", "-c", step["run"].as_str().unwrap()])
        .current_dir(&repo)
        .env(
            "PATH",
            format!("{}:{}", state.display(), std::env::var("PATH").unwrap()),
        )
        .env("STATE", state)
        .env("TAG", "v98.7.65")
        .env("GITHUB_REPOSITORY", "owner/rasp")
        .env("GITHUB_STEP_SUMMARY", state.join("summary"))
        .output()
        .unwrap()
}

#[test]
fn the_pin_pull_request_is_opened_from_a_new_branch() {
    let dir = tempfile::tempdir().unwrap();
    let fork = r#"[{"url": "https://pull/fork", "isCrossRepository": true}]"#;
    let output = open_the_pin_pull_request(dir.path(), fork);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        read(&dir.path().join("calls")),
        "POST\nPUT\nPUT\npr create\n"
    );
    assert!(read(&dir.path().join("summary")).ends_with("https://pull/new\n"));
}

#[test]
fn a_pin_pull_request_that_cannot_be_opened_fails_the_step() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("refuse"), "").unwrap();
    let output = open_the_pin_pull_request(dir.path(), "[]");
    assert!(!output.status.success(), "{output:?}");
}

#[test]
fn a_second_run_leaves_the_branch_of_an_open_pin_pull_request_alone() {
    let dir = tempfile::tempdir().unwrap();
    let open = r#"[{"url": "https://pull/1", "isCrossRepository": false}]"#;
    let output = open_the_pin_pull_request(dir.path(), open);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(&dir.path().join("calls")), "");
    assert!(read(&dir.path().join("summary")).contains("https://pull/1"));
}
