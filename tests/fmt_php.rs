use std::path::Path;
use std::process::{Command, Output};

const MESSY: &str = "<?php\n$a=array(1,2);\n";
const TIDY: &str = "<?php\n\n$a = array(1, 2);\n";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("HOME", root.join("home"))
        .env("USERPROFILE", root.join("home"))
        .env("RASP_CACHE_DIR", root.join("home/cache"))
        .env("RASP_MAGO", root.join("missing"))
        .env_remove("RASP_NO_CACHE")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn php_formats_without_the_mago_binary() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", MESSY);
    let output = rasp(dir.path(), &["fmt", "a.php"]);
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(read(dir.path(), "a.php"), TIDY);
    assert!(
        rasp(dir.path(), &["fmt", "--check", "a.php"])
            .status
            .success()
    );
}

#[test]
fn a_changed_config_is_not_hidden_by_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let nested = "<?php\n\nif ($a) {\n    b();\n}\n";
    write(root, "src/a.php", nested);
    let clean = || {
        rasp(root, &["fmt", "--check", "src/a.php"])
            .status
            .success()
    };
    assert!(clean());
    assert!(clean());
    write(root, "mago.yaml", "extends: shared\n");
    write(root, "shared/mago.json", "{}");
    assert!(clean());
    write(
        root,
        "shared/mago.json",
        "{\"formatter\": {\"tab-width\": 2}}",
    );
    assert!(!clean());
    write(root, "mago.toml", "[formatter]\ntab-width = 4\n");
    assert!(clean());
}

#[test]
fn deep_php_fails_alone() {
    let deep = [
        (
            "calls.php",
            format!(
                "<?php\n$a = {}1{};\n",
                "f(".repeat(50_000),
                ")".repeat(50_000)
            ),
        ),
        (
            "chain.php",
            format!("<?php\n$a{};\n", "->b()".repeat(50_000)),
        ),
        (
            "concat.php",
            format!("<?php\n$a = 1{};\n", " . 1".repeat(50_000)),
        ),
        (
            "arrays.php",
            format!(
                "<?php\n$a = {}{};\n",
                "[".repeat(50_000),
                "]".repeat(50_000)
            ),
        ),
        (
            "union.php",
            format!("<?php\nfunction f(int{} $a) {{}}\n", "|int".repeat(50_000)),
        ),
        ("not.php", format!("<?php\n$a = {}1;\n", "!".repeat(50_000))),
        (
            "blocks.php",
            format!("<?php\n{}{}\n", "{".repeat(50_000), "}".repeat(50_000)),
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "tidy.php", MESSY);
    for (rel, source) in &deep {
        write(dir.path(), rel, source);
    }
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert_eq!(read(dir.path(), "tidy.php"), TIDY);
    for (rel, source) in &deep {
        assert!(shown.contains(rel), "{rel} is reported: {shown}");
        assert_eq!(read(dir.path(), rel), *source, "{rel} is left alone");
    }
}

#[test]
fn output_that_php_cannot_read_is_not_written() {
    let source = "<?php\nfunction a() {\n?>\n<p>\n\t<?php\n\t$b = <<<EOF\none\nEOF;\n}\n";
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", source);
    let output = rasp(dir.path(), &["fmt", "a.php"]);
    assert!(text(&output).contains("mago would break this file"));
    assert_eq!(read(dir.path(), "a.php"), source);
}
