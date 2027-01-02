use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const EVAL: &str = "<?php\n\ndeclare(strict_types=1);\n\neval('a();');\n";
const TIDY: &str = "<?php\n\ndeclare(strict_types=1);\n\necho 'a';\n";
const BROKEN: &str = "<?php\n\nfunction (\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_OFFLINE", "1")
        .env("RASP_TOOLS_DIR", root.join(".git/tools"))
        .env_remove("GITHUB_ACTIONS")
        .env_remove("MAGO_PHP_VERSION")
        .env_remove("XDG_CONFIG_HOME");
    command
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn report(root: &Path) -> Value {
    let output = command(root, &["--output-format", "json", "."])
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!("{error}: {}", text(&output));
    })
}

fn found(root: &Path) -> Vec<String> {
    let report = report(root);
    assert_eq!(report["failed"], serde_json::json!([]), "{report}");
    told(&report)
}

fn told(report: &Value) -> Vec<String> {
    let mut found: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            format!(
                "{}:{}:{} {} {}",
                one["path"].as_str().unwrap().replace('\\', "/"),
                one["line"],
                one["column"],
                one["rule"].as_str().unwrap(),
                one["severity"].as_str().unwrap()
            )
        })
        .collect();
    found.sort();
    found
}

#[test]
fn php_is_checked_without_a_download() {
    let (_dir, root) = project(&[("a.php", EVAL), ("b/c.php", TIDY)]);
    assert_eq!(found(&root), ["a.php:5:1 mago/no-eval error"]);
    assert!(!root.join(".git/tools").exists());
}

#[test]
fn a_config_in_every_format_is_followed() {
    let off = "[linter.rules]\nno-eval = { enabled = false }\n";
    let configs: [&[(&str, &str)]; 6] = [
        &[("mago.toml", off)],
        &[("mago.dist.toml", off)],
        &[(
            "mago.yaml",
            "linter:\n  rules:\n    no-eval:\n      enabled: false\n",
        )],
        &[(
            "mago.json",
            r#"{"linter": {"rules": {"no-eval": {"enabled": false}}}}"#,
        )],
        &[
            ("mago.toml", "extends = \"shared/base.toml\"\n"),
            ("shared/base.toml", off),
        ],
        &[(".config/mago.toml", off)],
    ];
    for config in configs {
        let (_dir, root) = project(&[&[("a.php", EVAL)], config].concat());
        assert_eq!(found(&root), [""; 0], "{config:?}");
    }
}

#[test]
fn each_folder_follows_its_own_config() {
    let (_dir, root) = project(&[
        ("a.php", EVAL),
        (
            "part/mago.toml",
            "[linter.rules]\nno-eval = { enabled = false }\n",
        ),
        ("part/b.php", EVAL),
    ]);
    assert_eq!(found(&root), ["a.php:5:1 mago/no-eval error"]);
}

#[test]
fn the_level_and_the_folders_of_a_rule_are_followed() {
    let (_dir, root) = project(&[
        (
            "mago.toml",
            "[linter.rules]\nno-eval = { level = \"help\", exclude = [\"old/\"] }\n",
        ),
        ("a.php", EVAL),
        ("old/b.php", EVAL),
    ]);
    assert_eq!(found(&root), ["a.php:5:1 mago/no-eval warn"]);
}

#[test]
fn a_comment_ignores_a_finding_and_one_that_ignores_nothing_is_named() {
    let ignored =
        "<?php\n\ndeclare(strict_types=1);\n\n// @mago-ignore lint:no-eval\neval('a();');\n";
    let expected =
        "<?php\n\ndeclare(strict_types=1);\n\n// @mago-expect lint:no-eval\neval('a();');\n";
    let needless = "<?php\n\ndeclare(strict_types=1);\n\n// @mago-expect lint:no-eval\necho 'a';\n";
    let (_dir, root) = project(&[("a.php", ignored), ("b.php", expected), ("c.php", needless)]);
    let found = found(&root);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("c.php:5:") && found[0].contains(" mago/unfulfilled-expect "),
        "{found:?}"
    );
}

#[test]
fn a_baseline_hides_only_what_it_names() {
    let strict = "variant = \"strict\"\n[[entries.\"a.php\".issues]]\ncode = \"no-eval\"\nstart_line = 4\nend_line = 4\n";
    let without_a_variant = strict.trim_start_matches("variant = \"strict\"\n");
    for baseline in [strict, without_a_variant] {
        let (_dir, root) = project(&[
            ("mago.toml", "[linter]\nbaseline = \"known.toml\"\n"),
            ("known.toml", baseline),
            ("a.php", &format!("{EVAL}eval('b();');\n")),
            ("b.php", EVAL),
        ]);
        assert_eq!(
            found(&root),
            [
                "a.php:6:1 mago/no-eval error",
                "b.php:5:1 mago/no-eval error"
            ],
            "{baseline}"
        );
    }
}

#[test]
fn a_loose_baseline_counts_the_same_message() {
    let (_dir, root) = project(&[
        ("mago.toml", ""),
        ("a.php", &format!("{EVAL}eval('b();');\n")),
    ]);
    let all = report(&root);
    assert_eq!(told(&all).len(), 2, "{all}");
    let message = all["diagnostics"][0]["message"].as_str().unwrap();
    let message = message.lines().next().unwrap();
    let baseline = format!(
        "variant = \"loose\"\n[[issues]]\nfile = \"a.php\"\ncode = \"no-eval\"\nmessage = {}\ncount = 1\n",
        toml::Value::from(message)
    );
    std::fs::write(root.join("known.toml"), baseline).unwrap();
    std::fs::write(
        root.join("mago.toml"),
        "[linter]\nbaseline = \"known.toml\"\n",
    )
    .unwrap();
    assert_eq!(found(&root).len(), 1);
}

#[test]
fn the_php_version_of_the_config_decides_the_rules() {
    let old = "<?php\n\ndeclare(strict_types=1);\n\nfunction a(int $b = null): void {}\n";
    for (version, is_found) in [("8.3", false), ("8.4", true)] {
        let config = format!("php-version = \"{version}\"\n");
        let (_dir, root) = project(&[("mago.toml", &config), ("a.php", old)]);
        let found = found(&root);
        assert_eq!(
            found
                .iter()
                .any(|one| one.contains(" mago/explicit-nullable-param ")),
            is_found,
            "{version}: {found:?}"
        );
    }
}

#[test]
fn an_excluded_file_beside_a_checked_one_is_named() {
    for config in [
        "[source]\nexcludes = [\"old/\"]\n",
        "[linter]\nexcludes = [\"old/\"]\n",
    ] {
        let (_dir, root) = project(&[("mago.toml", config), ("a.php", EVAL), ("old/b.php", EVAL)]);
        let report = report(&root);
        assert_eq!(told(&report), ["a.php:5:1 mago/no-eval error"], "{report}");
        let skipped = report["skipped"].to_string();
        assert!(skipped.contains("b.php"), "{report}");
        assert!(skipped.contains("left out by mago.toml"), "{report}");
    }
}

#[test]
fn a_wrong_key_stops_the_linter_only_in_the_parts_it_uses() {
    for (config, name) in [
        ("[linter]\nno-such-key = 1\n", "no-such-key"),
        (
            "[linter.rules]\nno-eval = { enabled = 3 }\n",
            "invalid `linter`",
        ),
        (
            "[linter]\nintegrations = [\"nothing\"]\n",
            "unknown integration",
        ),
        ("no-such-key = 1\n", "no-such-key"),
        ("[linter\n", "mago.toml"),
        ("version = \"0.0.1\"\n", "0.0.1"),
        ("[extension-hosts.a]\ncommand = []\n", "extension host `a`"),
        (
            "[extension-hosts.a]\ncommand = [\"./missing-worker\"]\n",
            "extension host `a`",
        ),
    ] {
        let (_dir, root) = project(&[("part/mago.toml", config), ("part/a.php", EVAL)]);
        std::fs::write(root.join("b.php"), EVAL).unwrap();
        let output = command(&root, &["."]).output().unwrap();
        let said = text(&output);
        assert_eq!(output.status.code(), Some(2), "{config}: {said}");
        assert!(said.contains(name), "{config}: {said}");
        assert!(said.contains("b.php"), "{config}: {said}");
        assert!(!said.contains("part/a.php"), "{config}: {said}");
    }
    for config in [
        "[analyzer]\nno-such-key = 1\n",
        "[guard]\nno-such-key = 1\n",
        "[extension-hosts.a]\nenabled = false\ncommand = [\"./missing-worker\"]\n",
    ] {
        let (_dir, root) = project(&[("mago.toml", config), ("a.php", EVAL)]);
        assert_eq!(found(&root), ["a.php:5:1 mago/no-eval error"], "{config}");
    }
}

#[test]
fn a_file_that_cannot_be_parsed_does_not_hide_the_others() {
    let (_dir, root) = project(&[("a.php", BROKEN), ("b.php", EVAL)]);
    let found = found(&root);
    for wanted in [
        "a.php:3:11 mago/parse error",
        "b.php:5:1 mago/no-eval error",
    ] {
        assert!(found.iter().any(|one| one == wanted), "{found:?}");
    }
}

#[test]
fn a_nul_byte_in_code_is_named_and_one_in_a_text_is_checked() {
    let head = "<?php\n\ndeclare(strict_types=1);\n\n";
    let code = format!("{EVAL}\0\n");
    let end = format!("{EVAL}\0");
    let string = format!("{head}$a = 'x\0y';\neval('a();');\n");
    let comment = format!("{head}// x\0y\neval('a();');\n");
    let html = format!("<p>\0</p>\n{EVAL}");
    let late = format!(
        "{head}// {}\n$a = 'x\0y';\neval('a();');\n",
        "x".repeat(9000)
    );
    let (_dir, root) = project(&[
        ("code.php", &code),
        ("comment.php", &comment),
        ("end.php", &end),
        ("good.php", EVAL),
        ("html.php", &html),
        ("late.php", &late),
        ("string.php", &string),
    ]);
    let report = report(&root);
    assert_eq!(
        told(&report),
        [
            "code.php:5:1 mago/no-eval error",
            "code.php:6:1 mago/syntax error",
            "comment.php:6:1 mago/no-eval error",
            "end.php:5:1 mago/no-eval error",
            "end.php:6:1 mago/syntax error",
            "good.php:5:1 mago/no-eval error",
            "html.php:4:1 mago/semantics error",
            "html.php:6:1 mago/no-eval error",
            "late.php:7:1 mago/no-eval error",
            "string.php:6:1 mago/no-eval error",
        ],
        "{report}"
    );
    let failed: Vec<&str> = report["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["message"].as_str().unwrap())
        .collect();
    assert_eq!(
        failed,
        [
            "cannot check code.php: it contains a NUL byte",
            "cannot check end.php: it contains a NUL byte",
        ],
        "{report}"
    );
    let output = command(&root, &["."]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
}

#[test]
fn fixes_keep_a_nul_byte_and_leave_a_file_alone_that_was_read_in_part() {
    let source = "<?php\n\ndeclare(strict_types=1);\n\n$list = array(1);\n";
    let string = format!("{source}$a = 'x\0y';\n");
    let code = format!("{source}\0\n");
    let (_dir, root) = project(&[
        ("code.php", &code),
        ("good.php", source),
        ("string.php", &string),
    ]);
    let output = command(&root, &["--fix", "."]).output().unwrap();
    for (name, wanted) in [
        ("code.php", code),
        ("good.php", source.replace("array(1)", "[1]")),
        ("string.php", string.replace("array(1)", "[1]")),
    ] {
        let now = std::fs::read_to_string(root.join(name)).unwrap();
        assert_eq!(now, wanted, "{name}: {}", text(&output));
    }
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
}

fn hostile() -> Vec<(String, String)> {
    let nested = |open: &str, close: &str, depth: usize| {
        format!(
            "<?php\n$a = {}1{};\n",
            open.repeat(depth),
            close.repeat(depth)
        )
    };
    let blocks = |open: &str, close: &str, depth: usize| {
        format!("<?php\n{}{}\n", open.repeat(depth), close.repeat(depth))
    };
    [
        (
            "operators",
            format!("<?php\n$a = $b{};\n", " . $b".repeat(200_000)),
        ),
        ("calls", format!("<?php\n$a{};\n", "->b()".repeat(5_000))),
        ("brackets", nested("[", "]", 20_000)),
        ("round", nested("(", ")", 20_000)),
        ("closures", nested("fn($x) => f(", ")", 2_000)),
        ("not", nested("!", "", 20_000)),
        ("braces", blocks("{", "}", 10_000)),
        ("ifs", blocks("if ($a) {", "}", 5_000)),
        (
            "elses",
            format!("<?php\nif ($a) {{}}{}\n", " else if ($a) {}".repeat(5_000)),
        ),
        ("functions", blocks("function a() {", "}", 3_000)),
        ("open", blocks("if ($a) { while (1) { [", "", 5_000)),
        (
            "types",
            format!("<?php\nfunction a({}int $a) {{}}\n", "?".repeat(10_000)),
        ),
        (
            "comment",
            format!(
                "<?php\n/** @param {}int $a */\nfunction a($a) {{}}\n",
                "array<".repeat(5_000)
            ),
        ),
    ]
    .map(|(name, text)| (format!("{name}.php"), text))
    .into()
}

#[test]
fn a_hostile_file_is_named_or_checked_and_costs_no_other_file_its_findings() {
    let hostile = hostile();
    let (_dir, root) = project(&[("rasp.toml", "[limits]\ntimeout = 2\nmemory = 2000\n")]);
    for (name, text) in &hostile {
        std::fs::write(root.join(name), text).unwrap();
    }
    for at in 0..10 {
        std::fs::write(root.join(format!("good{at}.php")), EVAL).unwrap();
    }
    let report = report(&root);
    let told = told(&report);
    for at in 0..10 {
        let wanted = format!("good{at}.php:5:1 mago/no-eval error");
        assert!(told.contains(&wanted), "{wanted}: {report}");
    }
    let failed = report["failed"].to_string();
    assert!(failed.contains("operators.php"), "{failed}");
    for (name, _) in &hostile {
        assert!(
            failed.contains(name) || told.iter().any(|one| one.starts_with(name)),
            "{name}: {failed} {told:?}"
        );
    }
    for failure in report["failed"].as_array().unwrap() {
        let failure = failure.to_string();
        assert!(failure.contains("mago's linter "), "{failure}");
        assert!(!failure.contains("good"), "{failure}");
    }
}

#[test]
fn a_hostile_file_costs_no_other_file_its_fixes() {
    let (_dir, root) = project(&[("rasp.toml", "[limits]\ntimeout = 5\n")]);
    let source = "<?php\n\ndeclare(strict_types=1);\n\n$list = array(1);\n";
    let deep = format!("<?php\n$a = $b{};\n", " . $b".repeat(20_000));
    std::fs::write(root.join("deep.php"), &deep).unwrap();
    for at in 0..10 {
        std::fs::write(root.join(format!("good{at}.php")), source).unwrap();
    }
    let output = command(&root, &["--fix", "."]).output().unwrap();
    let said = text(&output);
    for at in 0..10 {
        let now = std::fs::read_to_string(root.join(format!("good{at}.php"))).unwrap();
        assert_eq!(now, source.replace("array(1)", "[1]"), "{said}");
    }
    let is_kept = std::fs::read_to_string(root.join("deep.php")).unwrap() == deep;
    assert!(is_kept, "{said}");
}

#[test]
fn a_fix_follows_the_config_and_leaves_what_it_excludes() {
    let source = "<?php\n\ndeclare(strict_types=1);\n\n$list = array(1);\n";
    let (_dir, root) = project(&[
        ("mago.toml", "[source]\nexcludes = [\"old/\"]\n"),
        ("a.php", source),
        ("old/b.php", source),
        (
            "long/mago.toml",
            "[linter.rules]\narray-style = { style = \"long\" }\n",
        ),
        ("long/c.php", source),
        (
            "off/mago.toml",
            "[linter.rules]\narray-style = { enabled = false }\n",
        ),
        ("off/d.php", source),
    ]);
    let output = command(&root, &["--fix", "."]).output().unwrap();
    let said = text(&output);
    for (name, wanted) in [
        ("a.php", source.replace("array(1)", "[1]")),
        ("old/b.php", source.to_owned()),
        ("long/c.php", source.to_owned()),
        ("off/d.php", source.to_owned()),
    ] {
        let now = std::fs::read_to_string(root.join(name)).unwrap();
        assert_eq!(now, wanted, "{name}: {said}");
    }
}

#[test]
fn a_variable_for_the_program_of_mago_has_no_effect_and_says_so() {
    let (_dir, root) = project(&[("a.php", EVAL)]);
    let output = command(&root, &["."])
        .env("RASP_MAGO", root.join("missing"))
        .output()
        .unwrap();
    let said = text(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.contains("RASP_MAGO has no effect: rasp checks PHP files itself"),
        "{said}"
    );
}

#[test]
fn the_level_that_fails_a_run_of_mago_fails_one_of_rasp() {
    for (level, source, fails) in [
        (None, "<?php\n$a = 1;\n", true),
        (Some("error"), "<?php\n$a = 1;\n", false),
        (Some("warning"), "<?php\n$a = 1;\n", true),
        (
            None,
            "<?php\ndeclare(strict_types=1);\n$a = array(1);\n",
            false,
        ),
        (
            Some("note"),
            "<?php\ndeclare(strict_types=1);\n$a = array(1);\n",
            true,
        ),
    ] {
        let config = level.map_or_else(String::new, |level| {
            format!("[linter]\nminimum-fail-level = \"{level}\"\n")
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join("mago.toml"), config).unwrap();
        std::fs::write(dir.path().join("a.php"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "."])
            .current_dir(dir.path())
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(shown.contains("mago/"), "{level:?}: {shown}");
        assert_eq!(
            output.status.code(),
            Some(i32::from(fails)),
            "{level:?}: {shown}"
        );
    }
}

#[test]
fn a_very_small_number_does_not_stop_the_linter() {
    let source = "<?php\n\ndeclare(strict_types=1);\n\n$small = 2 ** -24;\neval('a();');\n";
    let (_dir, root) = project(&[("a.php", source)]);
    let found = found(&root);
    assert!(found.iter().any(|one| one.contains("no-eval")), "{found:?}");
}

#[test]
fn a_mago_config_above_the_project_does_not_hide_its_php() {
    let (_dir, root) = project(&[
        ("mago.toml", ""),
        ("app/composer.json", "{\"require\": {\"php\": \"^7.4\"}}"),
        ("app/a.php", "<?php\n\nenum A\n{\n    case B;\n}\n"),
    ]);
    let app = root.join("app");
    std::fs::create_dir(app.join(".git")).unwrap();
    std::fs::write(app.join("rasp.toml"), "").unwrap();
    let shown = report(&app).to_string();
    assert!(shown.contains("PHP 7.4"), "{shown}");
}

#[test]
fn a_column_counts_characters() {
    let line = "$größe = \"äöü😀\"; eval(\"1;\");";
    let source = format!("<?php\ndeclare(strict_types=1);\n{line}\n");
    let (_dir, root) = project(&[("a.php", &source)]);
    assert_eq!(found(&root), ["a.php:3:18 mago/no-eval error"]);
}

#[test]
fn a_baseline_that_cannot_be_read_is_named() {
    for baseline in [None, Some("not = [toml\n")] {
        let (_dir, root) = project(&[
            ("mago.toml", "[linter]\nbaseline = \"known.toml\"\n"),
            ("a.php", EVAL),
        ]);
        if let Some(baseline) = baseline {
            std::fs::write(root.join("known.toml"), baseline).unwrap();
        }
        let shown = text(&command(&root, &["."]).output().unwrap());
        assert!(shown.contains("cannot read the baseline"), "{shown}");
        assert!(shown.contains("no-eval"), "{shown}");
    }
}
