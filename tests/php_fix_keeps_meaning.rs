use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
    let source = "<?php\n$list = array(1);\n";
    for (constraint, wanted) in [
        ("^5.3.2 || ^7.0 || ^8.0", source),
        ("^5.4 || ^8.0", "<?php\n$list = [1];\n"),
        ("<8.1", source),
        ("*", source),
    ] {
        let manifest = format!("{{\"require\": {{\"php\": \"{constraint}\"}}}}");
        let (_dir, root) = project(&[("composer.json", &manifest), ("a.php", source)]);
        let output = run_fix(&root);
        let text = std::fs::read_to_string(root.join("a.php")).unwrap();
        assert_eq!(text, wanted, "{constraint}: {output:?}");
        let above = "{\"require\": {\"php\": \"^8.2\"}}";
        let (_dir, root) = project(&[
            ("composer.json", above),
            ("pkg/composer.json", &manifest),
            ("pkg/a.php", source),
        ]);
        let output = run_fix(&root);
        let text = std::fs::read_to_string(root.join("pkg/a.php")).unwrap();
        assert_eq!(text, wanted, "{constraint} below ^8.2: {output:?}");
    }
}

#[cfg(unix)]
#[test]
fn no_fix_needs_a_newer_php_while_the_manifest_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt as _;

    let source = "<?php\n$list = array(1);\n$a = $a;\n";
    let manifest = "{\"require\": {\"php\": \"^5.3.2\"}}";
    let (_dir, root) = project(&[("composer.json", manifest), ("a.php", source)]);
    let path = root.join("composer.json");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let output = run_fix(&root);
    let text = std::fs::read_to_string(root.join("a.php")).unwrap();
    assert!(text.contains("array(1)"), "{output:?}{text}");
}

#[test]
fn a_fix_writes_no_syntax_that_the_php_of_a_package_below_a_mago_config_refuses() {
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
    let source =
        "<?php\nuse App\\Models\\User;\n$a = 1;\n?>\n@if ($user instanceof User)\n@endif\n";
    assert_eq!(fixed("page.blade.php", source), source);
    assert!(!fixed("page.php", source).contains("use App"));
}

#[test]
fn a_property_whose_name_starts_outside_ascii_stays_in_the_braces() {
    for name in ["->änderung", "?->änderung", "->日付"] {
        let source = format!("<?php\necho \"Last: $person{name} $other\";\n");
        let text = fixed("a.php", &source);
        assert_eq!(text, source);
    }
}

#[test]
fn a_fix_keeps_the_words_around_a_bracket_apart() {
    for (source, wanted) in [
        (
            "<?php\nif ($ok) {\n    echo 1;\n} else(save());\n",
            "<?php\nif ($ok) {\n    echo 1;\n} else save();\n",
        ),
        (
            "<?php\ndo(step()); while ($i < 3);\n",
            "<?php\ndo step(); while ($i < 3);\n",
        ),
    ] {
        assert_eq!(fixed("a.php", source), wanted);
    }
    let long = "[linter.rules]\narray-style = { enabled = true, style = \"long\" }\n";
    let source = "<?php\nfunction f($x) { return[$x]; }\necho[7][0];\n";
    let (_dir, root) = project(&[("mago.toml", long), ("a.php", source)]);
    fix(&root);
    assert_eq!(
        std::fs::read_to_string(root.join("a.php")).unwrap(),
        "<?php\nfunction f($x) { return array($x); }\necho array(7)[0];\n"
    );
}

#[test]
fn a_closing_tag_that_ends_a_removed_statement_stays() {
    for (source, wanted) in [
        ("<?php use App\\User ?>\n# Title\n", "<?php ?>\n# Title\n"),
        (
            "<?php use App\\Mail ?>\n<h1>Title</h1>\n<?php $b = array(1);\n",
            "<?php ?>\n<h1>Title</h1>\n<?php $b = [1];\n",
        ),
        (
            "<?php $a = 1; $a = $a ?>\n# Title\n",
            "<?php $a = 1; ?>\n# Title\n",
        ),
    ] {
        let (_dir, root) = project(&[("a.php", source)]);
        let output = run_fix(&root);
        let after = std::fs::read_to_string(root.join("a.php")).unwrap();
        assert_eq!(after, wanted, "{output:?}");
    }
}

#[test]
fn a_yield_keeps_the_parentheses_that_php_5_needs() {
    let source = "<?php\n\nfunction all()\n{\n    $x = (/* one */ yield 1);\n    return $x;\n}\n";
    for (constraint, is_freed) in [("^5.5 || ^7.0", false), ("^7.0", true)] {
        let manifest = format!("{{\"require\": {{\"php\": \"{constraint}\"}}}}");
        let (_dir, root) = project(&[("composer.json", &manifest), ("a.php", source)]);
        let output = run_fix(&root);
        let text = std::fs::read_to_string(root.join("a.php")).unwrap();
        assert_eq!(
            text.contains("= /* one */ yield 1"),
            is_freed,
            "{constraint}: {output:?}"
        );
    }
}

#[test]
fn a_comma_at_the_end_of_an_isset_does_not_stop_the_other_fixes() {
    for first in ["$a,", "$a, /* more */", "$a, // more\n"] {
        let source = format!("<?php\nif (isset({first}) && isset($b,)) {{\n    echo \"");
        assert_eq!(
            fixed("a.php", &format!("{source}${{a}}\";\n}}\n")),
            format!("{source}{{$a}}\";\n}}\n")
        );
    }
}
