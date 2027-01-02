#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

const FAKE: &str = r#"#!/bin/sh
while IFS= read -r line; do
  echo run >> "$0.log"
  cat "$0.$(wc -l < "$0.log" | tr -d ' ')" 2>/dev/null || cat "$0.json"
done
"#;

fn page(change: impl FnOnce(&mut Value)) -> Value {
    let mut report = json!({
        "finalDisplayedUrl": "http://a.test/",
        "categories": {
            "performance": { "score": 1, "auditRefs": [
                { "id": "speed-index", "weight": 10, "group": "metrics" },
                { "id": "unsized-images", "weight": 0, "group": "diagnostics" },
                { "id": "interactive", "weight": 0, "group": "hidden" },
                { "id": "total-byte-weight", "weight": 0, "group": "diagnostics" },
                { "id": "dom-size-insight", "weight": 0, "group": "insights" }
            ] },
            "accessibility": { "score": 1 },
            "best-practices": { "score": 1 },
            "seo": { "score": 1 }
        },
        "audits": {
            "speed-index": { "score": 1, "scoreDisplayMode": "numeric", "numericValue": 900 },
            "unsized-images": {
                "title": "Image elements do not have width and height",
                "description": "Set them. [Learn how](https://a.test/how).",
                "score": 0.5, "scoreDisplayMode": "metricSavings",
                "details": { "type": "table", "items": [
                    { "node": { "type": "node", "selector": "body > img", "snippet": "<img src=\"/a.png\">" } }
                ] }
            },
            "interactive": { "title": "Hidden", "score": 0.1, "scoreDisplayMode": "numeric" },
            "total-byte-weight": { "title": "Passes", "score": 0.9, "scoreDisplayMode": "metricSavings" },
            "dom-size-insight": { "title": "Only tells", "score": 0, "scoreDisplayMode": "informative" }
        }
    });
    change(&mut report);
    json!({ "report": report })
}

struct Told {
    code: Option<i32>,
    shown: String,
    report: Value,
    pages: String,
    runs: usize,
}

fn audited(always: &Value, first: Option<&Value>, args: &[&str]) -> Told {
    let dir = project(always, first.as_slice());
    audit(dir.path(), args)
}

fn project(always: &Value, first: &[&Value]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |path: &str, text: &str| {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    };
    write("site/.git/HEAD", "");
    for name in ["a", "b"] {
        write(
            &format!("site/dist/{name}/index.html"),
            "<!doctype html><html lang=\"en\"><head><title>x</title></head><body>x</body></html>\n",
        );
    }
    write("chrome", "");
    write("fake", FAKE);
    write("fake.json", &format!("{always}\n"));
    for (at, report) in first.iter().enumerate() {
        write(&format!("fake.{}", at + 1), &format!("{report}\n"));
    }
    std::fs::set_permissions(root.join("fake"), std::fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

fn audit(root: &Path, args: &[&str]) -> Told {
    let fake = root.join("fake");
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    for name in ["GITHUB_ACTIONS", "GITHUB_STEP_SUMMARY", "RASP_CACHE_DIR"] {
        _ = command.env_remove(name);
    }
    let output = command
        .args(["audit", "web", "dist", "--no-static", "--runs", "1"])
        .args(["--form-factor", "mobile", "--report-dir", "out"])
        .args(["--jobs", "1", "--chrome"])
        .arg(root.join("chrome"))
        .args(args)
        .current_dir(root.join("site"))
        .env("NO_COLOR", "1")
        .env("RASP_LIGHTHOUSE", &fake)
        .output()
        .unwrap();
    let read = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
    let told = String::from_utf8_lossy(&output.stderr);
    let report = read(&root.join("site/out/report.json"));
    Told {
        code: output.status.code(),
        shown: String::from_utf8_lossy(&output.stdout).into_owned(),
        report: serde_json::from_str(&report).unwrap_or_else(|error| panic!("{error}: {told}")),
        pages: read(&root.join("site/out/report.md")) + &read(&root.join("site/out/report.html")),
        runs: read(&root.join("fake.log")).lines().count(),
    }
}

#[test]
fn a_warning_of_lighthouse_is_told_once_for_all_pages() {
    let slow = "The page loaded too slowly to finish within the time limit.";
    let told = audited(
        &page(|report| {
            report["runWarnings"] = json!([
                slow,
                "The page may not be loading as expected because your test URL (http://a.test/) was redirected to http://a.test/b."
            ]);
        }),
        None,
        &[],
    );
    assert_eq!(told.code, Some(0), "{}", told.shown);
    let note = format!("Lighthouse warned on 2 pages, such as /a/: {slow}");
    assert_eq!(told.report["notes"], json!([note]), "{}", told.shown);
    assert!(told.shown.contains(&note), "{}", told.shown);
    for heading in ["### Notes", "<h2>Notes</h2>"] {
        assert!(told.pages.contains(heading), "{heading}: {}", told.pages);
    }
}

fn without_speed(said: &str) -> Value {
    page(|report| {
        report["categories"]["performance"]["score"] = Value::Null;
        report["audits"]["speed-index"] = json!({
            "score": null, "scoreDisplayMode": "error", "errorMessage": said
        });
    })
}

#[test]
fn a_page_without_a_score_is_not_remembered() {
    let broken = without_speed("no frames were drawn");
    let dir = project(&page(|_| ()), &[&broken, &broken]);
    let told = audit(dir.path(), &["--page", "/a/"]);
    assert_eq!((told.code, told.runs), (Some(1), 2), "{}", told.shown);
    for _ in 0..2 {
        let told = audit(dir.path(), &["--page", "/a/"]);
        assert_eq!((told.code, told.runs), (Some(0), 3), "{}", told.shown);
    }
}

#[test]
fn a_page_without_a_score_is_measured_again_and_then_fails_with_the_reason() {
    let broken = without_speed("no frames were drawn");
    let told = audited(&broken, None, &["--page", "/a/"]);
    assert_eq!((told.code, told.runs), (Some(1), 2), "{}", told.shown);
    assert_eq!(
        told.report["failed"][0]["message"],
        "Lighthouse gave no performance score, because the audit speed-index broke: no frames were drawn"
    );
    let empty = without_speed("The page did not paint any content. Keep the window open. (NO_FCP)");
    let told = audited(&empty, None, &["--page", "/a/"]);
    assert_eq!(
        told.report["failed"][0]["message"],
        "Lighthouse gave no performance score, because the page itself painted nothing, and what a frame in it shows does not count"
    );
    let told = audited(&page(|_| ()), Some(&broken), &["--page", "/a/"]);
    assert_eq!((told.code, told.runs), (Some(0), 2), "{}", told.shown);
}

#[test]
fn what_fails_without_costing_points_is_named() {
    let told = audited(&page(|_| ()), None, &[]);
    assert_eq!(told.code, Some(0), "{}", told.shown);
    let minor = told.report["minor"].as_array().unwrap();
    assert_eq!(minor.len(), 1, "{minor:?}");
    assert_eq!(minor[0]["audit"], "unsized-images", "{minor:?}");
    assert_eq!(minor[0]["fix"], "Set them.", "{minor:?}");
    assert_eq!(minor[0]["pages"], json!(["/a/", "/b/"]), "{minor:?}");
    assert_eq!(
        minor[0]["causes"][0]["element"], "<img src=\"/a.png\">",
        "{minor:?}"
    );
    assert_eq!(told.report["problems"], json!([]), "{}", told.shown);
    assert!(
        told.shown
            .contains("Image elements do not have width and height 2 of 2 pages"),
        "{}",
        told.shown
    );
}
