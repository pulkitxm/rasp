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
