#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

const DART: &str = r#"#!/bin/sh
echo run >> "$LOG"
together=
for arg in "$@"; do
  case "$arg" in --output=json) together=1 ;; esac
done
if [ -z "$together" ]; then sed 's/  */ /g'; exit; fi
for arg in "$@"; do
  case "$arg" in
    *broken.dart) ;;
    *.dart) printf '{"path":"%s","source":"%s\\n","selection":{"offset":-1,"length":-1}}\n' "$arg" "$(sed 's/  */ /g' "$arg")" ;;
  esac
done
"#;

#[test]
fn dart_files_take_few_runs_and_a_file_left_out_runs_alone() {
    let project = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let dart = tools.path().join("bin/dart");
    std::fs::create_dir_all(tools.path().join("bin")).unwrap();
    std::fs::write(tools.path().join("version"), "3.10.0\n").unwrap();
    std::fs::write(&dart, DART).unwrap();
    std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
    let folder = project.path().join("a b");
    std::fs::create_dir_all(&folder).unwrap();
    let mut names: Vec<String> = (0..100).map(|at| format!("{at}.dart")).collect();
    names.push("broken.dart".to_owned());
    for name in &names {
        std::fs::write(folder.join(name), "void  main() {}\n").unwrap();
    }
    let log = tools.path().join("runs");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(project.path())
        .env("RASP_DART", &dart)
        .env("RASP_NO_CACHE", "1")
        .env("RAYON_NUM_THREADS", "4")
        .env("LOG", &log)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    for name in &names {
        let text = std::fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(text, "void main() {}\n", "{name}");
    }
    let runs = std::fs::read_to_string(log).unwrap().lines().count();
    assert!(runs <= 12, "{runs}");
}
