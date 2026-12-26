use std::path::Path;
use std::process::{Command, Output};

const WITH_SPACES: &str = "text  \n";

fn fix(root: &Path, cache: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--fix"])
        .current_dir(root)
        .env("RASP_CACHE_DIR", cache)
        .output()
        .unwrap()
}

fn lock(path: &Path) -> bool {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(path, permissions).unwrap();
    std::fs::OpenOptions::new().write(true).open(path).is_err()
}

#[test]
fn a_fix_that_cannot_be_saved_is_named_and_the_finding_stays() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let cache = dir.path().join("cache");
    std::fs::create_dir_all(&root).unwrap();
    let locked = root.join("locked.txt");
    std::fs::write(&locked, WITH_SPACES).unwrap();
    if !lock(&locked) {
        return;
    }
    std::fs::write(root.join("plain.txt"), WITH_SPACES).unwrap();
    for run in ["cold", "warm"] {
        let output = fix(&root, &cache);
        let said = String::from_utf8_lossy(&output.stderr);
        let found = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(2), "{run}: {said}{found}");
        assert!(
            said.contains("cannot write") && said.contains("locked.txt"),
            "{run}: {said}"
        );
        assert!(!said.contains("plain.txt"), "{run}: {said}");
        assert!(found.contains("locked.txt"), "{run}: {found}");
        assert_eq!(std::fs::read_to_string(&locked).unwrap(), WITH_SPACES);
        assert_eq!(
            std::fs::read_to_string(root.join("plain.txt")).unwrap(),
            "text\n"
        );
    }
}

#[test]
fn a_python_fix_that_cannot_be_saved_is_named_whatever_rules_are_on() {
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked.py");
    let text = "import os\n";
    std::fs::write(dir.path().join("ruff.toml"), "lint.select = [\"F401\"]\n").unwrap();
    std::fs::write(&locked, text).unwrap();
    if !lock(&locked) {
        return;
    }
    for how in ["--fix", "--fix-only"] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", how])
            .current_dir(dir.path())
            .env("RASP_CACHE_DIR", dir.path().join("cache"))
            .output()
            .unwrap();
        let said = [output.stdout, output.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert!(!output.status.success(), "{how}: {said}");
        assert!(said.contains("locked.py"), "{how}: {said}");
        assert_eq!(std::fs::read_to_string(&locked).unwrap(), text);
    }
}

#[test]
fn a_layout_that_cannot_be_saved_is_counted_as_failed() {
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked.json");
    std::fs::write(&locked, "{\"a\":1}\n").unwrap();
    if !lock(&locked) {
        return;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let found = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(found.contains("locked.json"), "{found}");
    assert!(
        found.contains("✗ formatted 0 files, 1 file could not be formatted"),
        "{found}"
    );
}
