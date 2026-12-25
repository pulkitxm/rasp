use std::path::Path;
use std::process::Command;

const PACKAGE: &str = r#"{"name":"app","version":"1.0.0","main":"index.js","dependencies":{"used":"1","eslint-a":"1","eslint-b":"1","@x/a":"1","@x/b":"1","lone":"1"}EXTRA}"#;

fn rasp(dir: &Path) -> (Vec<String>, Vec<String>) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--reporter", "json"])
        .current_dir(dir)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut names: Vec<String> = report["js"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|issue| ["dependencies", "unlisted"].map(|kind| issue[kind].as_array()))
        .flatten()
        .flatten()
        .map(|item| item["name"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    let warnings = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix("warning: ").map(str::to_owned))
        .filter(|line| !line.starts_with("Detected debug build"))
        .collect();
    (names, warnings)
}

fn depcheck(tool: &std::ffi::OsStr, dir: &Path) -> Vec<String> {
    let output = Command::new(tool)
        .arg("--json")
        .current_dir(dir)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let unused = report["dependencies"].as_array().unwrap();
    let missing = report["missing"].as_object().unwrap();
    let mut names: Vec<String> = unused
        .iter()
        .map(|name| name.as_str().unwrap().to_owned())
        .chain(missing.keys().cloned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_depcheck_config_is_followed_or_named() {
    let all = ["@x/a", "@x/b", "eslint-a", "eslint-b", "gone", "lone"];
    let without = |left_out: &[&str]| -> Vec<String> {
        all.iter()
            .filter(|name| !left_out.contains(name))
            .map(|name| (*name).to_owned())
            .collect()
    };
    let none: &[&str] = &[];
    for (file, text, left_out, warnings) in [
        ("a.txt", "", none, none),
        (
            ".depcheckrc",
            "ignores: [\"eslint-*\", \"@x/*\"]\n",
            &["eslint-a", "eslint-b", "@x/a", "@x/b"],
            none,
        ),
        (
            ".depcheckrc.json",
            "{\"ignores\":[\"*\"],\"json\":true}",
            &["eslint-a", "eslint-b", "lone", "gone"],
            none,
        ),
        (
            ".depcheckrc.yml",
            "ignores:\n  - \"{lone,gone}\"\nskip-missing: false\n",
            &["lone", "gone"],
            none,
        ),
        (".depcheckrc.yaml", "skipMissing: true\n", &["gone"], none),
        (
            "package.json",
            ",\"depcheck\":{\"ignores\":[\"lone\"]}",
            &["lone"],
            none,
        ),
        (
            ".depcheckrc",
            "ignore-patterns: [dist]\nignore-bin-package: false\n",
            none,
            &[".depcheckrc sets `ignore-patterns` for depcheck, which rasp does not read"],
        ),
        (
            ".depcheckrc",
            "ignores: [\"@(lone|used)\"]\n",
            none,
            &[
                ".depcheckrc ignores `@(lone|used)` for depcheck, a pattern that rasp does not follow",
            ],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let extra = if file == "package.json" { text } else { "" };
        std::fs::write(dir.path().join(file), text).unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            PACKAGE.replace("EXTRA", extra),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("index.js"),
            "require('used');\nrequire('gone');\n",
        )
        .unwrap();
        let (names, shown) = rasp(dir.path());
        assert_eq!(names, without(left_out), "{file} {text}");
        assert_eq!(shown, warnings, "{file} {text}");
        if let Some(tool) = std::env::var_os("RASP_PARITY_DEPCHECK").filter(|_| warnings.is_empty())
        {
            assert_eq!(names, depcheck(&tool, dir.path()), "{file} {text}");
        }
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("package.json"),
        PACKAGE.replace("EXTRA", ""),
    )
    .unwrap();
    std::fs::write(dir.path().join("knip.json"), "{}").unwrap();
    std::fs::write(dir.path().join(".depcheckrc"), "ignores: [lone]\n").unwrap();
    assert_eq!(
        rasp(dir.path()).1,
        [".depcheckrc sets up depcheck and is not read, because knip.json sets up knip"]
    );
}
