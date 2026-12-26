use std::path::{Path, PathBuf};
use std::process::Command;

fn rasp(project: &Path, args: &[&str], env: &[(&str, PathBuf)]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(project)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", project.join("../cache"))
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .envs(env.iter().map(|(key, value)| (key, value)))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    (output.status.code(), said.into_owned())
}

fn project(folder: &Path, name: &str, text: &str) {
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    std::fs::write(folder.join(name), text).unwrap();
}

#[cfg(unix)]
fn tool(folder: &Path, text: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = folder.join("tool");
    std::fs::write(&path, format!("#!/bin/sh\n{text}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(target_os = "linux")]
fn unreadable_folder(root: &Path) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;
    root.join(std::ffi::OsStr::from_bytes(b"folder\xe9 \xff"))
}

#[test]
fn python_is_linted_and_formatted_below_a_folder_with_a_dollar_sign() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("cost $x ${HOME} $$");
    project(&folder, "a.py", "import os\nx=1\n");
    let cache = [("RASP_CACHE_DIR", folder.join("cache"))];
    let (code, said) = rasp(&folder, &["lint"], &cache);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("ruff/F401"), "{said}");
    let (code, said) = rasp(&folder, &["fmt"], &cache);
    assert_eq!(code, Some(0), "{said}");
    let formatted = std::fs::read_to_string(folder.join("a.py")).unwrap();
    assert_eq!(formatted, "import os\n\nx = 1\n");
    let kept = folder.join("cache/ruff");
    assert!(
        kept.is_dir(),
        "{:?}",
        std::fs::read_dir(folder.join("cache"))
    );
}

#[cfg(target_os = "linux")]
#[test]
fn findings_below_a_folder_that_is_not_text_keep_their_short_path() {
    let dir = tempfile::tempdir().unwrap();
    let folder = unreadable_folder(dir.path());
    project(&folder, "a.py", "import os\n");
    let (code, said) = rasp(&folder, &["lint"], &[]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("ruff/F401"), "{said}");
    assert!(said.lines().any(|line| line == "a.py"), "{said}");
}

#[cfg(target_os = "linux")]
#[test]
fn java_is_formatted_below_a_folder_that_is_not_text() {
    let dir = tempfile::tempdir().unwrap();
    let folder = unreadable_folder(dir.path());
    project(&folder, "A.java", "class a;\n");
    let program = tool(
        dir.path(),
        "here=$(pwd -P)\n[ \"$(printf %s \"$here\" | LC_ALL=C tr -d '\\200-\\377')\" = \"$here\" ] || exit 1\nfor file in \"$@\"; do\n  case \"$file\" in\n    -*) ;;\n    *) sed -i 's/a;/a ;/' \"$file\" || exit 1 ;;\n  esac\ndone\n",
    );
    project(&folder.join("b"), "B.java", "class a;\n");
    std::fs::remove_dir(folder.join("b/.git")).unwrap();
    let (code, said) = rasp(&folder, &["fmt"], &[("RASP_GOOGLE_JAVA_FORMAT", program)]);
    assert_eq!(code, Some(0), "{said}");
    for name in ["A.java", "b/B.java"] {
        let formatted = std::fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(formatted, "class a ;\n", "{name}: {said}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn php_is_linted_below_a_folder_that_is_not_text() {
    let dir = tempfile::tempdir().unwrap();
    let folder = unreadable_folder(dir.path());
    project(&folder, "a.php", "<?php\necho 1;\n");
    std::fs::write(folder.join("mago.toml"), "").unwrap();
    let mago = tool(
        dir.path(),
        r#"[ -f a.php ] && [ -f mago.toml ] || exit 3
here="$(pwd -P)/a.php"
printf '{"issues":[{"level":"Error","code":"slip","message":"a slip","notes":[],"help":"","annotations":[{"message":"","kind":"Primary","span":{"file_id":{"name":"a.php","path":"%s","size":14,"file_type":"Host"},"start":{"offset":6,"line":1,"column":0},"end":{"offset":10,"line":1,"column":4}}}],"edits":[]}]}' "$here"
exit 1
"#,
    );
    let (code, said) = rasp(&folder, &["lint"], &[("RASP_MAGO", mago)]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("mago/slip"), "{said}");
    assert!(said.lines().any(|line| line == "a.php"), "{said}");
}

#[cfg(unix)]
#[test]
fn clang_tidy_is_understood_below_a_folder_with_a_line_break() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap().join("two\nlines");
    project(&folder, "a.c", "int main(void) { return 0; }\n");
    let tidy = tool(
        dir.path(),
        "echo \"$(pwd -P)/a.c:1:5: warning: a slip [bugprone-slip]\"\n",
    );
    let (code, said) = rasp(&folder, &["lint"], &[("RASP_CLANG_TIDY", tidy)]);
    assert!(said.contains("clang-tidy/bugprone-slip"), "{said}");
    assert!(said.lines().any(|line| line == "a.c"), "{said}");
    assert_ne!(code, Some(2), "{said}");
}
