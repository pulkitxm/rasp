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
    assert!(first.contains("fixed 3 problems in 1 file"), "{first}");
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

#[test]
fn a_custom_match_beside_another_fix_is_fixed_in_the_same_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("rasp.toml"),
        r#"
[[custom]]
id = "end"
pattern = "(?m)old$"
message = "old"
replace = "new"

[[custom]]
id = "next"
pattern = "new"
message = "new"
replace = "last "
"#,
    )
    .unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "an old\u{200b}  \nold\n").unwrap();
    let out = check_fix(dir.path());
    let after = std::fs::read_to_string(&path).unwrap();
    assert_eq!(after, "an last\nlast\n", "{out}");
    assert!(!check_fix(dir.path()).contains("fixed"));
}

#[test]
fn every_rule_that_uncovers_another_settles_in_one_run() {
    for (text, fixed) in [
        ("a\u{200b} \u{2014} b \u{200b}\n\n \n", "a, b\n"),
        ("a\r\n\t\r\n \u{200b}\r\n", "a\n"),
        ("a \u{feff}", "a\n"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rasp.toml"), "preset = \"strict\"\n").unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, text).unwrap();
        let out = check_fix(dir.path());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), fixed, "{out}");
        assert!(!check_fix(dir.path()).contains("fixed"));
    }
}
