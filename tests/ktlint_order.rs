#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const WRITES_DOWN_ITS_FILES: &str = r#"#!/bin/sh
for option in "$@"; do
  case "$option" in
  --reporter=json,output=*) report=${option#--reporter=json,output=} ;;
  *.kt) echo "$option" >> "$KTLINT_FILES" ;;
  esac
done
[ -n "$report" ] || exit 0
echo '[]' > "$report"
"#;

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
}

fn order(args: &[&str]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (name, lines) in [("A.kt", 1), ("B.kt", 30), ("C.kt", 30), ("D.kt", 200)] {
        write(&dir.path().join(name), &"class Name\n".repeat(lines));
    }
    write(&tools.path().join("ktlint"), "");
    let java = tools.path().join("java");
    write(&java, WRITES_DOWN_ITS_FILES);
    std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    let files = tools.path().join("files");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir.path())
        .env("RASP_JAVA", &java)
        .env("RASP_KTLINT", tools.path().join("ktlint"))
        .env("RASP_NO_CACHE", "1")
        .env("KTLINT_FILES", &files)
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let given = std::fs::read_to_string(files).unwrap_or_else(|error| panic!("{error}{output:?}"));
    given.lines().map(ToOwned::to_owned).collect()
}

#[test]
fn ktlint_is_given_the_largest_files_first() {
    for args in [&["lint", "."][..], &["fmt", "--check", "."]] {
        assert_eq!(order(args), ["D.kt", "B.kt", "C.kt", "A.kt"], "{args:?}");
    }
}
