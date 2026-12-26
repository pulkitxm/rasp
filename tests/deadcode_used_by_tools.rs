#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

fn write(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn findings(files: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut out = Vec::new();
    for issue in report["js"]["issues"].as_array().unwrap() {
        for (kind, found) in issue.as_object().unwrap() {
            for one in found.as_array().into_iter().flatten() {
                out.push(format!("{kind} {}", one["name"].as_str().unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn a_name_that_a_file_only_passes_on_is_reported() {
    let found = findings(&[
        ("package.json", r#"{"private":true,"main":"index.ts"}"#),
        (
            "index.ts",
            "import { used } from './all';\nconsole.log(used);\n",
        ),
        ("all.ts", "export { used, idle, Shape } from './lib';\n"),
        (
            "lib.ts",
            "export const used = 1;\nexport const idle = 2;\nexport interface Shape {}\n",
        ),
    ]);
    assert_eq!(
        found,
        ["exports idle", "exports idle", "types Shape", "types Shape"]
    );
}

#[test]
fn an_unused_enum_is_a_type() {
    let found = findings(&[
        ("package.json", r#"{"private":true,"main":"index.ts"}"#),
        (
            "index.ts",
            "import { used } from './lib';\nconsole.log(used);\n",
        ),
        (
            "lib.ts",
            "export const used = 1;\nexport enum Color { Red }\n",
        ),
    ]);
    assert_eq!(found, ["types Color"]);
}

#[test]
fn the_configurations_that_a_tsconfig_extends_name_packages_too() {
    let found = findings(&[
        (
            "package.json",
            r#"{"private":true,"main":"index.ts","devDependencies":{"tslib":"2","@types/google.maps":"3","idle":"1"}}"#,
        ),
        ("index.ts", "console.log(1);\n"),
        ("tsconfig.json", r#"{"extends":"./config/base.json"}"#),
        (
            "config/base.json",
            r#"{"compilerOptions":{"importHelpers":true}}"#,
        ),
        (
            "maps/tsconfig.json",
            r#"{"compilerOptions":{"types":["google.maps"]}}"#,
        ),
    ]);
    assert_eq!(found, ["devDependencies idle"]);
}
