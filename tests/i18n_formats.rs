#![cfg(feature = "js")]

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Map, Value, json};

const CASES: &str = include_str!("fixtures/i18n-formats/cases.json");
const CHECK: &str = include_str!("fixtures/i18n-formats/check.mjs");
const REACT: &str = "export const isValidElement = () => false;\nexport const cloneElement = (element) => element;\n";
const CONFIG: &str = r#"[i18n]
source = "en"

[i18n.generate]
strict = false

[i18n.generate.formats]
number = { price = { style = "currency", currency = "EUR" }, exact = { minimumFractionDigits = 2, maximumFractionDigits = 6 } }
date-time = { stamp = { dateStyle = "medium", timeStyle = "short" } }
list = { either = { type = "disjunction" } }
"#;

fn write(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn printed(output: &Output) -> String {
    let text = [output.stdout.as_slice(), output.stderr.as_slice()].concat();
    String::from_utf8_lossy(&text).into_owned()
}

fn node_strips_types() -> bool {
    let probe = Command::new("node")
        .args(["-p", "process.features.typescript"])
        .output();
    let found = probe.is_ok_and(|output| printed(&output).trim() == "strip");
    assert!(
        found || std::env::var_os("CI").is_none(),
        "node 22.18 or newer must be on PATH in CI"
    );
    found
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let mut texts: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for (at, case) in cases["texts"].as_array().unwrap().iter().enumerate() {
        for locale in ["en", case["locale"].as_str().unwrap()] {
            let of = texts.entry(locale.to_owned()).or_default();
            drop(of.insert(format!("t{at}"), case["text"].clone()));
        }
    }
    for (locale, texts) in texts {
        let path = format!("messages/{locale}.json");
        write(root, &path, &json!({ "texts": texts }).to_string());
    }
    write(root, "cases.json", CASES);
    write(root, "check.mjs", CHECK);
    write(root, "rasp.toml", CONFIG);
    write(root, ".git/HEAD", "ref: refs/heads/main\n");
    write(
        root,
        "package.json",
        "{ \"name\": \"formats\", \"type\": \"module\", \"dependencies\": { \"next\": \"16.5.3\" } }\n",
    );
    write(
        root,
        "node_modules/react/package.json",
        "{ \"name\": \"react\", \"type\": \"module\", \"exports\": \"./index.js\" }\n",
    );
    write(root, "node_modules/react/index.js", REACT);
    write(
        root,
        "src/app/layout.tsx",
        "export default function Layout({ children }) {\n  return children;\n}\n",
    );
    dir
}

#[test]
fn the_written_module_shows_the_recorded_texts() {
    if !node_strips_types() {
        return;
    }
    let dir = project();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["i18n", "generate"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", printed(&output));
    let output = Command::new("node")
        .arg("check.mjs")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = printed(&output);
    assert!(output.status.success(), "{text}");
    assert!(text.contains(" compared, 0 different"), "{text}");
}
