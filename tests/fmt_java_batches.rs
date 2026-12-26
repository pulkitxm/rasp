#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

fn fmt(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(folder)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    let said = String::from_utf8_lossy(&output.stderr) + String::from_utf8_lossy(&output.stdout);
    said.into_owned()
}

#[test]
fn many_files_are_split_over_the_cores_and_a_broken_one_is_named_alone() {
    let project = tempfile::tempdir().unwrap();
    let folder = project.path().join("with space");
    std::fs::create_dir_all(&folder).unwrap();
    let names: Vec<String> = (0..200)
        .map(|at| format!("C{at}.java"))
        .chain(["Broken.java".to_owned()])
        .collect();
    let broken = "class Broken {";
    for name in &names {
        let text = if name == "Broken.java" {
            broken
        } else {
            "class A {int a ;}\n"
        };
        std::fs::write(folder.join(name), text).unwrap();
    }
    let output = fmt(project.path(), &["."]);
    let said = said(&output);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("Broken.java"), "{said}");
    let failed: Vec<&str> = said
        .lines()
        .filter(|line| line.starts_with("failed "))
        .collect();
    assert_eq!(failed.len(), 1, "{said}");
    assert!(
        failed[0].starts_with("failed with space/Broken.java"),
        "{said}"
    );
    assert!(said.contains("formatted 200 files, 1 file could"), "{said}");
    for name in &names {
        let want = if name == "Broken.java" {
            broken
        } else {
            "class A {\n  int a;\n}\n"
        };
        assert_eq!(
            std::fs::read_to_string(folder.join(name)).unwrap(),
            want,
            "{name}"
        );
    }
}

#[test]
fn a_broken_file_is_named_whatever_its_name_holds() {
    let project = tempfile::tempdir().unwrap();
    for names in [
        ["a.java", "b:3.java"],
        ["a.java", "a.java:3.java"],
        ["a.java", "b\nc.java"],
    ] {
        let folder = project.path().join(names[1]);
        std::fs::create_dir_all(&folder).unwrap();
        for name in names {
            std::fs::write(folder.join(name), "class A {").unwrap();
        }
        let output = fmt(&folder, &["--check", "."]);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains("2 files could not be formatted"), "{said}");
    }
}
