use std::path::{Path, PathBuf};
use std::process::Command;

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (name, text) in files {
        std::fs::write(root.join(name), text).unwrap();
    }
    (dir, root)
}

fn fmt(root: &Path, extra: &[(&str, &Path)]) -> String {
    let cache = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(root)
        .env("RASP_CACHE_DIR", cache.path())
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .envs(extra.iter().copied())
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

const UNFORMATTED: &str = "fn  main( ){\nlet a=1;\n}\n";

#[test]
fn a_file_that_does_not_parse_is_named_and_the_rest_of_its_batch_is_formatted() {
    let names: Vec<String> = (0..40).map(|n| format!("f{n}.rs")).collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| {
            let text = if name == "f7.rs" {
                "fn {{{ let\n"
            } else {
                UNFORMATTED
            };
            (name.as_str(), text)
        })
        .collect();
    let (_dir, root) = project(&files);
    let printed = fmt(&root, &[]);
    for (name, before) in files {
        let after = std::fs::read_to_string(root.join(name)).unwrap();
        if name == "f7.rs" {
            assert_eq!(after, before);
            assert!(printed.contains(name), "{printed}");
        } else {
            assert_eq!(
                after, "fn main() {\n    let a = 1;\n}\n",
                "{name}\n{printed}"
            );
            assert!(!printed.contains(&format!("{name}:")), "{printed}");
        }
    }
}

#[test]
fn a_config_above_the_temporary_directory_is_not_applied() {
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::write(elsewhere.path().join("rustfmt.toml"), "tab_spaces = 8\n").unwrap();
    let temporary = elsewhere.path().join("tmp");
    std::fs::create_dir_all(&temporary).unwrap();
    let (_dir, root) = project(&[("a.rs", UNFORMATTED), ("b.rs", UNFORMATTED)]);
    let printed = fmt(
        &root,
        &[
            ("TMPDIR", &temporary),
            ("TMP", &temporary),
            ("TEMP", &temporary),
        ],
    );
    for name in ["a.rs", "b.rs"] {
        assert_eq!(
            std::fs::read_to_string(root.join(name)).unwrap(),
            "fn main() {\n    let a = 1;\n}\n",
            "{printed}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_file_edited_while_its_batch_runs_keeps_the_edit() {
    use std::os::unix::fs::PermissionsExt as _;

    let before = "void main( ){}\n";
    let (_dir, root) = project(&[("a.dart", before), ("b.dart", before)]);
    let tools = tempfile::tempdir().unwrap();
    let fake = tools.path().join("dart");
    let script = r#"#!/bin/sh
case "$*" in *a.dart*) echo 'void edited() {}' > 'EDITED' ;; esac
case "$2" in
  --output=json)
    for file; do
      case "$file" in *.dart) printf '{"path":"%s","source":"void main() {}\\n"}\n' "$file" ;; esac
    done
    ;;
  *) echo 'void main() {}' ;;
esac
"#;
    let script = script.replace("EDITED", &root.join("a.dart").display().to_string());
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let printed = fmt(
        &root,
        &[("RASP_DART", &fake), ("RAYON_NUM_THREADS", Path::new("1"))],
    );
    let read = |name| std::fs::read_to_string(root.join(name)).unwrap();
    assert_eq!(read("a.dart"), "void edited() {}\n", "{printed}");
    assert_eq!(read("b.dart"), "void main() {}\n", "{printed}");
    assert!(
        printed.contains("the file changed while rasp was running"),
        "{printed}"
    );
}
