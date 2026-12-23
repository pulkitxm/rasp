#![cfg(feature = "sql")]

use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Output};

const WHOLE: &str = "-- sqruff:max_line_length:80\n";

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

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn shown(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .replace('\\', "/")
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn config(dialect: &str) -> String {
    format!("[sqruff]\ndialect = {dialect}\n")
}

fn same_as_whole(dialect: &str, text: &str) -> String {
    let whole = format!("{WHOLE}{text}");
    let dir = project(&[
        (".sqruff", &config(dialect)),
        ("pieces.sql", text),
        ("whole.sql", &whole),
    ]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    let made = read(dir.path(), "pieces.sql");
    let whole = read(dir.path(), "whole.sql");
    assert_eq!(whole.strip_prefix(WHOLE), Some(made.as_str()), "{dialect}");
    let output = rasp(dir.path(), &["fmt", "--check", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    made
}

struct Numbers(u64);

impl Numbers {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(end).unwrap()).unwrap()
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }

    fn value(&mut self) -> String {
        match self.below(5) {
            0 => "NULL".to_owned(),
            1 => self.below(1_000_000).to_string(),
            2 => format!("{}.{:02}", self.below(9000), self.below(100)),
            _ => {
                let count = self.below(9);
                let words: Vec<_> = (0..count)
                    .map(|_| self.pick(&["lorem", "ipsum", "it''s", "日本", "é", "a;", "(b"]))
                    .collect();
                format!("'{}'", words.join(" "))
            }
        }
    }

    fn row(&mut self, width: usize) -> String {
        let values: Vec<_> = (0..width).map(|_| self.value()).collect();
        format!("({})", values.join(self.pick(&[",", ", "])))
    }
}

#[test]
fn single_inserts_become_what_the_whole_file_becomes() {
    let mut numbers = Numbers(7);
    for dialect in ["ansi", "mysql", "postgres", "sqlite", "snowflake"] {
        let mut text = String::new();
        for index in 0..60 {
            let row = numbers.row(1 + index % 6);
            _ = writeln!(text, "INSERT INTO t{} VALUES {row};", index % 3);
        }
        drop(same_as_whole(dialect, &text));
    }
}

#[test]
fn inserts_of_many_rows_become_what_the_whole_file_becomes() {
    let mut numbers = Numbers(11);
    for separator in [",", ", ", ",\n", ",\n\t", "\n, "] {
        for (width, end) in [(2, ";\n"), (5, " ;\n"), (7, "; \n")] {
            let rows: Vec<_> = (0..50).map(|_| numbers.row(width)).collect();
            let rows = rows.join(separator);
            let text = format!("INSERT INTO t VALUES {rows}{end}SELECT  1;\n");
            drop(same_as_whole("mysql", &text));
        }
    }
}

#[test]
fn queries_become_what_the_whole_file_becomes() {
    let text = "\
-- first
SELECT  a,b FROM t WHERE a>1;

select c   FROM u;


CREATE TABLE  x (a int,  b varchar(20));
/* a ; in a comment */ SELECT 'a ;
 b' ,c FROM t;
SELECT a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r FROM some_table WHERE a = 1 AND b = 2;
WITH x AS (SELECT  1), y AS (SELECT 2) SELECT * FROM x; SELECT  2;
Select Null, true, FALSE;
";
    let made = same_as_whole("postgres", text);
    assert!(made.contains("SELECT c FROM u;"), "{made}");
    let no_end = text.trim_end();
    drop(same_as_whole("postgres", &format!("{no_end}\n\n")));
    drop(same_as_whole("postgres", no_end));
}

#[test]
fn a_statement_follows_the_case_of_the_keywords_before_it() {
    for (first, second, expected) in [
        ("select a from t", "SELECT b FROM t", "select b from t"),
        ("SELECT a FROM t", "select b from t", "SELECT b FROM t"),
    ] {
        let text = format!("{first};\n{second};\n");
        let made = same_as_whole("ansi", &text);
        assert_eq!(made, format!("{first};\n{expected};\n"));
    }
}

#[test]
fn text_with_a_semicolon_at_the_end_of_a_line_is_not_cut() {
    let body = "\
CREATE FUNCTION f() RETURNS int AS $$
BEGIN
    PERFORM  1;
    RETURN  2;
END;
$$ LANGUAGE plpgsql;
SELECT  'a;
b;
', 1;
";
    let made = same_as_whole("postgres", body);
    assert!(made.contains("    PERFORM  1;\n    RETURN  2;\n"), "{made}");
    assert!(made.contains("SELECT 'a;\nb;\n', 1;"), "{made}");
}

#[test]
fn windows_line_endings_and_a_byte_order_mark_stay() {
    let unix = "SELECT  1;\nSELECT  'é' ;\n\nSELECT  1;\nSELECT  'è' ;\n";
    let text = format!("\u{feff}{}", unix.replace('\n', "\r\n"));
    let dir = project(&[("a.sql", &text)]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    let expected = "SELECT 1;\nSELECT 'é';\n\nSELECT 1;\nSELECT 'è';\n";
    let expected = format!("\u{feff}{}", expected.replace('\n', "\r\n"));
    assert_eq!(read(dir.path(), "a.sql"), expected);
}

#[test]
fn a_large_dump_is_formatted() {
    let mut text = String::new();
    let mut expected = String::new();
    let mut index = 0;
    while text.len() < 2_000_000 {
        _ = writeln!(text, "INSERT INTO t VALUES ({index},'row {index}');");
        _ = writeln!(expected, "INSERT INTO t VALUES ({index}, 'row {index}');");
        index += 1;
    }
    let dir = project(&[("dump.sql", &text)]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(read(dir.path(), "dump.sql"), expected);
    let output = rasp(dir.path(), &["fmt", "--check", "."]);
    assert!(output.status.success(), "{}", shown(&output));
}

#[test]
fn a_large_file_names_the_statement_that_cannot_be_parsed() {
    let mut text = "INSERT INTO t VALUES (1,'a');\n".repeat(40_000);
    text.push_str("SELECT 1;\nTHIS IS  NOT (SQL;\n");
    let dir = project(&[("dump.sql", &text)]);
    let output = rasp(dir.path(), &["fmt", "."]);
    let shown = shown(&output);
    let message = "dump.sql could not be parsed as ansi SQL at line 40002";
    assert!(shown.contains(message), "{shown}");
    assert_eq!(read(dir.path(), "dump.sql"), text);
}

#[test]
fn a_statement_does_not_indent_the_ones_after_it() {
    let text = "SELECT  a FROM t UNPIVOT (a FOR b IN (c));\n\nSELECT 1;\n";
    let dir = project(&[(".sqruff", &config("sparksql")), ("a.sql", text)]);
    let output = rasp(dir.path(), &["fmt", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    let made = read(dir.path(), "a.sql");
    assert!(made.ends_with(";\n\nSELECT 1;\n"), "{made}");
}
