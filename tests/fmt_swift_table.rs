use std::path::Path;
use std::process::{Command, Output};

const SOURCE: &str = "import Foundation\nstruct Wall {\nlet names = [\"red\", \"green\", \"blue\"];\nfunc paint(_ color: String, until finished: Bool, by painter: String) -> String { color }\n}\nprivate struct Roof {}\n";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Wall.swift", SOURCE);
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn write(root: &Path, path: &str, text: &str) {
    std::fs::write(root.join(path), text).unwrap();
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn formatted(root: &Path) -> String {
    write(root, "Wall.swift", SOURCE);
    let output = rasp(root, &["fmt", "."]);
    assert!(output.status.success(), "{output:?}");
    std::fs::read_to_string(root.join("Wall.swift")).unwrap()
}

#[test]
fn every_setting_does_what_it_does_in_a_swift_format_file() {
    for (table, file) in [
        ("", "{}"),
        ("print_width = 50", r#"{"lineLength": 50}"#),
        ("tab_width = 4", r#"{"indentation": {"spaces": 4}}"#),
        ("use_tabs = true", r#"{"indentation": {"tabs": 1}}"#),
        (
            "use_tabs = true\ntab_width = 30\nprint_width = 110",
            r#"{"indentation": {"tabs": 1}, "tabWidth": 30, "lineLength": 110}"#,
        ),
        (
            "print_width = 50\nline_break_before_each_argument = true",
            r#"{"lineLength": 50, "lineBreakBeforeEachArgument": true}"#,
        ),
        (
            "print_width = 40\nmultiline_trailing_comma_behavior = \"never_used\"",
            r#"{"lineLength": 40, "multilineTrailingCommaBehavior": "neverUsed"}"#,
        ),
        (
            "print_width = 40\nmulti_element_collection_trailing_commas = false",
            r#"{"lineLength": 40, "multiElementCollectionTrailingCommas": false}"#,
        ),
        (
            "file_scoped_declaration_privacy = { access_level = \"fileprivate\" }",
            r#"{"fileScopedDeclarationPrivacy": {"accessLevel": "fileprivate"}}"#,
        ),
    ] {
        let by_table = project(&[("rasp.toml", &format!("[fmt.swift]\n{table}\n"))]);
        let by_file = project(&[(".swift-format", file)]);
        assert_eq!(
            formatted(by_table.path()),
            formatted(by_file.path()),
            "{table}"
        );
    }
}

#[test]
fn a_rule_in_the_table_leaves_the_other_rules_as_they_are() {
    let dir = project(&[(
        "rasp.toml",
        "[fmt.swift.rules]\nDoNotUseSemicolons = false\n",
    )]);
    assert!(formatted(dir.path()).contains("\"blue\"];\n"));
    write(
        dir.path(),
        "rasp.toml",
        "[fmt.swift.rules]\nUseEarlyExits = true\n",
    );
    assert!(formatted(dir.path()).contains("\"blue\"]\n"));
}

#[test]
fn the_table_counts_when_another_config_is_there_too() {
    for other in [
        (
            ".swift-format",
            r#"{"lineLength": 30, "indentation": {"spaces": 8}}"#,
        ),
        (".swift-format", "{ broken"),
        (".swiftformat", "--indent 8\n"),
    ] {
        let dir = project(&[("rasp.toml", "[fmt.swift]\ntab_width = 4\n"), other]);
        let text = formatted(dir.path());
        assert!(text.contains("\n    let names = [\"red\""), "{text}");
    }
}

#[test]
fn a_changed_table_formats_the_same_file_again() {
    let dir = project(&[("rasp.toml", "[fmt.swift]\ntab_width = 4\n")]);
    let text = formatted(dir.path());
    assert!(rasp(dir.path(), &["fmt", "--check", "."]).status.success());
    write(dir.path(), "rasp.toml", "[fmt.swift]\ntab_width = 3\n");
    let output = rasp(dir.path(), &["fmt", "--check", "."]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(rasp(dir.path(), &["fmt", "."]).status.success());
    let again = std::fs::read_to_string(dir.path().join("Wall.swift")).unwrap();
    assert_eq!(again, text.replace("    ", "   "));
}

#[test]
fn a_wrong_key_or_rule_is_an_error_that_names_the_right_place() {
    for (table, reason) in [
        (
            "[fmt.swift]\nprint_widt = 50\n",
            "unknown field `print_widt`",
        ),
        (
            "[fmt.swift]\nlineLength = 50\n",
            "unknown field `lineLength`",
        ),
        (
            "[fmt.swift]\ntab_width = 1000000\n",
            "`tab_width` in [fmt.swift] is 1000000, and the largest value is 255",
        ),
        (
            "[fmt.swift]\nspaces_before_end_of_line_comments = 256\n",
            "`spaces_before_end_of_line_comments` in [fmt.swift] is 256",
        ),
        (
            "[fmt.swift.rules]\nOrderedImport = false\n",
            "unknown rule `OrderedImport` in [fmt.swift] (did you mean `OrderedImports`?)",
        ),
        (
            "[fmt.swift.rules]\nNoBlockComments = false\n",
            "set `\"swift-format/NoBlockComments\"` under [rules] instead",
        ),
    ] {
        let dir = project(&[("rasp.toml", table)]);
        let output = rasp(dir.path(), &["fmt", "."]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(reason), "{stderr}");
    }
}

#[test]
fn beside_the_table_only_rasp_toml_turns_reporting_rules_on() {
    let named = |root: &Path| {
        let output = rasp(root, &["lint", "."]);
        let said = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        said.contains("swift-format/NoLeadingUnderscores")
    };
    let file = r#"{"rules": {"NoLeadingUnderscores": true}}"#;
    let dir = project(&[(".swift-format", file)]);
    write(dir.path(), "Wall.swift", "let _wall = 1\n");
    assert!(named(dir.path()));
    write(dir.path(), "rasp.toml", "[fmt.swift]\n");
    assert!(!named(dir.path()));
    let config = "[fmt.swift]\n[rules]\n\"swift-format/NoLeadingUnderscores\" = \"error\"\n";
    write(dir.path(), "rasp.toml", config);
    assert!(named(dir.path()));
}

#[test]
fn one_named_rule_turns_on_no_other_rule() {
    let config = "[rules]\n\"swift-format/NoLeadingUnderscores\" = \"error\"\n";
    let dir = project(&[("rasp.toml", config)]);
    write(
        dir.path(),
        "Wall.swift",
        "let _wall = 1\nlet Big_wall = 2\n",
    );
    let output = rasp(dir.path(), &["lint", "."]);
    let said = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("swift-format/NoLeadingUnderscores"), "{said}");
    assert!(
        !said.contains("swift-format/AlwaysUseLowerCamelCase"),
        "{said}"
    );
}
