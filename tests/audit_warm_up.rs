#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

const RUNTIME: &str = include_str!("../src/audit/runtime.rs");

const CHROME: &str = r#"#!/bin/sh
for arg in "$@"; do
  case "$arg" in --version) exit ;; --user-data-dir=*) printf '1\n/x\n' > "${arg#*=}/DevToolsActivePort" ;; esac
done
exec sleep 600
"#;

const PUPPETEER: &str = "
const page = {
  on() {},
  createCDPSession: async () => ({ on() {}, send: async () => {} }),
};
const context = { newPage: async () => page, close: async () => {} };
exports.connect = async () => ({ createBrowserContext: async () => context });
";

const LIGHTHOUSE: &str = r#"
const { appendFileSync } = require("node:fs");
const { get } = require("node:http");
const { join } = require("node:path");
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const load = (url) =>
  new Promise((resolve, reject) =>
    get(url, (answer) => {
      let text = "";
      answer.on("data", (part) => (text += part));
      answer.on("end", () => resolve(text));
    }).on("error", reject),
  );
let runs = 0;
module.exports = async (url) => {
  const first = runs++ === 0;
  const text = await load(url);
  const title = /<title>(.*)<\/title>/.exec(text)[1];
  appendFileSync(join(__dirname, "../../../log"), `${title}\n`);
  if (first) await FIRST;
  const score = first ? 0.84 : 1;
  const category = { score, auditRefs: [] };
  return {
    lhr: {
      lighthouseVersion: "1.0.0",
      requestedUrl: url,
      finalDisplayedUrl: url,
      runWarnings: [],
      categories: {
        performance: category,
        accessibility: category,
        "best-practices": category,
        seo: category,
      },
      audits: { "network-requests": { details: { items: [] } } },
    },
  };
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

struct Site {
    dir: tempfile::TempDir,
    version: &'static str,
}

impl Site {
    fn new(audit: &str, first: &str) -> Self {
        let start = "LIGHTHOUSE_VERSION: &str = \"";
        let (_, version) = RUNTIME.split_once(start).unwrap();
        let (version, _) = version.split_once('"').unwrap();
        let site = Self {
            dir: tempfile::tempdir().unwrap(),
            version,
        };
        let root = site.dir.path();
        std::fs::create_dir_all(root.join("site/.git")).unwrap();
        write(
            &root.join("site/rasp.toml"),
            &format!(
                "[audit.web]\ndir = \"dist\"\nruns = 1\nform-factors = [\"mobile\"]\n{audit}\n[audit.web.budgets]\nperformance = 0.9\n"
            ),
        );
        for page in ["a", "b"] {
            write(
                &root.join(format!("site/dist/{page}/index.html")),
                "<!doctype html><html lang=\"en\"><head><title>Page</title></head><body>x</body></html>\n",
            );
        }
        let home = site.home();
        write(&home.join("package.json"), "{}");
        write(&home.join(".rasp-verified"), "");
        module(&home, "lighthouse", &LIGHTHOUSE.replace("FIRST", first));
        module(&home, "puppeteer-core", PUPPETEER);
        module(
            &home,
            "chrome-launcher",
            "exports.Launcher = class { static defaultFlags() { return []; } };",
        );
        write(
            &home.join("node_modules/lighthouse/core/gather/fetcher.js"),
            "exports.Fetcher = class {};",
        );
        let chrome = root.join("chrome");
        write(&chrome, CHROME);
        std::fs::set_permissions(&chrome, std::fs::Permissions::from_mode(0o755)).unwrap();
        site
    }

    fn home(&self) -> std::path::PathBuf {
        let name = format!("lighthouse-{}", self.version);
        self.dir.path().join("cache").join(name)
    }

    fn audit(&self) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        for name in ["GITHUB_ACTIONS", "RASP_LIGHTHOUSE", "RASP_CACHE_DIR"] {
            _ = command.env_remove(name);
        }
        command
            .args(["audit", "web", "--no-static", "--jobs", "1"])
            .args(["--format", "json", "--chrome"])
            .arg(self.dir.path().join("chrome"))
            .current_dir(self.dir.path().join("site"))
            .env("NO_COLOR", "1")
            .env("RASP_AUDIT_CACHE", self.dir.path().join("cache"))
            .output()
            .unwrap()
    }

    fn visited(&self) -> Vec<String> {
        let log = std::fs::read_to_string(self.home().join("log")).unwrap_or_default();
        log.lines().map(str::to_owned).collect()
    }
}

fn pages_are_measured_warm(site: &Site) {
    let output = site.audit();
    let told = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{told}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let results = report["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{report}");
    for result in results {
        assert_eq!(result["median"]["scores"]["performance"], 1.0, "{report}");
        assert_eq!(result["runs"], 1, "{report}");
        assert!(result.get("measured_again").is_none(), "{report}");
    }
    assert!(!told.contains("second try"), "{told}");
    assert_eq!(site.visited(), ["Warm-up", "Page", "Page"]);
    let again = site.audit();
    assert_eq!(again.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(report["reused"], 2, "{report}");
    assert_eq!(site.visited().len(), 3, "nothing to measure, no browser");
}

#[test]
fn the_first_page_does_not_pay_for_the_start_of_the_browser() {
    pages_are_measured_warm(&Site::new("", "undefined"));
}

#[test]
fn the_warm_up_does_not_count_towards_the_time_limit_of_a_page() {
    pages_are_measured_warm(&Site::new("timeout = 3", "pause(4000)"));
}

#[test]
fn a_failed_warm_up_does_not_fail_a_page() {
    pages_are_measured_warm(&Site::new("", "Promise.reject(new Error('cold'))"));
}
