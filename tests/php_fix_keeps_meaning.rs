use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn mago() -> bool {
    let found = std::env::var_os("RASP_PARITY_MAGO").is_some();
    assert!(
        found || std::env::var_os("CI").is_none(),
        "RASP_PARITY_MAGO must point at the official mago in CI"
    );
    found
}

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

fn run_fix(root: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "."])
        .current_dir(root)
        .env_remove("RASP_MAGO")
        .env_remove("MAGO_PHP_VERSION")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn fix(root: &Path) {
    let output = run_fix(root);
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn fixed(name: &str, source: &str) -> String {
    let (_dir, root) = project(&[(name, source)]);
    fix(&root);
    std::fs::read_to_string(root.join(name)).unwrap()
}

#[test]
fn a_fix_that_can_change_what_the_program_does_is_not_applied() {
    if !mago() {
        return;
    }
    for source in [
        "<?php\nfunction load() {\n    static $cache;\n    if ($cache) {\n        return $cache;\n    }\n    $cache = compute();\n    return $cache;\n}\n",
        "<?php\nfunction fill(&$out) {\n    $out = compute();\n    return $out;\n}\n",
        "<?php\nclass Provider {\n    function boot() {\n        Guard::macro('name', function () {\n            return 'x';\n        });\n    }\n}\n",
        "<?php\necho \"$\" . \"name\";\n",
        "<?php\nfunction one() {\n    return/**/1;\n}\n",
        "<?php\ndefine('SELF', 'index.php');\necho SELF;\n",
        "<?php\nfunction all() {\n    yield from [1];\n    yield from [2];\n}\n",
        "<?php\nfunction none() {\n    if (false) {\n        yield 1;\n    }\n}\n",
        "<?php\nforeach ($all as $one) {\n    if ($one < 2.0) {\n        first($one);\n        second($one);\n    }\n}\n",
        "<?php\n$list[next($keys)] = $list[next($keys)] + 1;\n",
        "<?php\necho $user?->{$user->key()} ?? 'none';\n",
        "<?php\nfinal class Post {\n    use HasName;\n    protected $name = 'x';\n}\n",
        "<?php\nif ($first) $a = $a;\nsave($a);\n",
        "<?php\nforeach ($all as $one) // each;\n    $a = $a;\nsave($a);\n",
        "<?php\nreadonly class Point\n{\n    public function __construct(readonly int $x) {}\n}\n",
        "<?php\nif (isset($a) // the user\n    && isset($b)) {\n    save($a, $b);\n}\n",
        "<?php\nif (isset($a, /* the name */ $a->b)) {\n    save($a->b);\n}\n",
        "<?if ($user) { ?>\n<b><?$name = 1?></b>\n<?}?>\n",
    ] {
        assert_eq!(fixed("a.php", source), source);
    }
}

#[test]
fn the_other_fixes_are_applied() {
    if !mago() {
        return;
    }
    assert_eq!(
        fixed(
            "a.php",
            "<?php\n$list = array(1, 2);\n$text = \"${name} $list[key]\";;\n"
        ),
        "<?php\n$list = [1, 2];\n$text = \"{$name} {$list['key']}\";\n"
    );
}

#[test]
fn a_rule_that_the_project_turned_off_is_not_fixed() {
    if !mago() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "mago.toml",
            "[linter.rules]\narray-style = { enabled = false }\n",
        ),
        ("a.php", "<?php\n$list = array(1);;\n"),
    ]);
    fix(&root);
    assert_eq!(
        std::fs::read_to_string(root.join("a.php")).unwrap(),
        "<?php\n$list = array(1);\n"
    );
}

#[test]
fn a_file_that_is_not_utf8_is_fixed_and_keeps_its_bytes() {
    if !mago() {
        return;
    }
    let (_dir, root) = project(&[]);
    let path = root.join("latin.php");
    std::fs::write(
        &path,
        b"<?php\r\n// \xe9\xe9\r\n$x = \"\xe9\"; $y = array($x, 1);",
    )
    .unwrap();
    fix(&root);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"<?php\r\n// \xe9\xe9\r\n$x = \"\xe9\"; $y = [$x, 1];"
    );
}

#[test]
fn a_file_with_a_syntax_error_is_left_alone() {
    if !mago() {
        return;
    }
    let broken: [(&str, &[u8]); 8] = [
        ("apos.php", b"<?php\n$a = array('it's', array(1));\n"),
        ("mid.php", b"<?php\n$a = array(array(1, 2), array(3, 4)\n$b = isset($a) && isset($b) && isset(;\nuse A\\B;\n"),
        ("paren.php", b"<?php\n$a = array(1, array(2);\n"),
        ("openstr.php", b"<?php\n$t = \"d ${y}\";\n$s = \"open;\n"),
        ("conflict.php", b"<?php\n<<<<<<< HEAD\n$a = array(1);\n=======\n$a = array(2);\n>>>>>>> other\n"),
        ("comment.php", b"<?php\nuse A\\B;\nuse C\\D;\n$x = array(1);\n/* new note\n$y = new B(new D());\n"),
        ("control.php", b"<?php\nuse A\\B;\n\x04$x = array(1);\n"),
        ("sjis.php", b"<?php\n$a = array('\x95\x5c', '\x97\x5c\x92\xe8');\n"),
    ];
    let (_dir, root) = project(&[]);
    for (name, text) in broken {
        std::fs::write(root.join(name), text).unwrap();
    }
    for name in ["fine.php", "-dash.php"] {
        std::fs::write(root.join(name), "<?php\n$a = array(1);\n").unwrap();
    }
    fix(&root);
    for (name, text) in broken {
        let after = std::fs::read(root.join(name)).unwrap();
        assert_eq!(after, text, "{name}: {}", String::from_utf8_lossy(&after));
    }
    for name in ["fine.php", "-dash.php"] {
        let after = std::fs::read_to_string(root.join(name)).unwrap();
        assert_eq!(after, "<?php\n$a = [1];\n", "{name}");
    }
}

#[test]
fn arrays_stay_long_where_php_reads_no_short_ones() {
    if !mago() {
        return;
    }
    let source = "<?php\n$list = array(1);\n";
    for (constraint, wanted) in [
        ("^5.3.2 || ^7.0 || ^8.0", source),
        ("^5.4 || ^8.0", "<?php\n$list = [1];\n"),
    ] {
        let manifest = format!("{{\"require\": {{\"php\": \"{constraint}\"}}}}");
        let (_dir, root) = project(&[("composer.json", &manifest), ("a.php", source)]);
        let output = run_fix(&root);
        let text = std::fs::read_to_string(root.join("a.php")).unwrap();
        assert_eq!(text, wanted, "{constraint}: {output:?}");
    }
}

#[test]
fn a_fix_writes_no_syntax_that_the_php_of_a_package_below_a_mago_config_refuses() {
    if !mago() {
        return;
    }
    let source = "<?php\n$list = array(1);\nfunction f(A $a = null) {}\n$mode = 0755;\n";
    let nullable = source.replace("(A ", "(?A ");
    let octal = nullable.replace("0755", "0o755");
    for (constraint, wanted) in [
        ("^5.3.2 || ^7.0", source),
        ("^7.0", &source.replace("array(1)", "[1]")),
        ("^7.4", &nullable.replace("array(1)", "[1]")),
        ("^8.1", &octal.replace("array(1)", "[1]")),
    ] {
        let manifest = format!("{{\"require\": {{\"php\": \"{constraint}\"}}}}");
        let config = "[linter.rules]\nexplicit-octal = { enabled = true }\n";
        for folder in ["", "packages/one/"] {
            let (_dir, root) = project(&[
                ("mago.toml", config),
                (&format!("{folder}composer.json"), &manifest),
                (&format!("{folder}src/a.php"), source),
            ]);
            let output = run_fix(&root);
            let text = std::fs::read_to_string(root.join(format!("{folder}src/a.php"))).unwrap();
            assert_eq!(text, wanted, "{folder}{constraint}: {output:?}");
        }
    }
}

#[test]
fn an_import_that_only_the_page_of_a_blade_template_uses_stays() {
    if !mago() {
        return;
    }
    let source =
        "<?php\nuse App\\Models\\User;\n$a = 1;\n?>\n@if ($user instanceof User)\n@endif\n";
    assert_eq!(fixed("page.blade.php", source), source);
    assert!(!fixed("page.php", source).contains("use App"));
}

#[cfg(debug_assertions)]
#[test]
fn a_crash_while_a_fix_is_checked_leaves_out_one_file() {
    if !mago() {
        return;
    }
    let text = "<?php\n$list = array(1);\n";
    let (_dir, root) = project(&[("a.php", text), ("b.php", text)]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "."])
        .current_dir(&root)
        .env("RASP_CRASH_ON", "mago=a.php")
        .env_remove("RASP_MAGO")
        .env_remove("MAGO_PHP_VERSION")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{errors}");
    assert!(errors.contains("a.php"), "{errors}");
    assert_eq!(std::fs::read_to_string(root.join("a.php")).unwrap(), text);
    assert_ne!(std::fs::read_to_string(root.join("b.php")).unwrap(), text);
}
