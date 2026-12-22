#![cfg(feature = "sql")]

use std::path::Path;
use std::process::{Command, Output, Stdio};

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (rel, text) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env_remove("GITHUB_ACTIONS");
    command
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    command(root, args).output().unwrap()
}

fn with_stdin(root: &Path, args: &[&str], text: &str) -> Output {
    let mut child = command(root, args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), text.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).replace('\\', "/")
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn config(dialect: &str, rules: &str) -> String {
    let rules = if rules.is_empty() {
        String::new()
    } else {
        format!("rules = {rules}\n")
    };
    format!("[sqruff]\ndialect = {dialect}\n{rules}")
}

fn squeezed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn formatted(dialect: &str, rules: &str, text: &str) -> Vec<String> {
    [&["fmt", "."][..], &["lint", "--fix", "."]]
        .into_iter()
        .map(|args| {
            let dir = project(&[(".sqruff", &config(dialect, rules)), ("a b/q.sql", text)]);
            let output = rasp(dir.path(), args);
            if args == ["fmt", "."] {
                assert!(output.status.success(), "{text}: {}", stderr(&output));
                let again = rasp(dir.path(), &["fmt", "--check", "."]);
                assert!(again.status.success(), "{text} is not stable");
            }
            read(dir.path(), "a b/q.sql")
        })
        .collect()
}

#[test]
fn a_column_after_a_comment_stays_a_column() {
    for (dialect, text) in [
        ("ansi", "SELECT -- c1\n    a\nFROM t;\n"),
        ("ansi", "SELECT DISTINCT -- c1\n    a\nFROM t;\n"),
        ("tsql", "SELECT TOP 5 -- c1\n    a\nFROM t;\n"),
        ("mysql", "SELECT # c1\n    a\nFROM t;\n"),
        ("ansi", "SELECT /* c1 */ -- c2\n    a\nFROM t;\n"),
    ] {
        for rules in ["all", "layout"] {
            for result in formatted(dialect, rules, text) {
                let kept = result.lines().any(|line| line.trim() == "a");
                assert!(kept, "{dialect} {rules}: {result}");
            }
        }
    }
}

#[test]
fn the_value_of_a_setting_is_kept() {
    for (dialect, text) in [
        ("hive", "SET mapreduce.job.queuename=etl-high;\n"),
        ("impala", "SET REQUEST_POOL=etl-high;\n"),
        ("sparksql", "SET spark.app.name=etl-high;\n"),
    ] {
        for result in formatted(dialect, "", text) {
            assert!(result.contains("etl-high"), "{dialect}: {result}");
        }
    }
}

#[test]
fn operator_names_of_postgres_are_kept() {
    let create = "CREATE OPERATOR <~> (LEFTARG = box, RIGHTARG = box, FUNCTION = f);\n";
    for (text, name) in [
        ("SELECT a OPERATOR(public.<%) b FROM t;\n", "<%"),
        ("SELECT a OPERATOR(pg_catalog.@>) b FROM t;\n", "@>"),
        (create, "<~>"),
    ] {
        for result in formatted("postgres", "", text) {
            assert!(result.contains(name), "{result}");
        }
    }
}

#[test]
fn a_file_that_cannot_be_parsed_is_named() {
    let broken = "SELECT  a   FROM {{ ref('x') }};\n";
    let dir = project(&[
        ("broken.sql", broken),
        ("good.sql", "SELECT  a   FROM t;\n"),
    ]);
    for _ in 0..2 {
        let output = rasp(dir.path(), &["fmt", "."]);
        assert!(output.status.success(), "{}", stderr(&output));
        let message =
            "broken.sql could not be parsed as ansi SQL at line 1, so it was left unformatted";
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
        assert!(!stderr(&output).contains("good.sql"));
    }
    assert_eq!(read(dir.path(), "broken.sql"), broken);
    assert_eq!(read(dir.path(), "good.sql"), "SELECT a FROM t;\n");
    let output = rasp(dir.path(), &["lint", "--fix", "."]);
    assert!(stderr(&output).contains("skipped broken.sql: it could not be parsed as ansi SQL"));
    let output = with_stdin(dir.path(), &["fmt", "--stdin-filepath", "x.sql"], broken);
    assert_eq!(String::from_utf8_lossy(&output.stdout), broken);
    assert!(stderr(&output).contains("x.sql could not be parsed"));
}

#[test]
fn lint_names_a_file_that_it_could_not_read_in_full() {
    let dir = project(&[("a.sql", "SELECT a FROM t\nSELECT b FROM u\n")]);
    let output = rasp(dir.path(), &["lint", "."]);
    let message = "a.sql: it could not be parsed as ansi SQL at line 2";
    assert!(stderr(&output).contains(message), "{output:?}");
    let output = rasp(dir.path(), &["lint", "--output-format", "json", "."]);
    let json = String::from_utf8_lossy(&output.stdout);
    assert!(json.contains("\"complete\": false"), "{json}");
}

#[test]
fn an_unknown_dialect_is_an_error_and_no_crash() {
    let dir = project(&[
        (".sqruff", "[sqruff]\ndialect = postgresql\n"),
        ("a.sql", "SELECT  a   FROM t;\n"),
    ]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    assert!(shown.contains("unknown dialect \"postgresql\""), "{shown}");
}

#[test]
fn a_byte_order_mark_is_kept_and_the_file_is_formatted() {
    for result in formatted("ansi", "", "\u{feff}SELECT  a   FROM t;\n") {
        assert_eq!(result, "\u{feff}SELECT a FROM t;\n");
    }
    let dir = project(&[("a.sql", "\u{feff}SELECT a FROM t;\n")]);
    let output = rasp(dir.path(), &["lint", "."]);
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn a_fix_in_a_file_with_windows_line_endings_changes_nothing_else() {
    for result in formatted(
        "ansi",
        "",
        "SELECT  'a\r\nb'   FROM t;\r\nSELECT b\r\nFROM t;\r\n",
    ) {
        assert_eq!(result, "SELECT 'a\r\nb' FROM t;\r\nSELECT b\r\nFROM t;\r\n");
    }
    for result in formatted("ansi", "", "SELECT a,b FROM t\r\n") {
        assert!(!result.replace("\r\n", "").contains('\n'), "{result:?}");
        assert_eq!(squeezed(&result), "SELECT a, b FROM t");
    }
}

#[test]
fn a_sqlfluffignore_that_cannot_be_read_stops_the_run() {
    let messy = "SELECT  a   FROM t;\n";
    let dir = project(&[
        ("db/.sqlfluffignore", "old/\n[z-a]\n"),
        ("db/old/a.sql", messy),
    ]);
    for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
        let output = rasp(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(
            stderr(&output).contains("db/.sqlfluffignore"),
            "{}",
            stderr(&output)
        );
        assert_eq!(read(dir.path(), "db/old/a.sql"), messy);
    }
}

#[test]
fn the_size_limit_on_stdin_is_that_of_the_text() {
    let large = format!("SELECT  a   FROM t;\n{}", "-- row\n".repeat(3000));
    let small = "SELECT  a   FROM t;\n";
    let dir = project(&[
        (".sqruff", "[sqruff]\nlarge_file_skip_byte_limit = 1000\n"),
        ("large.sql", &large),
        ("small.sql", small),
    ]);
    let output = with_stdin(dir.path(), &["fmt", "--stdin-filepath", "large.sql"], small);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "SELECT a FROM t;\n"
    );
    for name in ["small.sql", "new.sql"] {
        let output = with_stdin(dir.path(), &["fmt", "--stdin-filepath", name], &large);
        assert_eq!(String::from_utf8_lossy(&output.stdout), large);
        assert!(
            stderr(&output).contains("21020 bytes is over"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn a_size_limit_that_is_no_number_is_an_error() {
    let dir = project(&[
        (".sqruff", "[sqruff]\nlarge_file_skip_byte_limit = many\n"),
        ("a.sql", "SELECT  a   FROM t;\n"),
    ]);
    for args in [&["fmt", "."][..], &["lint", "."]] {
        let output = rasp(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let message = "large_file_skip_byte_limit cannot be converted to an integer";
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
    }
}

#[test]
fn large_file_skip_fail_fails_the_run() {
    let dir = project(&[
        (
            ".sqruff",
            "[sqruff]\nlarge_file_skip_byte_limit = 5\nlarge_file_skip_fail = True\n",
        ),
        ("a.sql", "SELECT a FROM t;\n"),
    ]);
    for (args, code) in [
        (&["fmt", "."][..], 2),
        (&["fmt", "--check", "."], 2),
        (&["lint", "."], 1),
        (&["lint", "--fix", "."], 1),
    ] {
        let output = rasp(dir.path(), args);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
        let shown = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            stderr(&output)
        );
        assert!(
            shown.contains("17 bytes is over the large_file_skip_byte_limit of 5"),
            "{shown}"
        );
    }
}

#[test]
fn files_of_every_shape_are_formatted_once() {
    let ansi = config("ansi", "");
    let postgres = config("postgres", "");
    let files = [
        ("empty.sql", "", ""),
        ("mark.sql", "\u{feff}", "\u{feff}"),
        ("blank.sql", "   \n\n", "\n"),
        ("no end.sql", "SELECT  a FROM t", "SELECT a FROM t\n"),
        (
            "wide.sql",
            "SELECT  'héllo 日本 😀' AS b,c FROM t -- é\n",
            "SELECT 'héllo 日本 😀' AS b, c FROM t -- é\n",
        ),
        (
            "windows.sql",
            "SELECT\r\n    a\r\n    ,b\r\nFROM t WHERE c = 'p\r\nq' AND   d = 2;\r\n",
            "SELECT\r\n    a\r\n    , b\r\nFROM t WHERE c = 'p\r\nq' AND d = 2;\r\n",
        ),
        (
            "nested/pg/cast.sql",
            "SELECT  a::int FROM t WHERE b @> c;\n",
            "SELECT a::int FROM t WHERE b @> c;\n",
        ),
    ];
    let mut all = vec![
        (".sqruff", ansi.as_str()),
        ("nested/pg/.sqruff", postgres.as_str()),
    ];
    all.extend(files.map(|(rel, text, _)| (rel, text)));
    let dir = project(&all);
    let locked = dir.path().join("windows.sql");
    let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&locked, permissions).unwrap();
    let output = rasp(dir.path(), &["fmt", "."]);
    for (rel, text, expected) in files {
        let result = read(dir.path(), rel);
        if rel == "windows.sql" && !output.status.success() {
            assert_eq!(result, text, "{}", stderr(&output));
            assert!(stderr(&output).contains(rel), "{}", stderr(&output));
        } else {
            assert_eq!(result, expected, "{rel}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_link_is_not_replaced_by_a_file() {
    let dir = project(&[("db/a.sql", "SELECT  a FROM t;\n")]);
    std::os::unix::fs::symlink("db/a.sql", dir.path().join("link.sql")).unwrap();
    let output = rasp(dir.path(), &["fmt", "."]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(dir.path().join("link.sql").is_symlink());
    assert_eq!(read(dir.path(), "db/a.sql"), "SELECT a FROM t;\n");
}

#[test]
fn a_very_large_file_is_named_and_left() {
    let large = "INSERT INTO t VALUES (1,  'a');\n".repeat(40_000);
    let dir = project(&[("dump.sql", &large)]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).contains("dump.sql"), "{}", stderr(&output));
    assert_eq!(read(dir.path(), "dump.sql"), large);
}

#[test]
fn a_setting_inside_the_file_brings_in_no_other_rules() {
    let text =
        "-- sqlfluff:max_line_length:100\nSELECT a,  b c, count(1) FROM t e WHERE x = NULL;\n";
    let dir = project(&[("a.sql", text)]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(read(dir.path(), "a.sql"), text.replace(",  b", ", b"));
}

#[test]
fn a_backslash_at_the_end_of_a_string_keeps_the_next_string() {
    let text = "SELECT 'C:\\', 'as  x, ' FROM t -- it's\n";
    let dir = project(&[("a.sql", text)]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(read(dir.path(), "a.sql"), text);
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(
        shown.contains("a.sql  formatting would damage line 1"),
        "{shown}"
    );
}

fn fixed(dialect: &str, rules: &str, text: &str) -> String {
    let dir = project(&[(".sqruff", &config(dialect, rules)), ("a.sql", text)]);
    let output = rasp(dir.path(), &["lint", "--fix", "."]);
    assert!(matches!(output.status.code(), Some(0 | 1)), "{output:?}");
    read(dir.path(), "a.sql")
}

#[test]
fn names_keep_their_case_where_it_counts() {
    for (dialect, text) in [
        ("clickhouse", "SELECT toDate(d), lower(y) FROM hits;\n"),
        (
            "clickhouse",
            "CREATE TABLE t (a UInt64, UserID String) ENGINE = MergeTree() ORDER BY tuple();\n",
        ),
        (
            "bigquery",
            "SELECT a FROM d.Orders;\nSELECT b FROM d.users;\n",
        ),
        ("mysql", "SELECT a FROM Users;\nSELECT b FROM orders;\n"),
    ] {
        let result = fixed(dialect, "", text);
        assert_eq!(
            squeezed(&result).replace([' ', ';'], ""),
            squeezed(text).replace([' ', ';'], ""),
            "{dialect}"
        );
    }
}

#[test]
fn an_alias_that_is_used_is_not_removed() {
    for (dialect, text, kept) in [
        ("oracle", "SELECT c.col.a1 FROM demo_tab2 c;\n", "demo_tab2"),
        ("tsql", "SELECT x FROM a t FOR XML AUTO;\n", "FOR XML AUTO"),
        (
            "clickhouse",
            "SELECT a.x FROM a GLOBAL JOIN b ON a.x = b.x;\n",
            "GLOBAL JOIN",
        ),
    ] {
        let result = squeezed(&fixed(dialect, "", text));
        assert!(result.contains(kept), "{dialect}: {result}");
        assert!(!result.contains("demo_tab2;"), "{result}");
        assert!(!result.contains("a FOR XML"), "{result}");
        assert!(!result.contains("AS GLOBAL"), "{result}");
    }
}

#[test]
fn a_string_stays_a_string_with_all_rules() {
    let result = fixed("clickhouse", "all", "CREATE DATABASE db COMMENT 'Hello';\n");
    assert!(result.contains("'Hello'"), "{result}");
}

#[test]
fn a_config_that_sqruff_cannot_use_is_an_error_and_no_crash() {
    for (settings, message) in [
        ("max_line_length = 80.5\n", "max_line_length"),
        ("runaway_limit = nope\n", "runaway_limit"),
        ("[sqruff:indentation]\nindent_unit = nope\n", "indent_unit"),
        (
            "[sqruff:layout:type:comma]\nline_position = natural\n",
            "line_position",
        ),
        (
            "[sqruff:layout:type:nope]\nspacing_before = touch\n",
            "nope",
        ),
    ] {
        let dir = project(&[
            (".sqruff", &format!("[sqruff]\n{settings}")),
            ("a.sql", "SELECT  a FROM t;\n"),
        ]);
        let output = rasp(dir.path(), &["fmt", "."]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let shown = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            stderr(&output)
        );
        assert!(
            shown.contains(message) && !shown.contains("panicked"),
            "{shown}"
        );
    }
    let text = "-- sqlfluff:core:rules:LT01:x\nSELECT  a FROM t;\n";
    let dir = project(&[("a.sql", text)]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(!stderr(&output).contains("panicked"), "{output:?}");
}

#[test]
fn a_bad_config_of_one_folder_does_not_stop_the_others() {
    let messy = "SELECT  a FROM t;\n";
    let dir = project(&[
        ("a.sql", messy),
        ("b/.sqruff", "[sqruff]\ndialect = nope\n"),
        ("b/b.sql", messy),
        ("c/c.sql", messy),
    ]);
    let output = rasp(dir.path(), &["lint", "--fix", "."]);
    assert!(stderr(&output).contains("b/b.sql"), "{}", stderr(&output));
    assert_eq!(read(dir.path(), "a.sql"), "SELECT a FROM t;\n");
    assert_eq!(read(dir.path(), "b/b.sql"), messy);
    assert_eq!(read(dir.path(), "c/c.sql"), "SELECT a FROM t;\n");
}

#[test]
fn columns_with_a_comment_between_them_are_still_split() {
    for text in [
        "SELECT a, /* x */ b, c FROM t;\n",
        "SELECT x, (SELECT 1 /* in */ AS one) AS y, z FROM t;\n",
    ] {
        for result in formatted("ansi", "layout", text) {
            assert!(result.lines().count() > 3, "{result}");
        }
    }
}
