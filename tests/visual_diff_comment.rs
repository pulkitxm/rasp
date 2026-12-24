#![cfg(unix)]

use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

const GH: &str = r#"#!/usr/bin/env bash
set -euo pipefail
method=GET
filter=.
while [ $# -gt 0 ]; do
  case "$1" in
    -X) method="$2"; shift ;;
    --jq) filter="$2"; shift ;;
    -F) cp "${2#body=@}" "$STATE/posted" ;;
    repos/*) url="$1" ;;
  esac
  shift
done
echo "$method $url" >> "$STATE/calls"
refusal="$STATE/refuse $method ${url##*/}"
if [ -e "$refusal" ]; then cat "$refusal" >&2; exit 1; fi
if [ "$method" = GET ]; then jq -r "$filter" "$STATE/comments"; fi
"#;

struct Github {
    dir: tempfile::TempDir,
}

impl Github {
    fn new(comments: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let gh = dir.path().join("gh");
        std::fs::write(&gh, GH).unwrap();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.path().join("comments"), comments).unwrap();
        Self { dir }
    }

    fn comment(&self, text: &str, only_update: bool) -> Output {
        let file = self.dir.path().join("text.md");
        std::fs::write(&file, text).unwrap();
        let path = std::env::var("PATH").unwrap();
        Command::new("bash")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/sticky-comment.sh"))
            .args(["7", "rasp visual diff"])
            .arg(&file)
            .env("PATH", format!("{}:{path}", self.dir.path().display()))
            .env("STATE", self.dir.path())
            .env("GITHUB_REPOSITORY", "owner/project")
            .env("ONLY_UPDATE", only_update.to_string())
            .output()
            .unwrap()
    }

    fn refuse_edit(&self, id: u32, status: u16) {
        let refusal = self.dir.path().join(format!("refuse PATCH {id}"));
        std::fs::write(refusal, format!("gh: refused (HTTP {status})\n")).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }
}

const LIST: &str = "GET repos/owner/project/issues/7/comments?per_page=100\n";
const CREATE: &str = "POST repos/owner/project/issues/7/comments\n";
const OTHERS: &str = r#"[
  {"id": 1, "user": {"type": "Bot"}, "body": "another report"},
  {"id": 2, "user": {"type": "User"}, "body": "<!-- rasp visual diff -->\nquoted"}
]"#;
const OWN: &str = r#"[
  {"id": 2, "user": {"type": "User"}, "body": "<!-- rasp visual diff -->\nquoted"},
  {"id": 3, "user": {"type": "Bot"}, "body": "<!-- rasp visual diff -->\nold"},
  {"id": 4, "user": {"type": "Bot"}, "body": "<!-- rasp visual diff -->\nolder"}
]"#;

#[test]
fn the_first_push_creates_the_comment() {
    let github = Github::new(OTHERS);
    let output = github.comment("2 of 6 screenshots differ from main.\n", false);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(github.read("calls"), format!("{LIST}{CREATE}"));
    assert_eq!(
        github.read("posted"),
        "<!-- rasp visual diff -->\n2 of 6 screenshots differ from main.\n"
    );
}

#[test]
fn a_later_push_edits_the_comment() {
    for only_update in [false, true] {
        let github = Github::new(OWN);
        let output = github.comment("new\n", only_update);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            github.read("calls"),
            format!("{LIST}PATCH repos/owner/project/issues/comments/3\n")
        );
        assert_eq!(github.read("posted"), "<!-- rasp visual diff -->\nnew\n");
    }
}

#[test]
fn a_comment_that_cannot_be_edited_is_posted_again() {
    let github = Github::new(OWN);
    github.refuse_edit(3, 403);
    github.refuse_edit(4, 404);
    let output = github.comment("new\n", true);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        github.read("calls"),
        format!(
            "{LIST}PATCH repos/owner/project/issues/comments/3\nPATCH repos/owner/project/issues/comments/4\n{CREATE}"
        )
    );
}

#[test]
fn a_comment_of_another_bot_does_not_add_one_on_every_push() {
    let github = Github::new(OWN);
    github.refuse_edit(3, 403);
    let output = github.comment("new\n", false);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        github.read("calls"),
        format!(
            "{LIST}PATCH repos/owner/project/issues/comments/3\nPATCH repos/owner/project/issues/comments/4\n"
        )
    );
}

#[test]
fn an_edit_that_fails_for_now_does_not_add_a_second_comment() {
    let github = Github::new(OWN);
    github.refuse_edit(3, 502);
    let output = github.comment("new\n", false);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(
        github.read("calls"),
        format!("{LIST}PATCH repos/owner/project/issues/comments/3\n")
    );
}

#[test]
fn a_pull_request_without_a_visual_change_gets_no_comment() {
    let github = Github::new(OTHERS);
    let output = github.comment("All 6 screenshots match main.\n", true);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(github.read("calls"), LIST);
}

#[test]
fn a_long_table_is_cut_at_a_whole_row() {
    let mut text = String::new();
    for row in 0..5000 {
        writeln!(text, "| /docs/é/{row}/ | webkit |").unwrap();
    }
    let github = Github::new("[]");
    let output = github.comment(&text, false);
    assert!(output.status.success(), "{output:?}");
    let posted = github.read("posted");
    assert!(posted.len() < 65_536, "{}", posted.len());
    let rows = posted
        .strip_prefix("<!-- rasp visual diff -->\n")
        .and_then(|rest| rest.strip_suffix("\n\nThe rest is in the job summary.\n"))
        .unwrap();
    assert!(
        rows.lines()
            .all(|row| row.starts_with("| /docs/é/") && row.ends_with("/ | webkit |")),
        "every row is whole"
    );
    assert!(rows.lines().count() > 1000);
}
