use std::path::Path;
use std::process::Command;

const KEPT: &[(&str, &str)] = &[
    (
        "resource /* why */ \"a\" \"b\" {\n  x=1\n}\n",
        "resource /* why */ \"a\" \"b\" {\n  x = 1\n}\n",
    ),
    (
        "resource \"a\" /* why */ \"b\" {\n  x=1\n}\n",
        "resource \"a\" /* why */ \"b\" {\n  x = 1\n}\n",
    ),
    (
        "resource \"a\" \"b\" /* why */ {\n  x=1 # one\n}\n",
        "resource \"a\" \"b\" /* why */ {\n  x = 1 # one\n}\n",
    ),
    (
        "variable \"v\" {\n  type=\"string\" // two\n}\n",
        "variable \"v\" {\n  type = string // two\n}\n",
    ),
    ("a=\"${b}\"", "a = b"),
];

fn fmt(root: &Path) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), printed)
}

#[test]
fn comments_in_a_block_header_stay() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    for (at, (source, _)) in KEPT.iter().enumerate() {
        std::fs::write(project.path().join(format!("{at}.tf")), source).unwrap();
    }
    let (code, printed) = fmt(project.path());
    assert_eq!(code, Some(0), "{printed}");
    for (at, (_, want)) in KEPT.iter().enumerate() {
        let text = std::fs::read_to_string(project.path().join(format!("{at}.tf")));
        assert_eq!(text.unwrap(), *want);
    }
}

const NOT_FORMATTED: &[(&str, &str)] = &[
    (
        "resource \"a\" \"b\" /* why */ {\n  x=1 # one\n}\n",
        "resource \"a\" \"b\" /* why */ {\n  x = 1 # one\n}\n",
    ),
    (
        "variable \"v\" {\n  type=\"string\" // two\n}\n",
        "variable \"v\" {\n  type = string // two\n}\n",
    ),
    ("a=\"${b}\"", "a = b"),
];

fn official(name: &str) -> bool {
    let found = std::env::var_os(name).is_some();
    assert!(
        found || std::env::var_os("CI").is_none(),
        "{name} must point at the official tool in CI"
    );
    found
}

#[test]
fn a_comment_terraform_keeps_does_not_stop_the_file() {
    if !official("RASP_PARITY_TERRAFORM") {
        return;
    }
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    for (at, (source, _)) in NOT_FORMATTED.iter().enumerate() {
        std::fs::write(project.path().join(format!("{at}.tf")), source).unwrap();
    }
    let (code, printed) = fmt(project.path());
    assert_eq!(code, Some(0), "{printed}");
    for (at, (_, want)) in NOT_FORMATTED.iter().enumerate() {
        let text = std::fs::read_to_string(project.path().join(format!("{at}.tf")));
        assert_eq!(text.unwrap(), *want);
    }
}
