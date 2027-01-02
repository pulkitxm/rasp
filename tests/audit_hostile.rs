#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

const RUNTIME: &str = include_str!("../src/audit/runtime.rs");

const CHROME: &str = r#"#!/bin/sh
for arg in "$@"; do
  case "$arg" in --version) exit ;; --user-data-dir=*) printf '1\n/x\n' > "${arg#*=}/DevToolsActivePort" ;; esac
done
exec sleep 600
"#;

const PUPPETEER: &str = r#"
const { EventEmitter } = require("node:events");
const ANSWERS = { HOW };
const newPage = async () => {
  const sessions = [];
  return {
    on() {},
    sessions,
    createCDPSession: async () => {
      const session = new EventEmitter();
      session.send = async (method) => ANSWERS[method]?.(session) ?? {};
      sessions.push(session);
      return session;
    },
  };
};
const context = { newPage, close: async () => {} };
exports.connect = async () => ({ createBrowserContext: async () => context });
"#;

const LIGHTHOUSE: &str = r#"
const { appendFileSync } = require("node:fs");
const { join } = require("node:path");
const never = new Promise(() => {});
module.exports = async (url, flags, config, page) => {
  if (flags.pauseAfterLoadMs === 0) return { lhr: {} };
  appendFileSync(join(__dirname, "../../../log"), `${url}\n`);
  const failed = (code) => ({
    lhr: { requestedUrl: url, runtimeError: { code, message: "no reason" } },
  });
  const moves = (to) =>
    page.sessions[0].emit("Page.frameNavigated", { frame: { url: to } });
  return await (WHAT);
};
"#;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn module(home: &Path, name: &str, main: &str) {
    let folder = home.join("node_modules").join(name);
    write(
        &folder.join("package.json"),
        &format!("{{\"name\":\"{name}\",\"main\":\"core/index.js\"}}"),
    );
    write(&folder.join("core/index.js"), main);
}

fn audited(lighthouse: &str, chrome: &str, args: &[&str]) -> (String, usize) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_, version) = RUNTIME.split_once("LIGHTHOUSE_VERSION: &str = \"").unwrap();
    let (version, _) = version.split_once('"').unwrap();
    let home = root.join("cache").join(format!("lighthouse-{version}"));
    write(&home.join("package.json"), "{}");
    write(&home.join(".rasp-verified"), "");
    module(&home, "lighthouse", &LIGHTHOUSE.replace("WHAT", lighthouse));
    module(&home, "puppeteer-core", &PUPPETEER.replace("HOW", chrome));
    module(
        &home,
        "chrome-launcher",
        "exports.Launcher = class { static defaultFlags() { return []; } };",
    );
    write(
        &home.join("node_modules/lighthouse/core/gather/fetcher.js"),
        "exports.Fetcher = class {};",
    );
    std::fs::create_dir_all(root.join("site/.git")).unwrap();
    write(
        &root.join("site/dist/index.html"),
        "<!doctype html><html lang=\"en\"><head><title>x</title></head><body>x</body></html>\n",
    );
    let program = root.join("chrome");
    write(&program, CHROME);
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    for name in ["GITHUB_ACTIONS", "RASP_LIGHTHOUSE", "RASP_CACHE_DIR"] {
        _ = command.env_remove(name);
    }
    let output = command
        .args(["audit", "web", "dist", "--no-static", "--runs", "1"])
        .args(["--form-factor", "mobile", "--format", "json", "--chrome"])
        .arg(&program)
        .args(args)
        .current_dir(root.join("site"))
        .env("RASP_AUDIT_CACHE", root.join("cache"))
        .output()
        .unwrap();
    let told = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{told}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{report}");
    let log = std::fs::read_to_string(home.join("log")).unwrap_or_default();
    (
        failed[0]["message"].as_str().unwrap().to_owned(),
        log.lines().count(),
    )
}

#[test]
fn a_page_that_cannot_be_opened_says_why() {
    for (code, answer, reason, runs) in [
        (
            "NO_FCP",
            "errorText: 'net::ERR_TOO_MANY_REDIRECTS'",
            "it redirects again and again and never ends on a page",
            1,
        ),
        (
            "FAILED_DOCUMENT_REQUEST",
            "errorText: 'net::ERR_ABORTED', isDownload: true",
            "the server sends it as a download and not as a page",
            1,
        ),
        (
            "CHROME_INTERSTITIAL_ERROR",
            "errorText: 'net::ERR_EMPTY_RESPONSE'",
            "the server closed the connection without an answer",
            2,
        ),
        ("NO_FCP", "", "it did not paint anything", 2),
    ] {
        let (message, measured) = audited(
            &format!("failed('{code}')"),
            &format!("'Page.navigate': () => ({{ {answer} }})"),
            &[],
        );
        assert!(message.contains(reason), "{code}: {message}");
        assert_eq!(measured, runs, "{code}: {message}");
    }
}

#[test]
fn a_time_limit_of_months_does_not_end_at_once() {
    let (message, _) = audited(
        "new Promise((done) => setTimeout(() => done(failed('NO_FCP')), 50))",
        "",
        &["--timeout", "9999999"],
    );
    assert!(message.contains("it did not paint anything"), "{message}");
}

#[test]
fn a_page_that_loads_itself_again_and_again_is_stopped_at_once() {
    let (message, measured) = audited(
        "Array.from({ length: 21 }, () => moves('http://a.test/again')), never",
        "",
        &[],
    );
    assert!(
        message.contains("the page does not stay, it loaded 20 times in")
            && message.ends_with("and then http://a.test/again"),
        "{message}"
    );
    assert_eq!(measured, 1, "{message}");
}

#[test]
fn a_page_that_is_never_finished_says_what_it_was_doing() {
    for (state, reason, runs) in [
        (
            "() => new Promise(() => {})",
            "it timed out after 1s, because a script of the page never stops",
            1,
        ),
        (
            "() => ({ result: { value: 'interactive' } })",
            "it timed out after 1s, and the page was still loading",
            2,
        ),
        (
            "() => ({ result: { value: 'complete' } })",
            "it timed out after 1s, and the page was loaded but did not come to rest",
            2,
        ),
    ] {
        let (message, measured) = audited(
            "moves('http://a.test/'), never",
            &format!("'Runtime.evaluate': {state}"),
            &["--timeout", "1"],
        );
        assert!(message.contains(reason), "{message}");
        assert_eq!(measured, runs, "{message}");
    }
    let (message, measured) = audited("never", "", &["--timeout", "1"]);
    assert!(
        message.contains("it timed out after 1s, because the server did not answer"),
        "{message}"
    );
    assert_eq!(measured, 2, "{message}");
}
