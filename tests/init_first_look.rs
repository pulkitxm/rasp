use std::fs;
use std::path::Path;
use std::process::Command;

fn init(root: &Path) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("init")
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    (output.status.code(), shown)
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

#[test]
fn a_clean_project_is_told_so() {
    let dir = project(&[("a.txt", "fine\n")]);
    let (code, shown) = init(dir.path());
    assert_eq!(code, Some(0), "{shown}");
    assert!(shown.contains("`rasp` finds no problems here\n"), "{shown}");
}

#[test]
fn a_project_with_problems_gets_a_short_list_with_the_errors_first() {
    let dir = project(&[
        ("a.json", "{\n"),
        ("b.txt", &"trailing  \n".repeat(1200)),
        ("c.txt", "no newline at the end"),
    ]);
    let (code, shown) = init(dir.path());
    assert_eq!(code, Some(0), "{shown}");
    let expected = "\
`rasp` finds 1 error and 1,201 warnings here:
  json-syntax: 1 error
  trailing-whitespace: 1,200 warnings
  final-newline: 1 warning
`rasp --fix` fixes 1,201 of them; run `rasp` to see each one
";
    assert!(shown.contains(expected), "{shown}");
    let untouched = fs::read_to_string(dir.path().join("c.txt")).unwrap();
    assert_eq!(untouched, "no newline at the end");
}

#[test]
fn rules_that_the_project_turned_off_are_not_counted() {
    let dir = project(&[
        ("a.txt", "trailing  \n"),
        ("rasp.toml", "[rules]\ntrailing-whitespace = \"off\"\n"),
    ]);
    let (code, shown) = init(dir.path());
    assert_eq!(code, Some(0), "{shown}");
    assert!(shown.contains("`rasp` finds no problems here\n"), "{shown}");
}
