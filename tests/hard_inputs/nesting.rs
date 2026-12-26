use std::process::{Command, Output};

use crate::cases::DEEP;

const LEVELS: usize = 500;

fn lint(root: &std::path::Path, flags: &[&str]) -> Output {
    let mut command = if cfg!(unix) {
        let mut shell = Command::new("sh");
        _ = shell
            .args(["-c", "ulimit -s 1024; exec \"$0\" \"$@\""])
            .arg(env!("CARGO_BIN_EXE_rasp"));
        shell
    } else {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
    };
    command
        .args(["lint", "--format", "json"])
        .args(flags)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env("RASP_SHELLCHECK", root.join("no-shellcheck"))
        .output()
        .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn nested_code_is_linted_on_a_small_main_stack() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let nested: Vec<_> = DEEP
        .iter()
        .filter(|case| ["a.js", "a.jsx", "a.ts", "a.py"].contains(&case.file))
        .collect();
    assert!(nested.len() > 90, "{}", nested.len());
    for case in &nested {
        let ending = case.file.trim_start_matches('a');
        std::fs::write(
            root.join(format!("{}{ending}", case.name)),
            case.repeated(LEVELS),
        )
        .unwrap_or_else(|error| panic!("{error}"));
    }
    std::fs::write(root.join("a.sh"), "a\n").unwrap_or_else(|error| panic!("{error}"));
    for flags in [[].as_slice(), &["--fix"]] {
        let output = lint(root, flags);
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
                panic!(
                    "{flags:?} {}: {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                )
            });
        assert!(
            report["filesChecked"].as_u64() >= u64::try_from(nested.len()).ok(),
            "{flags:?} {}: {}",
            output.status,
            report["filesChecked"]
        );
    }
}
