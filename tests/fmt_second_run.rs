use std::path::Path;
use std::process::Command;

struct Project {
    dir: tempfile::TempDir,
    outside: tempfile::TempDir,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        Self { dir, outside }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn format(&self) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "."])
            .current_dir(self.root())
            .env("RASP_CACHE_DIR", self.outside.path().join("cache"))
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    fn learned(&self, engine: &str) -> Vec<u8> {
        std::fs::read_dir(self.outside.path().join("cache/results"))
            .unwrap()
            .map(|entry| entry.unwrap().path().join(engine).join("results.bin"))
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
    project.format();
    let manifest = std::fs::read_to_string(project.root().join("Cargo.toml")).unwrap();
    assert_ne!(manifest, UNTIDY);
    let learned = project.learned("fmt-rustfmt");
    project.format();
    assert_eq!(project.learned("fmt-rustfmt"), learned);
}

#[test]
fn a_changed_value_in_a_config_formats_the_files_again() {
    let project = Project::new(&[("Cargo.toml", UNTIDY), ("lib.rs", SORTED_IN_2021)]);
    let source = project.root().join("lib.rs");
    project.format();
    assert_eq!(std::fs::read_to_string(&source).unwrap(), SORTED_IN_2021);
    let manifest = project.root().join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(manifest, text.replace("2021", "2024")).unwrap();
    project.format();
    assert_eq!(std::fs::read_to_string(source).unwrap(), SORTED_IN_2024);
}

#[test]
fn a_comment_in_another_config_formats_the_files_again() {
    let project = Project::new(&[("a.kt", "val a = 1\n"), (".editorconfig", "")]);
    project.format();
    let learned = project.learned("fmt-ktlint");
    project.format();
    assert_eq!(project.learned("fmt-ktlint"), learned);
    let config = project.root().join(".editorconfig");
    std::fs::write(config, "# for this folder\n").unwrap();
    project.format();
    assert_ne!(project.learned("fmt-ktlint"), learned);
}
