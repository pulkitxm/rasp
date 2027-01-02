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

#[test]
fn folders_that_link_to_each_other_are_walked_to_an_end_and_read_once() {
    let top = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..14).map(|at| format!("p{at}")).collect();
    for root in ["repo", "old"] {
        for name in &names {
            let folder = top.path().join(root).join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("a.js"), "debugger;\n").unwrap();
            for other in names.iter().filter(|other| *other != name) {
                let link = folder.join(format!("to-{other}"));
                std::os::unix::fs::symlink(format!("../{other}"), link).unwrap();
            }
        }
    }
    let repo = top.path().join("repo");
    let proto = "syntax = \"proto3\";\npackage a.v1;\nmessage A { string x = 1; }\n";
    for root in ["repo", "old"] {
        let folder = top.path().join(root).join("a/v1");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.proto"), proto).unwrap();
    }
    let settings = "[lint.protobuf]\nagainst = \"../old\"\n";
    std::fs::write(repo.join("rasp.toml"), settings).unwrap();
    let run = |program: &str, args: &[&str]| {
        let mut child = Command::new(program)
            .args(args)
            .current_dir(&repo)
            .env("RASP_NO_DAEMON", "1")
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .stdout(std::fs::File::create(top.path().join("said")).unwrap())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let started = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            if started.elapsed() > std::time::Duration::from_mins(1) {
                child.kill().unwrap();
                _ = child.wait().unwrap();
                panic!("{args:?} did not come to an end");
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::fs::read_to_string(top.path().join("said")).unwrap()
    };
    drop(run("git", &["init", "-q"]));
    let rasp = env!("CARGO_BIN_EXE_rasp");
    let said = run(rasp, &["lint"]);
    assert_eq!(
        said.matches("oxlint/eslint/no-debugger").count(),
        14,
        "{said}"
    );
    assert!(said.contains("14 warnings in 14 files"), "{said}");
    assert!(run(rasp, &["doctor"]).contains("no-debugger"));
}
