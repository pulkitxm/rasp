use std::path::{Path, PathBuf};
use std::process::Command;

const SOURCE: &str = "<?php\n\n$a = (new Foo())->bar();\n\nfunction load_everything_from_the_store($first_long_argument, $second_long_argument, $third_long_argument, $fourth_long_argument)\n{\n    return $first_long_argument;\n}\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env_remove("MAGO_PHP_VERSION")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn formatted(files: &[(&str, &str)]) -> String {
    let mut files = files.to_vec();
    files.push(("src/a.php", SOURCE));
    let (_dir, root) = project(&files);
    let log = rasp(&root, &["fmt", "src/a.php"]);
    let text = std::fs::read_to_string(root.join("src/a.php")).unwrap();
    assert_ne!(text, SOURCE, "{log}");
    text
}

#[test]
fn fmt_writes_only_syntax_the_php_of_the_project_reads() {
    for (constraint, parentheses, comma) in [
        ("^8.4", false, true),
        ("^8.1", true, true),
        (">=7.4", true, false),
    ] {
        let manifest = format!("{{\"require\": {{\"php\": \"{constraint}\"}}}}");
        let text = formatted(&[("composer.json", &manifest)]);
        assert_eq!(
            text.contains("(new Foo())->bar()"),
            parentheses,
            "{constraint}: {text}"
        );
        assert_eq!(
            text.contains("$fourth_long_argument,\n)"),
            comma,
            "{constraint}: {text}"
        );
    }
}

#[test]
fn fmt_keeps_to_old_syntax_when_the_project_names_no_php() {
    for manifest in ["{}", "{\"require\": {\"php\": \"*\"}}"] {
        let text = formatted(&[("composer.json", manifest)]);
        assert!(text.contains("(new Foo())->bar()"), "{text}");
        assert!(text.contains("$fourth_long_argument\n)"), "{text}");
    }
}

#[test]
fn fmt_follows_the_mago_config_of_the_project() {
    let manifest = ("composer.json", "{\"require\": {\"php\": \"^8.1\"}}");
    let text = formatted(&[manifest, ("mago.toml", "php-version = \"8.4\"\n")]);
    assert!(text.contains("= new Foo()->bar()"), "{text}");
}

#[test]
fn lint_reports_only_what_the_php_of_the_project_has() {
    let source = "<?php\n\ndeclare(strict_types=1);\n\n$found = strpos($text, 'a') !== false;\n";
    for (constraint, reported) in [("^8.1", true), ("^7.4", false)] {
        let manifest = format!("{{\"require\": {{\"php\": \"{constraint}\"}}}}");
        let (_dir, root) = project(&[("composer.json", &manifest), ("src/a.php", source)]);
        let text = rasp(&root, &["lint", "--output-format", "json", "."]);
        assert_eq!(text.contains("mago/str-contains"), reported, "{text}");
    }
}

#[test]
fn fmt_notices_a_new_mago_config() {
    let manifest = ("composer.json", "{\"require\": {\"php\": \"^8.1\"}}");
    let (_dir, root) = project(&[manifest, ("src/a.php", SOURCE)]);
    let path = root.join("src/a.php");
    for _ in 0..2 {
        drop(rasp(&root, &["fmt", "src/a.php"]));
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("(new Foo())->bar()"), "{text}");
    std::fs::write(root.join("mago.yaml"), "php-version: \"8.4\"\n").unwrap();
    let log = rasp(&root, &["fmt", "src/a.php"]);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("= new Foo()->bar()"), "{log}{text}");
}

#[test]
fn lint_accepts_attributes_that_older_php_reads_as_comments() {
    let source = "<?php\n\nfinal class Items implements \\Countable\n{\n    #[\\ReturnTypeWillChange]\n    public function count()\n    {\n        return 0;\n    }\n}\n";
    let (_dir, root) = project(&[
        (
            "composer.json",
            "{ \"require\": { \"php\": \"^7.1 || ^8.0\" } }\n",
        ),
        ("src/Items.php", source),
    ]);
    let found = rasp(&root, &["lint", "."]);
    assert!(!found.contains("mago/semantics"), "{found}");
}

#[test]
fn lint_warns_about_syntax_that_the_oldest_php_of_the_project_cannot_read() {
    let source =
        "<?php\n\ndeclare(strict_types=1);\n\nenum Suit: string\n{\n    case Hearts = 'H';\n}\n";
    let wanted = "5:1  warn   Enums are only available in PHP 8.1 and above. Your composer.json allows PHP 7.4.  mago/semantics";
    for (constraint, is_told) in [("^7.4", true), ("^7.4 || ^8.1", true), ("^8.1", false)] {
        let manifest = format!("{{\"require\": {{\"php\": \"{constraint}\"}}}}");
        let (_dir, root) = project(&[("composer.json", &manifest), ("src/Suit.php", source)]);
        let found = rasp(&root, &["lint", "."]);
        assert_eq!(found.contains(wanted), is_told, "{constraint}: {found}");
        assert_eq!(found.contains("mago/semantics"), is_told, "{found}");
        assert!(!found.contains("1 error"), "{found}");
    }
}

#[test]
fn lint_warns_about_an_attribute_that_older_php_cannot_skip() {
    let manifest = ("composer.json", "{\"require\": {\"php\": \"^7.4\"}}");
    for (attribute, is_told) in [
        ("#[Route(path: '/', name: 'home')]", false),
        ("#[Route(\n    path: '/',\n)]", true),
        ("#[One] #[Two]", false),
        ("#[One] // why", false),
        ("#[One] /* why */", false),
        ("#[One] /* why\n */", true),
        ("#[One] abstract", true),
        ("#[One] #[Two] abstract", true),
    ] {
        let source =
            format!("<?php\n\ndeclare(strict_types=1);\n\n{attribute}\nfinal class Home\n{{\n}}\n");
        let (_dir, root) = project(&[manifest, ("src/Home.php", &source)]);
        let found = rasp(&root, &["lint", "."]);
        assert_eq!(found.contains("mago/semantics"), is_told, "{found}");
    }
}

#[test]
fn lint_reads_the_mago_config_above_a_package() {
    let manifest = "{\"require\": {\"php\": \"^8.2\"}}";
    let source = "<?php\n\n$list = array(1);\n";
    let off =
        "[linter.rules]\nstrict-types = { enabled = false }\narray-style = { enabled = false }\n";
    for (config, text) in [
        ("mago.toml", off),
        (
            "mago.dist.json",
            "{\"linter\": {\"rules\": {\"strict-types\": {\"enabled\": false}, \"array-style\": {\"enabled\": false}}}}",
        ),
        ("packages/mago.toml", off),
    ] {
        let (_dir, root) = project(&[
            (config, text),
            ("packages/one/composer.json", manifest),
            ("packages/one/src/a.php", source),
        ]);
        let found = rasp(&root, &["lint", "--fix", "."]);
        assert!(!found.contains("mago/"), "{config}: {found}");
        let kept = std::fs::read_to_string(root.join("packages/one/src/a.php")).unwrap();
        assert_eq!(kept, source, "{config}: {found}");
    }
}

#[test]
fn lint_warns_about_every_kind_of_syntax_that_an_older_php_cannot_read() {
    for (constraint, code) in [
        (
            "^7.4 || ^8.0",
            "try {\n    f();\n} catch (Exception) {\n    g();\n}\n",
        ),
        (
            "^7.0",
            "try {\n    f();\n} catch (A|B $error) {\n    g($error);\n}\n",
        ),
        ("^8.4", "$length = 'a' |> strlen(...);\n"),
        (
            "^8.4",
            "final class One\n{\n    public private(set) static int $x = 1;\n}\n",
        ),
    ] {
        let manifest = format!("{{\"require\": {{\"php\": \"{constraint}\"}}}}");
        let source = format!("<?php\n\ndeclare(strict_types=1);\n\n{code}");
        let (_dir, root) = project(&[("composer.json", &manifest), ("src/a.php", &source)]);
        let found = rasp(&root, &["lint", "."]);
        let line = found.lines().find(|line| line.ends_with("mago/semantics"));
        let line = line.unwrap_or_else(|| panic!("{found}"));
        assert!(line.contains(" warn "), "{found}");
        assert!(line.contains("Your composer.json allows PHP "), "{found}");
    }
}
