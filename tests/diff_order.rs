use std::path::{MAIN_SEPARATOR_STR, Path};
use std::process::Command;

const FILES: usize = 60;
const RUNS: usize = 5;

fn files_in_the_diff(project: &Path, args: &[&str]) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(project)
        .env("RASP_CACHE_DIR", project.join("own-cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    said.lines()
        .filter_map(|line| line.strip_prefix("--- "))
        .map(|file| file.replace(MAIN_SEPARATOR_STR, "/"))
        .collect()
}

#[test]
fn a_diff_names_the_files_in_the_same_order_every_time() {
    let project = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let file = project.path().join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write("rasp.toml", "");
    let mut names: Vec<String> = (0..FILES)
        .map(|at| format!("part{}/file{at:02}.py", at % 4))
        .collect();
    names.sort();
    for (at, name) in names.iter().enumerate() {
        let lines = if at % 7 == 0 { 400 } else { 1 };
        write(
            name,
            &format!("import os\n{}", "value  =  1\n".repeat(lines)),
        );
    }
    for args in [&["lint", "--diff"][..], &["fmt", "--diff"]] {
        for _ in 0..RUNS {
            assert_eq!(files_in_the_diff(project.path(), args), names, "{args:?}");
        }
    }
}

#[test]
fn every_error_of_a_file_that_is_no_python_has_its_place() {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    std::fs::write(project.path().join("a.py"), "x = 1 2 3\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--diff", "--no-cache"])
        .current_dir(project.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    for place in ["a.py:1:7: ", "a.py:1:9: "] {
        assert_eq!(said.matches(place).count(), 1, "{place}: {said}");
    }
}

#[cfg(unix)]
#[test]
fn a_reader_that_stops_early_is_no_error() {
    use std::io::Read as _;

    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("rasp.toml"), "").unwrap();
    let imports: Vec<String> = (0..200)
        .map(|at| format!("import sys as a_long_name_for_a_module_{at}"))
        .collect();
    let imports = imports.join("\n");
    for at in 0..FILES {
        std::fs::write(project.path().join(format!("file{at}.py")), &imports).unwrap();
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--diff", "--no-cache"])
        .current_dir(project.path())
        .env_remove("GITHUB_ACTIONS")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut start = [0; 4];
    child.stdout.take().unwrap().read_exact(&mut start).unwrap();
    assert_eq!(&start, b"--- ");
    let output = child.wait_with_output().unwrap();
    assert!(output.stderr.is_empty(), "{output:?}");
}
