#![cfg(feature = "sql")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const WRONG_CASE: &str = "SELECT a from b;\n";
const FORMATTED: &str = "SELECT a FROM b;\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    for (path, text) in files {
        write(&root, path, text);
    }
    (dir, root)
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap()
}

fn rasp(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let home = dir.ancestors().find(|dir| dir.join("home").is_dir());
    let home = home.unwrap().join("home");
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("RASP_NO_CACHE", "1")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = [stdout, stderr].map(|text| String::from_utf8_lossy(&text).into_owned());
    (status.code(), text.concat())
}

#[test]
fn every_folder_keeps_its_own_sqruff_settings() {
    let (_dir, root) = project(&[]);
    let policies = [
        ("upper", "SELECT a FROM b;\n"),
        ("lower", "select a from b;\n"),
        ("capitalise", "Select a From b;\n"),
    ];
    let folders: Vec<_> = (0..40)
        .map(|index| format!("folder {index}"))
        .zip(policies.iter().cycle())
        .collect();
    for (index, (folder, (policy, _))) in folders.iter().enumerate() {
        let settings = format!(
            "[sqruff]\nmax_line_length = {}\n[sqruff:rules:capitalisation.keywords]\ncapitalisation_policy = {policy}\n",
            60 + index
        );
        write(&root, &format!("{folder}/.sqruff"), &settings);
        for file in ["a.sql", "b.sql"] {
            write(&root, &format!("{folder}/{file}"), "Select a from b;\r\n");
        }
    }

    let (code, text) = rasp(&root, &["fmt"]);
    assert_eq!(code, Some(0), "{text}");
    for (folder, (policy, expected)) in &folders {
        for file in ["a.sql", "b.sql"] {
            let text = read(&root, &format!("{folder}/{file}"));
            assert_eq!(
                text,
                expected.replace('\n', "\r\n"),
                "{folder}/{file} with {policy}"
            );
        }
    }
    let (code, text) = rasp(&root, &["fmt", "--check"]);
    assert_eq!(code, Some(0), "{text}");
}

#[test]
fn a_large_file_whose_settings_cannot_be_used_is_named() {
    let large = WRONG_CASE.repeat(1500);
    for wrong in ["templater = jinja", "rules = ZZ99"] {
        let (_dir, root) = project(&[
            ("sub/.sqruff", &format!("[sqruff]\n{wrong}\n")),
            ("sub/a.sql", &large),
        ]);
        for (command, expected) in [(&["fmt"][..], 2), (&["fmt", "--check"], 2), (&["lint"], 0)] {
            let (code, text) = rasp(&root, command);
            assert_eq!(code, Some(expected), "{command:?} with {wrong}: {text}");
            let text = text.replace('\\', "/");
            assert!(text.contains("sub/a.sql"), "{command:?}: {text}");
            assert_eq!(read(&root, "sub/a.sql"), large, "{command:?}");
        }
    }
}

#[test]
fn rules_named_in_a_file_replace_wrong_rules_of_its_folder() {
    let (_dir, root) = project(&[
        ("sub/.sqruff", "[sqruff]\nrules = ZZ99\n"),
        ("sub/a.sql", &format!("-- sqruff:rules:CP01\n{WRONG_CASE}")),
        ("z/a.sql", WRONG_CASE),
    ]);
    let (code, text) = rasp(&root, &["lint"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("CP01"), "{text}");
    assert!(!text.contains("ZZ99"), "{text}");

    let (_, text) = rasp(&root, &["lint", "--fix"]);
    assert_eq!(
        read(&root, "sub/a.sql"),
        format!("-- sqruff:rules:CP01\n{FORMATTED}"),
        "{text}"
    );
    assert_eq!(read(&root, "z/a.sql"), FORMATTED, "{text}");
}

#[test]
fn settings_of_the_working_folder_do_not_touch_files_elsewhere() {
    let (_dir, root) = project(&[("here/.sqruff", "[sqruff\nx"), ("sub/a.sql", WRONG_CASE)]);
    let (code, text) = rasp(&root.join("here"), &["fmt", "../sub/a.sql"]);
    assert_eq!(code, Some(0), "{text}");
    assert_eq!(read(&root, "sub/a.sql"), FORMATTED);
}

#[test]
#[cfg(target_os = "linux")]
fn settings_are_found_in_a_folder_whose_name_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt as _;

    let (_dir, root) = project(&[]);
    let folder = root.join(std::ffi::OsStr::from_bytes(b"n\xff"));
    std::fs::create_dir_all(&folder).unwrap();
    let settings = "[sqruff:rules:capitalisation.keywords]\ncapitalisation_policy = lower\n";
    std::fs::write(folder.join(".sqruff"), settings).unwrap();
    std::fs::write(folder.join("a.sql"), FORMATTED).unwrap();
    let (code, text) = rasp(&root, &["lint"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("CP01"), "{text}");
}
