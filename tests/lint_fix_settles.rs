use std::path::Path;
use std::process::Command;

const NESTED: &str = "export const a = () => {\n  return () => {\n    return () => {\n      return 1;\n    };\n  };\n};\n";

fn fix(root: &Path, more: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix"])
        .args(more)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.code(), said)
}

#[test]
fn a_second_run_finds_nothing_left_to_fix_when_fixes_overlap() {
    for format in [&[][..], &["--output-format", "json"]] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.js");
        std::fs::write(&path, NESTED).unwrap();
        std::fs::write(
            dir.path().join(".oxlintrc.json"),
            r#"{ "rules": { "arrow-body-style": "error" } }"#,
        )
        .unwrap();
        let (code, said) = fix(dir.path(), format);
        let once = std::fs::read_to_string(&path).unwrap();
        assert_eq!(code, Some(0), "{format:?}: {said}\n{once}");
        assert_eq!(once.matches("return").count(), 0, "{format:?}: {once}");
        drop(fix(dir.path(), format));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), once, "{format:?}");
    }
}
