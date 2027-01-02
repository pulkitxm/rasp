use std::path::Path;
use std::process::Command;

const UGLY: &str = "debugger;\nvar a = {b:1}   \n// teh note \u{2014} here\n";
const PYTHON: &str = "import os\nx = [1,\n 2]\n";

fn project(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let token = ["ghp_", &"a1B2".repeat(9)].concat();
    let secret = format!("{UGLY}const t = \"{token}\";\n");
    for (path, text) in [
        ("rasp.toml", config),
        (".yarn/releases/yarn-4.cjs", &secret),
        (".yarn/releases/a.py", PYTHON),
        ("packages/a/.yarn/releases/yarn-4.cjs", UGLY),
        (".yarn/plugins/b.cjs", UGLY),
        ("releases/c.js", UGLY),
        ("releases/c.py", PYTHON),
    ] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn rasp(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    said.lines()
        .filter(|line| !line.starts_with("Left out "))
        .fold(String::new(), |all, line| all + line + "\n")
}

const STRICT: &str = "root = true\npreset = \"strict\"\n";

#[test]
fn the_copies_of_yarn_are_vendored_for_every_command() {
    let dir = project(STRICT);
    for args in [
        &["lint", "--format", "concise"][..],
        &["fmt", "--check"],
        &["spell"],
        &["check", "--format", "compact", "--rule", "no-comments"],
        &["check", "--format", "compact", "--rule", "no-em-dash"],
        &[
            "check",
            "--format",
            "compact",
            "--rule",
            "trailing-whitespace",
        ],
    ] {
        for _ in 0..2 {
            let said = rasp(dir.path(), args);
            assert!(!said.contains(".yarn/releases"), "{args:?}: {said}");
            assert!(said.contains("releases/c.js"), "{args:?}: {said}");
            let reads_hidden_folders = args != ["spell"];
            let is_beside = said.contains(".yarn/plugins/b.cjs");
            assert_eq!(is_beside, reads_hidden_folders, "{args:?}: {said}");
        }
    }
}

#[test]
fn a_secret_in_them_is_still_found() {
    let dir = project(STRICT);
    let file = dir.path().join(".yarn/releases/yarn-4.cjs");
    let found = |said: &str| {
        let lines = said.lines().filter(|line| line.contains(".yarn/releases"));
        lines.map(str::to_owned).collect::<Vec<_>>()
    };
    for _ in 0..2 {
        let said = rasp(dir.path(), &["check", "--format", "compact"]);
        let found = found(&said);
        assert_eq!(found.len(), 1, "{said}");
        assert!(found[0].starts_with(".yarn/releases/yarn-4.cjs:4:12: error [secrets]"));
    }
    std::fs::write(&file, UGLY).unwrap();
    let said = rasp(dir.path(), &["check", "--format", "compact"]);
    assert!(found(&said).is_empty(), "{said}");
}

#[test]
fn a_path_that_is_named_and_the_switch_take_them_in() {
    let dir = project(STRICT);
    for args in [
        &["check", "--format", "compact", ".yarn/releases"][..],
        &["lint", "--format", "concise", ".yarn/releases"],
        &["fmt", "--check", ".yarn/releases"],
    ] {
        let said = rasp(dir.path(), args);
        assert!(said.contains("yarn-4.cjs"), "{args:?}: {said}");
    }
    let dir = project("root = true\n[files]\nvendored = true\n");
    for args in [&["lint", "--format", "concise"][..], &["fmt", "--check"]] {
        let said = rasp(dir.path(), args);
        assert!(
            said.contains(".yarn/releases/yarn-4.cjs"),
            "{args:?}: {said}"
        );
        assert!(said.contains(".yarn/releases/a.py"), "{args:?}: {said}");
    }
}
