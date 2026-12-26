use std::path::Path;
use std::process::Command;

const PAGES: &[&str] = &[
    "<?php/** a */ echo 1;\n",
    "<?phpdeclare(strict_types=1);\n",
    "<p>one</p>\n<?PHPecho 1;\r\n",
    "\u{feff}<?phpé();",
    "<?php\u{c}echo 1;\n",
    "<?php echo 1; ?>\nInstall <?phpunit ?> now\n",
    "<?= 1 ?>\n<?php/** a */ echo 1;\n",
    "<?php\n/*/ ' ?> */\n$a = <<<'X'\n?> '\n  X;\n// it's ?>\n<?php/**/echo 1;\n",
];

const SCRIPTS: &[(&str, &str)] = &[
    ("<?php\necho  '<?php';\n", "<?php\n\necho '<?php';\n"),
    (
        "<?php\r\necho  \"\\\"<?phpunit\";\r\n",
        "<?php\n\necho '\"<?phpunit';\n",
    ),
    (
        "<?php\n# it's <?phpunit\n$a  = <<<X\n<?phpunit\nX;\n",
        "<?php\n\n// it's <?phpunit\n$a = <<<X\n    <?phpunit\n    X;\n",
    ),
    (
        "<?php\n# ====\n/*\n====\n*/\n$a  = 1;\n",
        "<?php\n\n// ====\n/*\n ====\n */\n$a = 1;\n",
    ),
];

fn official(name: &str) -> bool {
    let found = std::env::var_os(name).is_some();
    assert!(
        found || std::env::var_os("CI").is_none(),
        "{name} must point at the official tool in CI"
    );
    found
}

fn fmt(root: &Path) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), printed)
}

fn project(files: &[&str]) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    for (at, text) in files.iter().enumerate() {
        std::fs::write(project.path().join(format!("a {at}.php")), text).unwrap();
    }
    project
}

#[test]
fn a_page_without_a_php_tag_is_never_turned_into_code() {
    if !official("RASP_PARITY_MAGO") {
        return;
    }
    let project = project(PAGES);
    let (code, printed) = fmt(project.path());
    for (at, text) in PAGES.iter().enumerate() {
        let name = format!("a {at}.php");
        let after = std::fs::read_to_string(project.path().join(&name)).unwrap();
        assert_eq!(after, *text, "{printed}");
        assert!(printed.contains(&name), "{printed}");
    }
    assert!(
        printed.contains("is not an opening tag of PHP"),
        "{printed}"
    );
    assert_eq!(code, Some(2), "{printed}");
}

#[test]
fn a_script_that_names_a_glued_tag_in_a_string_is_formatted() {
    if !official("RASP_PARITY_MAGO") {
        return;
    }
    let sources: Vec<&str> = SCRIPTS.iter().map(|(source, _)| *source).collect();
    let project = project(&sources);
    let (code, printed) = fmt(project.path());
    assert_eq!(code, Some(0), "{printed}");
    for (at, (_, expected)) in SCRIPTS.iter().enumerate() {
        let after = std::fs::read_to_string(project.path().join(format!("a {at}.php"))).unwrap();
        assert_eq!(after, *expected, "{printed}");
    }
}
