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

#[test]
fn the_php_version_of_composer_decides_the_syntax() {
    let old = "<?php\n\n$a = (new Foo())->bar();\n";
    let new = "<?php\n\n$a = new Foo()->bar();\n";
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let format = |php: &str| {
        write(root, "a.php", old);
        write(
            root,
            "composer.json",
            &format!("{{\"require\": {{\"php\": \"{php}\"}}}}"),
        );
        let output = rasp(root, &["fmt", "a.php"]);
        assert!(output.status.success(), "{}", text(&output));
        read(root, "a.php")
    };
    assert_eq!(format("^8.1"), old);
    assert_eq!(format("^8.4"), new);
    assert_eq!(format("^7.4 || ^8.4"), old);
    std::fs::remove_file(root.join("composer.json")).unwrap();
    write(root, "a.php", old);
    assert!(rasp(root, &["fmt", "--check", "a.php"]).status.success());
}

#[test]
fn many_symbols_in_text_are_not_nesting() {
    let dir = tempfile::tempdir().unwrap();
    let list = |line: &str, times: usize| {
        format!(
            "<?php\n\nreturn [\n{}];\n",
            format!("    {line},\n").repeat(times)
        )
    };
    for (rel, source) in [
        (
            "translations.php",
            list("'Where is it?' => 'Is it here?'", 9000),
        ),
        ("urls.php", list("'/x?a=1&b=2&c=3'", 3000)),
        ("faces.php", list("':('", 1100)),
        (
            "comments.php",
            format!("<?php\n\n{}$a = 1;\n", "// :(\n".repeat(1100)),
        ),
        (
            "page.php",
            format!(
                "<p>\n{}</p>\n<?php $a = 1; ?>\n",
                "a | b ( c\n".repeat(9000)
            ),
        ),
    ] {
        write(dir.path(), rel, &source);
        let output = rasp(dir.path(), &["fmt", rel]);
        assert!(output.status.success(), "{rel}: {}", text(&output));
    }
}

#[test]
fn arguments_that_mago_copies_without_end_fail_alone() {
    let shapes = [
        ("closure", "array_map(fn($x) => ", ", $b)"),
        ("array", "array_merge(['a' => ", "], $b)"),
        ("match", "f(match ($a) { 1 => ", " }, $b)"),
        ("class", "f(new class { public $a = ", "; }, $b)"),
        ("sum", "f([", "] + $c, $b)"),
        ("object", "f(new A([", "]), $b)"),
    ];
    let nested = |(_, open, close): (&str, &str, &str), depth: usize| {
        format!(
            "<?php\n$r = {}1{};\n",
            open.repeat(depth),
            close.repeat(depth)
        )
    };
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.php", MESSY);
    for shape in shapes {
        write(
            dir.path(),
            &format!("few-{}.php", shape.0),
            &nested(shape, 5),
        );
        write(
            dir.path(),
            &format!("many-{}.php", shape.0),
            &nested(shape, 24),
        );
    }
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    let refused = "too many calls inside closures and arrays of other calls to format";
    assert_eq!(shown.matches(refused).count(), shapes.len(), "{shown}");
    assert_eq!(read(dir.path(), "a.php"), TIDY);
    for shape in shapes {
        let few = read(dir.path(), &format!("few-{}.php", shape.0));
        assert_ne!(few, nested(shape, 5), "{shown}");
        let many = read(dir.path(), &format!("many-{}.php", shape.0));
        assert_eq!(many, nested(shape, 24));
    }
}
