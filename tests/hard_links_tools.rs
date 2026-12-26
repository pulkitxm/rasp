use std::path::{Path, PathBuf};
use std::process::Command;

fn official(env: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{env} must point at the official tool in CI"
    );
    None
}

fn fix(tool: (&str, &Path), files: &[(&str, &str)], name: &str, twin: &str) -> [String; 3] {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let twin = root.join(twin);
    std::fs::create_dir_all(twin.parent().unwrap()).unwrap();
    std::fs::hard_link(root.join(name), &twin).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "."])
        .current_dir(&root)
        .env("RASP_CACHE_DIR", dir.path().join("cache"))
        .env(tool.0, tool.1)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    [
        std::fs::read_to_string(root.join(name)).unwrap(),
        std::fs::read_to_string(twin).unwrap(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    ]
}

fn assert_fixed([here, there, said]: [String; 3], expected: &str) {
    assert_eq!(here, expected, "{said}");
    assert_eq!(there, expected, "{said}");
    assert!(!said.contains("it is the same file as "), "{said}");
}

#[test]
fn many_shell_scripts_with_two_names_are_all_fixed() {
    let Some(shellcheck) = official("RASP_PARITY_SHELLCHECK") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for folder in ["a", "m", "z", ".git"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    let text = "#!/bin/sh\necho \"`date`\"\n";
    let fixed = "#!/bin/sh\necho \"$(date)\"\n";
    for number in 0..150 {
        std::fs::write(root.join(format!("m/{number}.sh")), text).unwrap();
    }
    for number in 0..10 {
        let name = format!("{number}.sh");
        std::fs::write(root.join("a").join(&name), text).unwrap();
        std::fs::hard_link(root.join("a").join(&name), root.join("z").join(&name)).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "."])
        .current_dir(&root)
        .env("RASP_CACHE_DIR", dir.path().join(".git/cache"))
        .env("RASP_SHELLCHECK", shellcheck)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    for number in 0..10 {
        for folder in ["a", "z"] {
            let path = root.join(folder).join(format!("{number}.sh"));
            assert_eq!(std::fs::read_to_string(path).unwrap(), fixed);
        }
    }
}

const RUBY: &str = "x  =  1\nputs  x\n";

#[test]
fn a_name_that_rubocop_excludes_has_no_say() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP") else {
        return;
    };
    let tool = ("RASP_RUBOCOP", rubocop.as_path());
    let config = "AllCops:\n  NewCops: disable\n  Exclude:\n    - gen/**/*\n";
    let files = [(".rubocop.yml", config), ("lib/a.rb", RUBY)];
    for twin in ["gen/a.rb", "lib/b.rb"] {
        let fixed = fix(tool, &files, "lib/a.rb", twin);
        assert!(!fixed[0].contains("x  =  1"), "{}", fixed[2]);
        assert_fixed(fixed.clone(), &fixed[0]);
    }
}

#[test]
fn a_fix_that_rubocop_makes_for_one_name_reaches_every_name() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP") else {
        return;
    };
    let tool = ("RASP_RUBOCOP", rubocop.as_path());
    let off = "AllCops:\n  DisabledByDefault: true\n";
    let on = "AllCops:\n  DisabledByDefault: true\nLayout/ExtraSpacing:\n  Enabled: true\n";
    let files = [
        (".rubocop.yml", on),
        ("lib/a.rb", RUBY),
        ("own/.rubocop.yml", off),
    ];
    let fixed = "x = 1\nputs x\n";
    assert_fixed(fix(tool, &files, "lib/a.rb", "own/a.rb"), fixed);
}

#[test]
fn a_name_that_mago_excludes_has_no_say() {
    let Some(mago) = official("RASP_PARITY_MAGO") else {
        return;
    };
    let tool = ("RASP_MAGO", mago.as_path());
    let text = "<?php\n\ndeclare(strict_types=1);\n\n$list = array(1);\necho $list[0];\n";
    let fixed = text.replace("array(1)", "[1]");
    for config in [
        "[source]\npaths = [\".\"]\nexcludes = [\"gen\"]\n",
        "[linter]\nexcludes = [\"gen\"]\n",
    ] {
        let files = [("mago.toml", config), ("lib/a.php", text)];
        assert_fixed(fix(tool, &files, "lib/a.php", "gen/a.php"), &fixed);
    }
}

#[test]
fn a_name_that_dart_excludes_has_no_say() {
    let Some(dart) = official("RASP_PARITY_DART") else {
        return;
    };
    let tool = ("RASP_DART", dart.as_path());
    let options =
        "analyzer:\n  exclude:\n    - gen/**\nlinter:\n  rules:\n    - prefer_single_quotes\n";
    let text = "const name = \"a\";\n";
    let files = [
        (
            "app/pubspec.yaml",
            "name: demo\nenvironment:\n  sdk: ^3.10.0\n",
        ),
        ("app/analysis_options.yaml", options),
        ("app/lib/a.dart", text),
    ];
    for twin in ["app/gen/a.dart", "no_package/a.dart"] {
        assert_fixed(
            fix(tool, &files, "app/lib/a.dart", twin),
            "const name = 'a';\n",
        );
    }
}
