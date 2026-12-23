#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Command;

struct Project {
    dir: tempfile::TempDir,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("repo/.git")).unwrap();
        let project = Self { dir };
        for name in ["clang-format", "shfmt", "rustfmt"] {
            let path = project.path(name);
            let log = project.path("log");
            let text = format!(
                "#!/bin/sh\necho \"$* $PWD\" >> '{}'\nexec cat\n",
                log.display()
            );
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        project
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.path("repo").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn formatted(&self, target: &str) -> Vec<&'static str> {
        self.formatted_with(target, "home")
    }

    fn formatted_with(&self, target: &str, config_home: &str) -> Vec<&'static str> {
        let log = self.path("log");
        std::fs::write(&log, "").unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--check", target])
            .current_dir(self.path("repo"))
            .env("RASP_CLANG_FORMAT", self.path("clang-format"))
            .env("RASP_SHFMT", self.path("shfmt"))
            .env("RASP_RUSTFMT", self.path("rustfmt"))
            .env("XDG_CONFIG_HOME", self.path(config_home))
            .env("RASP_CACHE_DIR", self.path("cache"))
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let log = std::fs::read_to_string(log).unwrap();
        let folders = ["left", "right"];
        folders
            .into_iter()
            .filter(|folder| log.contains(&format!("/{folder}")))
            .collect()
    }
}

fn only_files_below_a_changed_config_are_formatted_again(file: &str, name: &str) {
    let project = Project::new();
    for folder in ["left", "right"] {
        project.write(&format!("{folder}/{file}"), "a\n");
    }
    let config = |folder: &str, text: &str| project.write(&format!("{folder}{name}"), text);
    config("right/", "# one\n");
    assert_eq!(project.formatted("."), ["left", "right"]);
    for target in [
        "left".to_owned(),
        format!("left/{file}"),
        "right".to_owned(),
        ".".to_owned(),
    ] {
        assert!(project.formatted(&target).is_empty(), "{target}");
    }
    config("right/", "# two\n");
    assert_eq!(project.formatted("left"), [""; 0]);
    assert_eq!(project.formatted("."), ["right"]);
    assert_eq!(project.formatted("."), [""; 0]);
    config("", "# three\n");
    assert_eq!(project.formatted("."), ["left", "right"]);
    std::fs::remove_file(project.path("repo/right").join(name)).unwrap();
    assert_eq!(project.formatted("."), ["right"]);
}

#[test]
fn a_nested_clang_format_config_counts_only_for_the_files_below_it() {
    only_files_below_a_changed_config_are_formatted_again("a.c", ".clang-format");
}

#[test]
fn a_nested_editorconfig_counts_only_for_the_shell_scripts_below_it() {
    only_files_below_a_changed_config_are_formatted_again("a.sh", ".editorconfig");
}

#[test]
fn a_nested_rustfmt_config_counts_only_for_the_files_below_it() {
    only_files_below_a_changed_config_are_formatted_again("a.rs", "rustfmt.toml");
}

#[test]
fn a_manifest_counts_only_with_its_edition_and_for_its_own_package() {
    let project = Project::new();
    let manifest = |version: &str, edition: &str| {
        let package = format!("[package]\nversion = \"{version}\"\nedition = \"{edition}\"\n");
        project.write("right/Cargo.toml", &package);
    };
    manifest("1.0.0", "2021");
    for folder in ["left", "right/src"] {
        project.write(&format!("{folder}/a.rs"), "a\n");
    }
    assert_eq!(project.formatted("."), ["left", "right"]);
    manifest("1.0.1", "2021");
    assert_eq!(project.formatted("."), [""; 0]);
    manifest("1.0.1", "2024");
    assert_eq!(project.formatted("."), ["right"]);
}

#[test]
fn a_changed_global_shfmt_config_formats_every_script_again() {
    let project = Project::new();
    project.write("left/a.sh", "a\n");
    assert_eq!(project.formatted("."), ["left"]);
    assert_eq!(project.formatted("."), [""; 0]);
    std::fs::create_dir_all(project.path("home/shfmt")).unwrap();
    std::fs::write(project.path("home/shfmt/editorconfig"), "root = true\n").unwrap();
    assert_eq!(project.formatted("."), ["left"]);
    assert_eq!(project.formatted("."), [""; 0]);
    assert_eq!(project.formatted_with(".", "other"), ["left"]);
}
