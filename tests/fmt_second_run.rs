#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const COUNTING: &str = r#"#!/bin/sh
case "$*" in *-version*) exit 0 ;; esac
echo run >> "$STARTS"
for word; do
  case "$word" in
  --reporter=json,output=*) echo '[]' > "${word#--reporter=json,output=}" ;;
  esac
done
"#;

struct Project {
    dir: tempfile::TempDir,
    outside: tempfile::TempDir,
    formatter: PathBuf,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let formatter = outside.path().join("java");
        std::fs::write(&formatter, COUNTING).unwrap();
        std::fs::set_permissions(&formatter, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            dir,
            outside,
            formatter,
        }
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
            .env("RASP_JAVA", &self.formatter)
            .env("RASP_KTLINT", &self.formatter)
            .env("STARTS", &log)
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        std::fs::read_to_string(log).map_or(0, |text| text.lines().count())
    }

    fn learned(&self) -> Vec<u8> {
        std::fs::read_dir(self.outside.path().join("cache/results"))
            .unwrap()
            .map(|entry| entry.unwrap().path().join("fmt-rustfmt/results.bin"))
            .find_map(|table| std::fs::read(table).ok())
            .unwrap()
    }
}

const UNTIDY: &str = "[package]\nname=\"a\"\nversion   =   \"0.1.0\"\nedition=\"2021\"\n";
const SORTED_IN_2021: &str = "use a::{a, B};\n";
const SORTED_IN_2024: &str = "use a::{B, a};\n";

#[test]
fn tidying_a_config_in_the_first_run_keeps_what_the_run_learned() {
    let project = Project::new(&[("Cargo.toml", UNTIDY), ("lib.rs", SORTED_IN_2021)]);
    _ = project.starts();
    let manifest = std::fs::read_to_string(project.root().join("Cargo.toml")).unwrap();
    assert_ne!(manifest, UNTIDY);
    let learned = project.learned();
    _ = project.starts();
    assert_eq!(project.learned(), learned);
}

#[test]
fn a_changed_value_in_a_config_formats_the_files_again() {
    let project = Project::new(&[("Cargo.toml", UNTIDY), ("lib.rs", SORTED_IN_2021)]);
    let source = project.root().join("lib.rs");
    _ = project.starts();
    assert_eq!(std::fs::read_to_string(&source).unwrap(), SORTED_IN_2021);
    let manifest = project.root().join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(manifest, text.replace("2021", "2024")).unwrap();
    _ = project.starts();
    assert_eq!(std::fs::read_to_string(source).unwrap(), SORTED_IN_2024);
}

#[test]
fn a_comment_in_another_config_formats_the_files_again() {
    let project = Project::new(&[("a.kt", "val a = 1\n"), (".editorconfig", "")]);
    assert!(project.starts() > 0);
    assert_eq!(project.starts(), 0);
    let config = project.root().join(".editorconfig");
    std::fs::write(config, "# for this folder\n").unwrap();
    assert!(project.starts() > 0);
}
