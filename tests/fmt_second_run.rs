#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const COUNTING: &str = r#"#!/bin/sh
case "$*" in
*--version*) echo "rustfmt 1.9.0-stable" ;;
*) echo run >> "$STARTS"; cat ;;
esac
"#;

struct Project {
    dir: tempfile::TempDir,
    outside: tempfile::TempDir,
}

impl Project {
    fn new(manifest: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), manifest).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "fn a() {}\n").unwrap();
        let tool = outside.path().join("rustfmt");
        std::fs::write(&tool, COUNTING).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir, outside }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn starts(&self) -> usize {
        let log = self.outside.path().join("starts");
        drop(std::fs::remove_file(&log));
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "."])
            .current_dir(self.root())
            .env("RASP_CACHE_DIR", self.outside.path().join("cache"))
            .env("RASP_RUSTFMT", self.outside.path().join("rustfmt"))
            .env("STARTS", &log)
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        std::fs::read_to_string(log).map_or(0, |text| text.lines().count())
    }
}

const UNTIDY: &str = "[package]\nname=\"a\"\nversion   =   \"0.1.0\"\nedition=\"2021\"\n";

#[test]
fn tidying_a_config_in_the_first_run_keeps_what_the_run_learned() {
    let project = Project::new(UNTIDY);
    assert!(project.starts() > 0);
    let manifest = std::fs::read_to_string(project.root().join("Cargo.toml")).unwrap();
    assert_ne!(manifest, UNTIDY);
    assert_eq!(project.starts(), 0);
}

#[test]
fn a_changed_value_in_a_config_formats_the_files_again() {
    let project = Project::new(UNTIDY);
    assert!(project.starts() > 0);
    let manifest = project.root().join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(manifest, text.replace("2021", "2024")).unwrap();
    assert!(project.starts() > 0);
}

#[test]
fn a_comment_in_another_config_formats_the_files_again() {
    let project = Project::new(UNTIDY);
    let config = project.root().join("rustfmt.toml");
    std::fs::write(&config, "").unwrap();
    assert!(project.starts() > 0);
    std::fs::write(config, "# for this folder\n").unwrap();
    assert!(project.starts() > 0);
}
