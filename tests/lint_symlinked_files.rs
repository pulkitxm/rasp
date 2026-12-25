#![cfg(unix)]

use std::process::Command;

#[test]
fn a_finding_in_a_symlinked_file_names_the_link() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("package")).unwrap();
    std::fs::write(dir.path().join("package/real.py"), "import os\n").unwrap();
    std::os::unix::fs::symlink("package/real.py", dir.path().join("link.py")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let paths: Vec<&str> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| found["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["link.py", "package/real.py"]);
}

#[test]
fn a_project_named_through_a_link_is_linted_with_its_own_config() {
    let dir = tempfile::tempdir().unwrap();
    let above = dir.path().canonicalize().unwrap();
    let (real, link) = (above.join("real"), above.join("link"));
    std::fs::create_dir_all(real.join(".git")).unwrap();
    std::fs::create_dir_all(real.join("src")).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    std::fs::write(
        real.join(".oxlintrc.json"),
        r#"{ "options": { "typeAware": false }, "rules": { "no-debugger": "error" } }"#,
    )
    .unwrap();
    std::fs::write(real.join("src/a.ts"), "debugger;\n").unwrap();
    for folder in [&real, &link] {
        for named in ["src/a.ts", "src", ""] {
            let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["lint", "--format", "json"])
                .arg(link.join(named))
                .current_dir(folder)
                .env("RASP_NO_CACHE", "1")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "{named:?} {said}");
            let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            let found = report["diagnostics"].as_array().unwrap();
            assert_eq!(found.len(), 1, "{named:?} {report}");
            assert_eq!(found[0]["path"], "src/a.ts", "{named:?}");
        }
    }
}
