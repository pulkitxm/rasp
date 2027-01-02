#![cfg(feature = "js")]

use std::process::Command;

fn deadcode(files: &[(&str, &str)]) -> (String, String, Option<i32>) {
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "compact"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code(),
    )
}

const MANIFEST: &str = "{\"name\":\"shop\",\"private\":true,\"main\":\"index.js\"}\n";

#[test]
fn files_with_the_types_of_flow_are_read() {
    for pragma in ["/** @flow strict */\n", ""] {
        let index = format!(
            "{pragma}import type {{ Item }} from './items';\nimport {{ price }} from './items';\nexport default (item: Item): number => price(item);\n"
        );
        let items = format!(
            "{pragma}export type Item = {{ cost: number }};\nexport const price = (item: Item): number => item.cost;\nexport const unused = (item: Item): string => String(item.cost);\n"
        );
        let (out, err, code) = deadcode(&[
            ("package.json", MANIFEST),
            ("index.js", &index),
            ("items.js", &items),
        ]);
        assert!(!err.contains("cannot check"), "{err}");
        assert!(out.contains("unused"), "{out}{err}");
        assert!(!out.contains("price"), "{out}{err}");
        assert_eq!(code, Some(1), "{out}{err}");
    }
}

#[test]
fn a_script_that_is_no_javascript_and_no_flow_is_named() {
    let (out, err, code) = deadcode(&[
        ("package.json", MANIFEST),
        ("index.js", "import './broken';\nexport default 1;\n"),
        ("broken.js", "export const total = ;\n"),
    ]);
    assert!(
        err.contains("rasp: cannot check broken.js: it does not parse"),
        "{out}{err}"
    );
    assert_eq!(code, Some(2), "{out}{err}");
}
