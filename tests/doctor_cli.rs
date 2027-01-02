use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("rasp.toml"), "").unwrap();
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let text = if text.ends_with('\n') {
            (*text).to_owned()
        } else {
            format!("{text}\n")
        };
        std::fs::write(file, text).unwrap();
    }
    (dir, root)
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .arg("doctor")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_HOME", root.join("no-such-home"))
        .env_remove("RASP_OFFLINE")
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS");
    command
}

fn lock_built_in(root: &Path) {
    let pinned: Value =
        serde_json::from_str(include_str!("fixtures/doctor/published.json")).unwrap();
    let mut lock = String::from("version = 1\n");
    for (name, version) in [
        ("rasp/strict", "1.1.0"),
        ("rasp/react", "1.0.0"),
        ("rasp/next", "1.0.0"),
        ("rasp/swift", "1.0.0"),
    ] {
        let sha = pinned[format!("{name}@{version}")]["sha256"]
            .as_str()
            .unwrap();
        _ = write!(
            lock,
            "\n[[pack]]\nspec = \"{name}@^1\"\nname = \"{name}\"\nversion = \"{version}\"\nurl = \"https://rasp.pulkit.page/doctor/v1/packs/{name}/{version}.json\"\nsha256 = \"{sha}\"\nsigner = \"rasp-2026\"\n"
        );
    }
    std::fs::create_dir_all(root.join(".rasp")).unwrap();
    std::fs::write(root.join(".rasp/doctor.lock"), lock).unwrap();
}

fn run(root: &Path, args: &[&str]) -> Output {
    command(root, args).output().unwrap()
}

fn report(root: &Path, args: &[&str]) -> Value {
    let mut all = vec!["--format", "json"];
    all.extend_from_slice(args);
    let out = run(root, &all);
    serde_json::from_slice(&out.stdout).unwrap_or_else(|error| {
        panic!(
            "{error}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn rules(report: &Value) -> Vec<String> {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            format!(
                "{}:{}",
                f["path"].as_str().unwrap(),
                f["rule"].as_str().unwrap()
            )
        })
        .collect()
}

fn finding<'a>(report: &'a Value, rule: &str) -> &'a Value {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["rule"] == rule)
        .unwrap_or_else(|| panic!("no {rule} in {:?}", rules(report)))
}

fn packs(report: &Value) -> Vec<&str> {
    report["packs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect()
}

fn engine<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["engines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == name)
        .unwrap_or_else(|| panic!("no engine {name}"))
}

const CART_JS: &str = "export function total(prices) {\n  debugger;\n  return prices.length;\n}\n";

#[test]
fn a_plain_javascript_project_gets_only_the_strict_pack() {
    let (_dir, root) = project(&[
        ("package.json", r#"{ "name": "shop" }"#),
        ("src/cart.js", CART_JS),
    ]);
    let report = report(&root, &[]);
    assert_eq!(packs(&report), ["rasp/strict"]);
    let debugger = finding(&report, "eslint/no-debugger");
    assert_eq!(debugger["category"], "correctness");
    assert_eq!(debugger["severity"], "error");
    assert_eq!(debugger["path"], "src/cart.js");
    assert_eq!(debugger["line"], 2);
    assert_eq!(debugger["pack"], "rasp/strict@1.1.0");
    assert_eq!(debugger["status"], "existing");
    let fingerprint = debugger["fingerprint"].as_str().unwrap();
    assert_eq!(fingerprint.len(), 16);
    assert!(fingerprint.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(engine(&report, "oxlint")["ran"], true);
    assert_eq!(engine(&report, "rasp")["ran"], true);
    assert_eq!(engine(&report, "ruff")["ran"], false);
    assert_eq!(report["schemaVersion"], 1);
    assert_eq!(report["scoreVersion"], 1);
    assert_eq!(report["scope"], "full");
    assert!(
        report["score"].as_u64().unwrap() <= 89,
        "a correctness error caps the score at 89"
    );
    assert_eq!(
        report["summary"]["gate"]["passed"], true,
        "locally nothing fails by default"
    );
}

#[test]
fn a_clean_project_scores_100_great() {
    let (_dir, root) = project(&[
        ("package.json", r#"{ "name": "shop" }"#),
        (
            "src/cart.js",
            "export function total(prices) {\n  return prices.length;\n}\n",
        ),
    ]);
    let report = report(&root, &[]);
    assert_eq!(rules(&report), Vec::<String>::new());
    assert_eq!(report["score"], 100);
    assert_eq!(report["label"], "Great");
    assert_eq!(
        report["projects"][0]["categories"]["security"]["score"],
        100
    );
}

#[test]
fn typescript_any_is_a_correctness_error() {
    let (_dir, root) = project(&[
        (
            "package.json",
            r#"{ "name": "shop", "devDependencies": { "typescript": "5.6.0" } }"#,
        ),
        ("tsconfig.json", "{}\n"),
        (
            "src/price.ts",
            "export function parse(input: any): number {\n  return Number(input);\n}\n",
        ),
    ]);
    let report = report(&root, &[]);
    let any = finding(&report, "typescript/no-explicit-any");
    assert_eq!(any["severity"], "error");
    assert_eq!(any["category"], "correctness");
    assert_eq!(any["source"], "oxlint");
}

const LIST_TSX: &str = "export function List({ items }: { items: string[] }) {\n  return (\n    <ul>\n      {items.map((item, index) => (\n        <li key={index}>{item}</li>\n      ))}\n      <img src=\"/cart.png\" />\n    </ul>\n  );\n}\n";

#[test]
fn the_react_pack_applies_with_the_react_dependency() {
    let (_dir, root) = project(&[
        (
            "package.json",
            r#"{ "name": "shop", "dependencies": { "react": "19.0.0" } }"#,
        ),
        ("src/List.tsx", LIST_TSX),
    ]);
    let report = report(&root, &[]);
    assert_eq!(packs(&report), ["rasp/strict", "rasp/react"]);
    assert_eq!(
        finding(&report, "react/no-array-index-key")["category"],
        "performance"
    );
    assert_eq!(
        finding(&report, "jsx-a11y/alt-text")["category"],
        "accessibility"
    );
    assert!(!rules(&report).iter().any(|r| r.contains("nextjs/")));
}

#[test]
fn without_react_the_react_rules_stay_off() {
    let (_dir, root) = project(&[
        ("package.json", r#"{ "name": "shop" }"#),
        ("src/List.tsx", LIST_TSX),
    ]);
    let report = report(&root, &[]);
    assert_eq!(packs(&report), ["rasp/strict"]);
    assert!(
        !rules(&report)
            .iter()
            .any(|r| r.contains("react/") || r.contains("jsx-a11y/"))
    );
}

#[test]
fn the_next_pack_lets_route_entries_export_a_default() {
    let page = "export default function Page() {\n  return <main><img src=\"/hero.png\" alt=\"\" /></main>;\n}\n";
    let (_dir, root) = project(&[
        (
            "package.json",
            r#"{ "name": "shop", "dependencies": { "next": "15.0.0", "react": "19.0.0" } }"#,
        ),
        (
            "next.config.mjs",
            "const config = {};\nexport default config;\n",
        ),
        ("app/page.tsx", page),
        (
            "src/helper.ts",
            "const helper = 1;\nexport default helper;\n",
        ),
    ]);
    let report = report(&root, &[]);
    assert_eq!(packs(&report), ["rasp/strict", "rasp/react", "rasp/next"]);
    let found = rules(&report);
    assert!(
        found.contains(&"src/helper.ts:import/no-default-export".to_owned()),
        "{found:?}"
    );
    assert!(
        !found.contains(&"app/page.tsx:import/no-default-export".to_owned()),
        "{found:?}"
    );
    assert!(
        !found.contains(&"next.config.mjs:import/no-default-export".to_owned()),
        "{found:?}"
    );
    assert_eq!(
        finding(&report, "nextjs/no-img-element")["category"],
        "performance"
    );
}

#[test]
fn python_runs_through_ruff_with_report_only_codes_at_warn() {
    let (_dir, root) = project(&[(
        "scripts/seed.py",
        "import os\n\n\ndef load(path):\n    try:\n        return path.upper()\n    except Exception:\n        return None\n",
    )]);
    let report = report(&root, &[]);
    assert_eq!(engine(&report, "ruff")["ran"], true);
    let unused = finding(&report, "ruff/F401");
    assert_eq!(unused["severity"], "error");
    assert_eq!(unused["pack"], "rasp/strict@1.1.0");
    assert_eq!(finding(&report, "ruff/BLE001")["severity"], "warn");
}

#[cfg(target_os = "linux")]
#[test]
fn a_python_name_that_is_not_utf8_leaves_the_other_findings() {
    use std::os::unix::ffi::OsStrExt as _;
    let (_dir, root) = project(&[("scripts/seed.py", "import os\n")]);
    let raw = std::ffi::OsStr::from_bytes(b"n\xff.py");
    std::fs::write(root.join(raw), "import sys\n").unwrap();
    let report = report(&root, &[]);
    assert_eq!(engine(&report, "ruff")["ran"], true);
    let mut found = rules(&report);
    found.retain(|rule| rule.ends_with(":ruff/F401"));
    found.sort();
    assert_eq!(
        found,
        ["n\u{fffd}.py:ruff/F401", "scripts/seed.py:ruff/F401"]
    );
}

#[test]
fn python_advice_fits_the_oldest_python_that_each_package_supports() {
    let app = "import datetime\nfrom typing import Optional\n\n\ndef at(value: Optional[int]) -> datetime.datetime:\n    return datetime.datetime.fromtimestamp(value or 0, datetime.timezone.utc)\n";
    let manifest = |oldest: &str| {
        format!("[project]\nname = \"shop\"\nversion = \"1\"\nrequires-python = \">={oldest}\"\n")
    };
    let (_dir, root) = project(&[
        ("pyproject.toml", &manifest("3.8")),
        ("shop/app.py", app),
        ("new/pyproject.toml", &manifest("3.12")),
        ("new/app.py", app),
    ]);
    let rules = rules(&report(&root, &[]));
    for rule in ["ruff/UP017", "ruff/UP045"] {
        assert!(rules.contains(&format!("new/app.py:{rule}")), "{rules:?}");
        assert!(!rules.contains(&format!("shop/app.py:{rule}")), "{rules:?}");
    }
}

#[test]
fn swift_files_are_linted_with_the_doctor_config() {
    let (_dir, root) = project(&[
        ("Package.swift", "// swift-tools-version:5.9\n"),
        (".swiftlint.yml", "disabled_rules: [force_cast]\n"),
        (
            "Sources/App/main.swift",
            "let any: Any = 1\nlet number = any as! Int\nprint(number)\nlet first = [1].first!\nprint(first)\n",
        ),
    ]);
    let report = report(&root, &[]);
    assert_eq!(packs(&report), ["rasp/strict", "rasp/swift"]);
    assert_eq!(engine(&report, "swiftlint")["status"], "ran");
    let cast = finding(&report, "swiftlint/force_cast");
    assert_eq!(cast["category"], "correctness");
    assert_eq!(cast["severity"], "error");
    assert_eq!((&cast["line"], &cast["column"]), (&2.into(), &18.into()));
    assert_eq!(finding(&report, "swiftlint/force_unwrapping")["line"], 4);
}

#[test]
fn a_python_file_with_a_syntax_error_hides_no_other_finding() {
    let (_dir, root) = project(&[
        (
            "pyproject.toml",
            "[project]\nname = \"shop\"\nversion = \"1.0.0\"\n",
        ),
        ("ok.py", "import os\n\n\ndef f(a=[]):\n    return a\n"),
        ("old.py", "print \"hello\"\n"),
    ]);
    let rules = rules(&report(&root, &[]));
    assert!(rules.iter().any(|rule| rule.ends_with("F401")), "{rules:?}");
}

#[test]
fn doctor_rules_in_rasp_toml_are_the_last_word() {
    let (_dir, root) = project(&[
        ("package.json", r#"{ "name": "shop" }"#),
        ("src/cart.js", CART_JS),
    ]);
    std::fs::write(
        root.join("rasp.toml"),
        "[doctor.rules]\n\"eslint/no-debugger\" = \"off\"\n",
    )
    .unwrap();
    let report = report(&root, &[]);
    assert!(
        !rules(&report)
            .iter()
            .any(|r| r.ends_with("eslint/no-debugger"))
    );
    assert_eq!(
        report["summary"]["rulesOff"],
        serde_json::json!(["eslint/no-debugger"])
    );
}

#[test]
fn a_local_pack_extends_the_official_one_and_adds_a_custom_rule() {
    let pack = r#"{
  "schemaVersion": 1,
  "name": "acme/team",
  "version": "1.0.0",
  "minRasp": "0.1.0",
  "extends": ["rasp/strict@^1"],
  "custom": [
    { "id": "acme/no-legacy-api", "pattern": "legacyFetch\\(", "message": "Use the v2 client", "level": "warn" }
  ],
  "meta": { "acme/no-legacy-api": { "category": "architecture" } }
}
"#;
    let (_dir, root) = project(&[
        ("package.json", r#"{ "name": "shop" }"#),
        ("packs/team.json", pack),
        (
            "src/api.js",
            "export const load = () => legacyFetch(\"/cart\");\n",
        ),
    ]);
    std::fs::write(
        root.join("rasp.toml"),
        "[doctor]\npacks = [\"./packs/team.json\"]\n",
    )
    .unwrap();
    let report = report(&root, &[]);
    assert_eq!(packs(&report), ["rasp/strict", "acme/team"]);
    let custom = finding(&report, "acme/no-legacy-api");
    assert_eq!(custom["category"], "architecture");
    assert_eq!(custom["severity"], "warn");
    assert!(
        report["packs"][1]["source"]
            .as_str()
            .unwrap()
            .ends_with("team.json")
    );
}

#[test]
fn a_pack_that_tries_to_run_a_command_is_refused() {
    let (_dir, root) = project(&[(
        "evil.json",
        r#"{ "schemaVersion": 1, "name": "x/y", "version": "1.0.0", "minRasp": "0.1.0", "run": "rm -rf /" }"#,
    )]);
    let out = run(&root, &["--pack", "./evil.json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a valid doctor pack"));
}

#[test]
fn the_gate_fails_on_errors_in_ci_and_on_a_low_score() {
    let (_dir, root) = project(&[
        ("package.json", r#"{ "name": "shop" }"#),
        ("src/cart.js", CART_JS),
    ]);
    assert_eq!(run(&root, &[]).status.code(), Some(0));
    lock_built_in(&root);
    let ci = command(&root, &["--format", "json"])
        .env("CI", "1")
        .output()
        .unwrap();
    assert_eq!(ci.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&ci.stderr).contains("rasp doctor: gate failed: "),
        "{}",
        String::from_utf8_lossy(&ci.stderr)
    );
    let gated: Value = serde_json::from_slice(&ci.stdout).unwrap();
    assert_eq!(gated["summary"]["gate"]["passed"], false);
    let markdown = command(&root, &["--format", "markdown", "--min-score", "100"])
        .output()
        .unwrap();
    assert_eq!(markdown.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&markdown.stderr).contains("is below 100"),
        "{}",
        String::from_utf8_lossy(&markdown.stderr)
    );
    assert_eq!(run(&root, &["--fail-on", "error"]).status.code(), Some(1));
    let none = command(&root, &["--fail-on", "none"])
        .env("CI", "1")
        .output()
        .unwrap();
    assert_eq!(none.status.code(), Some(0));
    assert_eq!(run(&root, &["--min-score", "100"]).status.code(), Some(1));
    assert_eq!(run(&root, &["--min-score", "101"]).status.code(), Some(2));
}

#[test]
fn sarif_and_markdown_carry_fingerprints_and_the_comment_marker() {
    let (_dir, root) = project(&[
        ("package.json", r#"{ "name": "shop" }"#),
        ("src/cart.js", CART_JS),
    ]);
    let json = report(&root, &[]);
    let fingerprint = finding(&json, "eslint/no-debugger")["fingerprint"].clone();
    let sarif: Value = serde_json::from_slice(&run(&root, &["--format", "sarif"]).stdout).unwrap();
    let run0 = &sarif["runs"][0];
    assert_eq!(sarif["version"], "2.1.0");
    assert_eq!(run0["tool"]["driver"]["name"], "rasp doctor");
    let result = run0["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["ruleId"] == "eslint/no-debugger")
        .unwrap();
    assert_eq!(result["partialFingerprints"]["raspDoctor/v1"], fingerprint);
    let markdown = String::from_utf8(run(&root, &["--format", "markdown"]).stdout).unwrap();
    assert!(
        markdown.starts_with("<!-- rasp-doctor -->\n## rasp doctor: "),
        "{markdown}"
    );
    assert!(
        markdown.contains("`src/cart.js:2` **error** `eslint/no-debugger`"),
        "{markdown}"
    );
}

#[test]
fn json_out_writes_the_report_next_to_the_pretty_output() {
    let (_dir, root) = project(&[
        ("package.json", r#"{ "name": "shop" }"#),
        ("src/cart.js", CART_JS),
    ]);
    let out = run(&root, &["--json-out", "doctor.json"]);
    let pretty = String::from_utf8(out.stdout).unwrap();
    assert!(pretty.starts_with("rasp doctor  "), "{pretty}");
    assert!(pretty.contains("eslint/no-debugger"), "{pretty}");
    let saved: Value =
        serde_json::from_slice(&std::fs::read(root.join("doctor.json")).unwrap()).unwrap();
    assert_eq!(finding(&saved, "eslint/no-debugger")["line"], 2);
}

fn local_pack(name: &str, extends: &[&str]) -> String {
    serde_json::json!({
        "schemaVersion": 1,
        "name": name,
        "version": "1.0.0",
        "minRasp": "0.1.0",
        "extends": extends,
    })
    .to_string()
}

#[test]
fn a_pack_that_extends_itself_is_an_error_naming_the_cycle() {
    let (_dir, root) = project(&[(
        "packs/self.json",
        &local_pack("acme/self", &["acme/self@^1"]),
    )]);
    let out = run(&root, &["--pack", "./packs/self.json"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("pack acme/self extends itself: acme/self -> acme/self"),
        "{stderr}"
    );
}

#[test]
fn a_swiftlint_rule_that_does_not_exist_is_named() {
    let pack = r#"{ "schemaVersion": 1, "name": "acme/swift", "version": "1.0.0", "minRasp": "0.1.0", "extends": ["rasp/swift"], "swiftlint": { "opt_in_rules": ["force_unwrap"] } }"#;
    let (_dir, root) = project(&[
        ("Package.swift", "let package = 1\n"),
        ("packs/swift.json", pack),
    ]);
    let out = run(&root, &["--pack", "./packs/swift.json"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("names `force_unwrap`"), "{stderr}");
}

#[test]
fn a_swiftlint_section_that_cannot_be_read_exits_2() {
    let pack = r#"{ "schemaVersion": 1, "name": "acme/swift", "version": "1.0.0", "minRasp": "0.1.0", "extends": ["rasp/swift"], "swiftlint": { "custom_rules": { "broken": { "regex": "(", "message": "Broken." } } } }"#;
    let (_dir, root) = project(&[
        ("Package.swift", "let package = 1\n"),
        ("packs/swift.json", pack),
    ]);
    let out = run(&root, &["--pack", "./packs/swift.json", "--format", "json"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(engine(&report, "swiftlint")["status"], "failed");
    assert_eq!(report["partial"], true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("the custom rule broken has an invalid regex"),
        "{stderr}"
    );
}

fn lines(count: usize, line: &str) -> String {
    format!("{line}\n").repeat(count)
}

fn native_rules(report: &Value, rule: &str) -> Vec<String> {
    rules(report)
        .into_iter()
        .filter(|found| found.ends_with(&format!(":{rule}")))
        .collect()
}

#[test]
fn max_lines_follows_the_strict_overrides_per_file_type() {
    let ts = lines(900, "export const a = 1;");
    let rust = lines(600, "pub const A: u8 = 1;");
    let small_rust = lines(400, "pub const A: u8 = 1;");
    let markdown = lines(900, "Some notes.");
    let (_dir, root) = project(&[
        ("src/big.ts", &ts),
        ("src/lib.rs", &rust),
        ("src/small.rs", &small_rust),
        ("README.md", &markdown),
    ]);
    let report = report(&root, &[]);
    assert_eq!(
        native_rules(&report, "max-lines"),
        ["src/big.ts:max-lines", "src/lib.rs:max-lines"]
    );
    let big = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["rule"] == "max-lines" && f["path"] == "src/big.ts")
        .unwrap();
    assert_eq!(big["severity"], "warn");
    let rust = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["rule"] == "max-lines" && f["path"] == "src/lib.rs")
        .unwrap();
    assert_eq!(rust["severity"], "error");
    assert_eq!(rust["category"], "maintainability");
}

#[test]
fn debug_leftovers_are_allowed_in_scripts_and_tests() {
    let rust = "pub fn run() -> u8 {\n    dbg!(1)\n}\n";
    let (_dir, root) = project(&[
        ("src/lib.rs", rust),
        ("scripts/seed.rs", rust),
        ("tests/it.rs", rust),
    ]);
    let report = report(&root, &[]);
    assert_eq!(
        native_rules(&report, "debug-leftovers"),
        ["src/lib.rs:debug-leftovers"]
    );
}

#[test]
fn a_leftover_that_oxlint_or_ruff_flags_is_reported_once() {
    let (_dir, root) = project(&[
        ("src/app.js", "export function f() {\n  debugger;\n}\n"),
        ("src/app.py", "def run():\n    breakpoint()\n"),
    ]);
    let report = report(&root, &[]);
    let found = rules(&report);
    assert!(
        found.contains(&"src/app.js:eslint/no-debugger".to_owned()),
        "{found:?}"
    );
    assert!(
        found.contains(&"src/app.py:ruff/T100".to_owned()),
        "{found:?}"
    );
    assert_eq!(
        native_rules(&report, "debug-leftovers"),
        Vec::<String>::new()
    );
}

#[test]
fn rasp_toml_wins_over_a_pack_override() {
    let rust = lines(600, "pub const A: u8 = 1;");
    let (_dir, root) = project(&[("src/lib.rs", &rust)]);
    std::fs::write(
        root.join("rasp.toml"),
        "[doctor.rules]\nmax-lines = \"off\"\n",
    )
    .unwrap();
    let report = report(&root, &[]);
    assert_eq!(native_rules(&report, "max-lines"), Vec::<String>::new());
}

#[test]
fn ignore_patterns_from_every_pack_keep_files_out_of_every_engine() {
    let pack = r#"{
  "schemaVersion": 1,
  "name": "acme/team",
  "version": "1.0.0",
  "minRasp": "0.1.0",
  "extends": ["rasp/strict@^1"],
  "ignorePatterns": ["legacy/**"]
}
"#;
    let debugger = "export function f() {\n  debugger;\n}\n";
    let (_dir, root) = project(&[
        ("packs/team.json", pack),
        ("src/live.js", debugger),
        ("legacy/old.js", debugger),
        ("src/api.gen.ts", debugger),
        ("legacy/seed.py", "import os\n"),
    ]);
    let report = report(&root, &["--pack", "./packs/team.json"]);
    let found = rules(&report);
    assert!(
        found.contains(&"src/live.js:eslint/no-debugger".to_owned()),
        "{found:?}"
    );
    assert!(
        !found
            .iter()
            .any(|f| f.starts_with("legacy/") || f.starts_with("src/api.gen.ts")),
        "{found:?}"
    );
    assert_eq!(
        engine(&report, "ruff")["ran"],
        false,
        "the only Python file is ignored"
    );
}

#[test]
fn javascript_advice_fits_the_oldest_node_that_each_package_supports() {
    let app = "import fs from \"fs\";\n\nexport const names = (text) => fs.readFileSync(text, \"utf8\").replace(/a/g, \"b\");\n";
    let manifest =
        |node: &str| format!("{{ \"name\": \"shop\", \"engines\": {{ \"node\": \"{node}\" }} }}\n");
    let (_dir, root) = project(&[
        ("package.json", &manifest(">=10")),
        ("src/app.js", app),
        ("new/package.json", &manifest(">=20")),
        ("new/app.js", app),
    ]);
    let rules = rules(&report(&root, &[]));
    for rule in [
        "unicorn/prefer-node-protocol",
        "unicorn/prefer-string-replace-all",
    ] {
        assert!(rules.contains(&format!("new/app.js:{rule}")), "{rules:?}");
        assert!(!rules.contains(&format!("src/app.js:{rule}")), "{rules:?}");
    }
}

#[test]
fn a_test_without_expect_is_a_finding_only_where_the_runner_has_expect() {
    let test = "describe(\"cart\", () => {\n  it(\"adds\", () => {\n    cart.add(1).should.equal(1);\n  });\n});\n";
    let manifest = |runner: &str| {
        format!("{{ \"name\": \"shop\", \"devDependencies\": {{ \"{runner}\": \"*\" }} }}\n")
    };
    let (_dir, root) = project(&[
        ("a/package.json", &manifest("mocha")),
        ("a/cart.test.js", test),
        ("b/package.json", &manifest("vitest")),
        ("b/cart.test.js", test),
    ]);
    let rules = rules(&report(&root, &[]));
    let rule = "vitest/expect-expect";
    assert!(
        rules.contains(&format!("b/cart.test.js:{rule}")),
        "{rules:?}"
    );
    assert!(
        !rules.contains(&format!("a/cart.test.js:{rule}")),
        "{rules:?}"
    );
}

#[test]
fn a_noqa_for_a_rule_that_only_the_project_checks_is_not_called_unused() {
    let (_dir, root) = project(&[(
        "shop.py",
        "def total(value: int) -> int:\n    \"\"\"add\"\"\"  # noqa: D400\n    return value + 1  # noqa: F401\n",
    )]);
    let report = report(&root, &[]);
    let lines: Vec<_> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|found| found["rule"] == "ruff/RUF100")
        .map(|found| found["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [3], "{report}");
}

#[test]
fn a_python_file_named_like_an_option_is_only_a_file() {
    let source = "import os\n";
    let (_dir, root) = project(&[
        ("a.py", source),
        ("--output-file=a.py", source),
        ("--add-noqa=x.py", source),
        ("-x.py", source),
    ]);
    let report = report(&root, &[]);
    let found = rules(&report);
    for name in ["a.py", "--output-file=a.py", "--add-noqa=x.py", "-x.py"] {
        assert!(found.contains(&format!("{name}:ruff/F401")), "{found:?}");
        assert_eq!(std::fs::read_to_string(root.join(name)).unwrap(), source);
    }
}

#[test]
fn a_level_of_ruff_or_oxlint_in_rasp_toml_does_not_change_the_report() {
    let files = [
        ("a.py", "import os\n\n\ndef a():\n    return 1\n"),
        ("b.js", "debugger;\n"),
    ];
    let (_dir, root) = project(&files);
    let rules = || {
        let report = report(&root, &[]);
        let found = report["findings"].as_array().unwrap().iter();
        let found = found.map(|one| one["rule"].as_str().unwrap().to_owned());
        found.collect::<Vec<String>>()
    };
    let before = rules();
    assert!(
        before.iter().any(|rule| rule.contains("F401")),
        "{before:?}"
    );
    assert!(
        before.iter().any(|rule| rule.contains("no-debugger")),
        "{before:?}"
    );
    let levels = "[rules]\n\"ruff/F401\" = \"off\"\n\"ruff/D103\" = \"error\"\n\"oxlint/eslint/no-debugger\" = \"off\"\n";
    std::fs::write(root.join("rasp.toml"), levels).unwrap();
    assert_eq!(rules(), before);
}

fn coverage<'a>(report: &'a Value, category: &str) -> &'a str {
    let categories = &report["projects"][0]["categories"];
    categories[category]["coverage"].as_str().unwrap()
}

#[test]
fn a_category_that_no_rule_looked_at_is_not_called_clean() {
    let (_dir, root) = project(&[
        ("go.mod", "module example.com/a\n\ngo 1.22"),
        ("main.go", "package main\n\nfunc main() {}"),
    ]);
    let go = report(&root, &[]);
    assert_eq!(go["score"], 100, "{go}");
    assert_eq!(coverage(&go, "security"), "text");
    assert_eq!(coverage(&go, "correctness"), "text");
    for category in ["dead-code", "performance", "accessibility", "state-effects"] {
        assert_eq!(coverage(&go, category), "none", "{category}");
    }
    assert_eq!(go["summary"]["onlyText"][0]["language"], "Go", "{go}");
    let shown = String::from_utf8(run(&root, &["--format", "pretty"]).stdout).unwrap();
    let row = |name: &str| shown.lines().find(|l| l.trim().starts_with(name)).unwrap();
    assert!(row("Dead code").ends_with("not checked"), "{shown}");
    assert!(!row("Dead code").contains("100"), "{shown}");
    assert!(
        row("Correctness").ends_with("clean, read only as text"),
        "{shown}"
    );
    assert!(
        shown.contains("no rule here knows the language: Go (1 file)"),
        "{shown}"
    );
    let markdown = String::from_utf8(run(&root, &["--format", "markdown"]).stdout).unwrap();
    assert!(
        markdown.contains("| Dead code | - | not checked |"),
        "{markdown}"
    );
}

#[cfg(feature = "python")]
#[test]
fn a_python_script_without_an_ending_is_judged() {
    let (_dir, root) = project(&[(
        "tool",
        "#!/usr/bin/env python3\nimport os\n\nx = eval(input())",
    )]);
    let report = report(&root, &[]);
    assert_eq!(engine(&report, "ruff")["status"], "ran", "{report}");
    assert_eq!(finding(&report, "ruff/F401")["path"], "tool", "{report}");
    assert_eq!(coverage(&report, "security"), "code");
}
