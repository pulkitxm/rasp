use std::path::Path;
use std::process::Command;

fn check_fix(dir: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--fix"])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn one_run_fixes_what_another_fix_uncovers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "a\n  \n\t\n").unwrap();
    let first = check_fix(dir.path());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\n", "{first}");
    assert!(first.contains("fixed 2 problems in 1 file"), "{first}");
    assert!(first.contains("no problems"), "{first}");
    let second = check_fix(dir.path());
    assert!(!second.contains("fixed"), "{second}");
}

#[test]
fn a_custom_replacement_is_applied_once() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("rasp.toml"),
        "[[custom]]\nid = \"grow\"\npattern = \"cat\"\nmessage = \"cat\"\nreplace = \"cats\"\n",
    )
    .unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "cat\n  \n").unwrap();
    let out = check_fix(dir.path());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "cats\n", "{out}");
}
