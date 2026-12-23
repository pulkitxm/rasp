#![cfg(feature = "sql")]

use std::path::Path;
use std::process::{Command, Output};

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
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn unread(root: &Path) -> Vec<String> {
    let output = rasp(root, &["lint", "--output-format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report
        .get("failed")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .map(|entry| entry["message"].as_str().unwrap().to_owned())
        .collect()
}

fn findings(root: &Path) -> Vec<(String, u64)> {
    let output = rasp(root, &["lint", "--output-format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            let rule = found["rule"].as_str().unwrap().to_owned();
            (rule, found["line"].as_u64().unwrap())
        })
        .collect()
}

fn formats_to(rel: &str, before: &str, after: &str) {
    let dir = project(&[(rel, before)]);
    let output = rasp(dir.path(), &["fmt", "."]);
    let written = std::fs::read_to_string(dir.path().join(rel)).unwrap();
    assert_eq!(written, after, "{output:?}");
    let again = rasp(dir.path(), &["fmt", "--check", "."]);
    assert!(again.status.success(), "{again:?}");
}

const SQLITE_SHELL: &str = ".timeout 30000\n.mode column\n\nPRAGMA foreign_keys=OFF;\n\nALTER TABLE adlist ADD COLUMN abp INTEGER NOT NULL DEFAULT 0;\n";
const DELIMITERS: &str = "DELIMITER //\nCREATE TRIGGER ins AFTER INSERT ON film FOR EACH ROW BEGIN\n    INSERT INTO film_text (film_id) VALUES (new.film_id);\nEND//\n\nDELIMITER ;\n\nSELECT film_id FROM film;\n";
const PSQL: &str = "\\connect app\n\nSELECT a FROM t \\gx\n\n\\echo done\nSELECT b FROM t;\n";
const SLASHES: &str =
    "SET SERVEROUTPUT ON\nPROMPT creating\nCREATE TABLE t (a NUMBER)\n/\nSELECT a FROM t;\n";

#[test]
fn commands_of_the_shells_are_no_sql() {
    for (rel, text) in [
        ("db/sqlite/15_to_16.sql", SQLITE_SHELL),
        ("db/mysql/film.sql", DELIMITERS),
        ("db/postgres/init.sql", PSQL),
        ("db/oracle/init.sql", SLASHES),
    ] {
        let dir = project(&[(rel, text)]);
        assert_eq!(unread(dir.path()), Vec::<String>::new(), "{rel}");
    }
}

#[test]
fn findings_after_a_command_keep_their_lines() {
    let dir = project(&[(
        "db/sqlite/a.sql",
        ".timeout 30000\n\nSELECT a from t;\n.print done\nSELECT b FROM t where c = 1;\n",
    )]);
    let mut lines: Vec<_> = findings(dir.path())
        .into_iter()
        .filter(|(rule, _)| rule == "sqruff/CP01")
        .map(|(_, line)| line)
        .collect();
    lines.sort_unstable();
    assert_eq!(lines, [3, 5]);
}

#[test]
fn a_command_that_hides_sql_or_is_unknown_leaves_the_file_unread() {
    for text in [
        ".timeot 30000\nSELECT a FROM t;\n",
        " .timeout 30000\nSELECT a FROM t;\n",
        "SELECT a FROM\n.timeout 30000\nt WHERE;\n",
        "\\echo one \\\\ SELEC 1;\nSELECT a FROM t;\n",
    ] {
        let dir = project(&[("db/sqlite/a.sql", text)]);
        assert_eq!(unread(dir.path()).len(), 1, "{text:?}");
        let check = rasp(dir.path(), &["fmt", "--check", "."]);
        assert!(!check.status.success(), "{text:?}: {check:?}");
    }
}

#[test]
fn formatting_keeps_commands_byte_for_byte() {
    formats_to(
        "db/sqlite/a.sql",
        ".mode   column\n.headers  on\n\nselect  a from t;\n.print   done  \nselect  b from t;",
        ".mode   column\n.headers  on\n\nselect a from t;\n.print   done  \nselect b from t;\n",
    );
    formats_to(
        "db/mysql/a.sql",
        "DELIMITER  $$\ncreate trigger ins after insert on film for each row begin\n    insert  into film_text (film_id) values (new.film_id);\nend$$\nDELIMITER  ;\nselect  a from t;\n",
        "DELIMITER  $$\ncreate trigger ins after insert on film for each row begin\ninsert into film_text (film_id) values (new.film_id);\nend$$\nDELIMITER  ;\nselect a from t;\n",
    );
}

#[test]
fn windows_line_ends_a_byte_order_mark_and_wide_letters_stay() {
    formats_to(
        "db/sqlite/a b/été.sql",
        "\u{feff}.print   été ☃\r\n\r\nselect  'été', a from t;\r\n.quit\r\n",
        "\u{feff}.print   été ☃\r\n\r\nselect 'été', a from t;\r\n.quit\r\n",
    );
}

#[test]
fn a_template_is_named_as_one() {
    for (text, tag) in [
        (
            "{% if a %}\nSELECT a FROM {{ t }} WHERE\n{% endif %}\n",
            "{%",
        ),
        ("SELECT a FROM t\n<#if b>\nWHERE b = 1\n</#if>\n;\n", "<#"),
        ("SELECT {COLUMN} FROM t WHERE a IN ({VALUES})\n", "{"),
    ] {
        let dir = project(&[("a.sql", text)]);
        let found = unread(dir.path());
        assert_eq!(found.len(), 1, "{text}");
        let named = format!("looks like a template with `{tag}` at line");
        assert!(found[0].contains(&named), "{found:?}");
        let before = std::fs::read(dir.path().join("a.sql")).unwrap();
        drop(rasp(dir.path(), &["fmt", "."]));
        drop(rasp(dir.path(), &["lint", "--fix"]));
        assert_eq!(std::fs::read(dir.path().join("a.sql")).unwrap(), before);
    }
}

fn note(root: &Path) -> String {
    let output = rasp(root, &["lint"]);
    let said = String::from_utf8(output.stderr).unwrap();
    let is_note = |line: &&str| line.contains("no SQL dialect is set");
    said.lines().find(is_note).unwrap_or_default().to_owned()
}

#[test]
fn a_statement_that_only_the_second_reading_knows_is_formatted() {
    formats_to(
        "db/sqlite/a.sql",
        "CREATE TABLE film (a int,\n  'b c'   text,\n        d);\n",
        "CREATE TABLE film (\n    a int,\n    'b c' text,\n    d\n);\n",
    );
    formats_to(
        "db/mssql/a.sql",
        "CREATE NONCLUSTERED INDEX ix ON t (a) INCLUDE   (b);\nGO\nSELECT  a FROM t;\n",
        "CREATE NONCLUSTERED INDEX ix ON t (a) INCLUDE (b);\nGO\nSELECT a FROM t;\n",
    );
}

#[test]
fn a_file_that_nothing_points_to_gets_the_dialect_that_reads_it() {
    let text = "SELECT a FROM t LATERAL VIEW explode(b) x AS c WHERE d <=> 1;\n";
    let dir = project(&[("queries/a.sql", text)]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
    assert!(
        note(dir.path()).contains("chose sparksql for 1 file"),
        "{}",
        note(dir.path())
    );
}

#[test]
fn statements_without_a_separator_stay_unread() {
    let text = "-- one\nselect \"a\"::text from \"t\" where \"b\" = $1\n\n-- two\ndelete from \"t\" where \"b\" = $1\n";
    let dir = project(&[("queries/a.sql", text)]);
    let found = unread(dir.path());
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("at line 5"), "{found:?}");
}

#[test]
fn a_dialect_that_is_set_is_the_only_one_that_is_tried() {
    let text = "SELECT a FROM t LATERAL VIEW explode(b) x AS c;\n";
    let dir = project(&[(".sqruff", "[sqruff]\ndialect = sqlite\n"), ("a.sql", text)]);
    let found = unread(dir.path());
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("as sqlite SQL at line 1"), "{found:?}");
    let dir = project(&[
        (".sqruff", "[sqruff]\ndialect = sqlite\n"),
        ("a.sql", ".timeout 1\nPRAGMA foreign_keys = OFF;\n"),
    ]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
}

#[test]
fn a_file_reads_the_same_whatever_was_read_before_it() {
    let text = "CREATE TABLE t (id BIGINT GENERATED BY DEFAULT AS IDENTITY, CHECK (id > 1));select  A from t;\n";
    let alone = project(&[("b.sql", text)]);
    let both = project(&[
        ("a.sql", "CREATE TABLE t (a INT);\nSELECT a FROM t;\n"),
        ("b.sql", text),
        ("c.sql", ".timeout\nSELECT\n"),
    ]);
    let of_b = |root: &Path| -> Vec<_> {
        let output = rasp(root, &["lint", "--output-format", "json", "b.sql"]);
        let all = rasp(root, &["lint", "--output-format", "json"]);
        [output, all]
            .iter()
            .map(|output| {
                let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
                let found = report["diagnostics"].as_array().unwrap().clone();
                found
                    .into_iter()
                    .filter(|found| found["path"] == "b.sql")
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    let expected = of_b(alone.path());
    assert_eq!(expected, of_b(both.path()));
    assert_eq!(expected[0], expected[1]);
    assert_ne!(expected[0], Vec::<serde_json::Value>::new());
}

#[test]
fn a_column_named_delimiter_is_no_command() {
    let columns = "CREATE TABLE t (\n    a int,\n    delimiter  varchar(10),\n    b int\n);\nGRANT ALL ON db.* TO u;\n";
    formats_to(
        "db/mysql/a.sql",
        columns,
        &columns.replace("delimiter  v", "delimiter v"),
    );
    let last =
        "CREATE TABLE t (\n    a int,\n    delimiter varchar(10)\n);\nGRANT ALL ON db.* TO u;\n";
    formats_to("db/mysql/a.sql", last, last);
    let text = "DELIMITER $$\nGRANT ALL ON db.* TO u$$\nDELIMITER ;\nSELECT a FROM csv\nWHERE\n    a = 1 AND\ndelimiter = ',';\nSELECT 1;\n";
    let dir = project(&[("db/mysql/a.sql", text)]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
    drop(rasp(dir.path(), &["fmt", "."]));
    let after = std::fs::read_to_string(dir.path().join("db/mysql/a.sql")).unwrap();
    assert!(after.contains("    delimiter = ',';\n"), "{after}");
}

#[test]
fn a_procedure_can_be_called_at_the_start_of_every_batch() {
    let text = "DROP STATISTICS t.s\nGO\nsp_rename 'a', 'b'\nGO 2\ndbo.sp_run 1\nGO\n";
    formats_to("db/mssql/a.sql", text, text);
}

#[test]
fn the_space_before_a_command_that_sends_a_statement_stays() {
    let text = "CREATE OPERATOR CLASS c FOR TYPE t USING btree AS OPERATOR 1 <;\nSELECT a FROM t \\gset\nSELECT 1 AS a \\watch 5\n";
    let dir = project(&[("db/postgres/a.sql", text)]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
    let output = rasp(dir.path(), &["lint"]);
    let found = String::from_utf8(output.stdout).unwrap();
    assert!(!found.contains("LT01"), "{found}");
    formats_to("db/postgres/a.sql", text, text);
}

#[test]
fn a_file_that_nothing_reads_fails_the_lint_of_the_whole_project() {
    let text = "SELECT a FROM {{ t }} WHERE;\n";
    let dir = project(&[("a.sql", text)]);
    for args in [&["lint"][..], &["lint", "--output-format", "json"]] {
        let output = rasp(dir.path(), args);
        assert!(!output.status.success(), "{args:?}: {output:?}");
    }
    assert!(rasp(dir.path(), &["lint", "--exit-zero"]).status.success());
}

#[test]
fn blanks_around_a_command_do_not_end_the_run() {
    for (rel, text, expected) in [
        (
            "db/mysql/a.sql",
            "DELIMITER $$\nCREATE TRIGGER a BEFORE INSERT ON t FOR EACH ROW BEGIN\nSET NEW.b = 1;\nEND; $$ \nDELIMITER ;\nSELECT  a FROM t;\n",
            "\nEND; $$ \nDELIMITER ;\nSELECT a FROM t;\n",
        ),
        (
            "db/oracle/a.sql",
            "SELECT 1 FROM dual;\n  SET ECHO OFF \nselect  1 FROM dual;\n",
            ";\n  SET ECHO OFF \n",
        ),
        (
            "db/postgres/a.sql",
            "RELEASE x; \\gx \nselect  a from t;\n",
            "RELEASE x; \\gx \nselect a from t;\n",
        ),
    ] {
        let dir = project(&[(rel, text)]);
        let output = rasp(dir.path(), &["fmt", "."]);
        assert!(output.status.success(), "{text:?}: {output:?}");
        let after = std::fs::read_to_string(dir.path().join(rel)).unwrap();
        assert!(after.contains(expected), "{after:?}");
        let again = rasp(dir.path(), &["fmt", "--check", "."]);
        assert!(again.status.success(), "{again:?}");
    }
}

#[test]
fn broken_sql_is_not_read_in_a_dialect_the_project_does_not_use() {
    let schema = "datasource db {\n  provider = \"postgresql\"\n}\n";
    for text in [
        "CREATE TABLE t (a INT, b INT NOTT NULL);\n",
        "CREATE TABLE t (\n    id serial PRIMARY KEY,\n    name text created_at timestamptz\n);\n",
        "SET search_path TO a b c;\nCREATE TABLE t (a INT);\n",
    ] {
        for files in [
            &[("a.sql", text)][..],
            &[
                ("prisma/schema.prisma", schema),
                ("prisma/migrations/a/migration.sql", text),
            ],
        ] {
            let dir = project(files);
            assert_eq!(unread(dir.path()).len(), 1, "{text:?}");
        }
    }
}

#[test]
fn a_command_never_hides_a_statement_behind_it() {
    for (rel, text) in [
        (
            "db/oracle/a.sql",
            "SET DEFINE OFF; SELCT x FORM y WHERE;\nselect 1 from dual;\n",
        ),
        ("db/mysql/a.sql", "SELECT b FROM t \\g SELEC x FORM ;\n"),
    ] {
        let dir = project(&[(rel, text)]);
        assert_eq!(unread(dir.path()).len(), 1, "{text:?}");
    }
}

#[test]
fn a_routine_without_its_end_stays_unread() {
    let body = |body: &str| {
        format!("DELIMITER //\nCREATE PROCEDURE p () {body}//\nDELIMITER ;\nSELECT 1;\n")
    };
    for (text, count) in [
        (body("BEGIN SELECT 1;"), 1),
        (body("BEGIN SELECT 1 END"), 1),
        (body("BEGIN SELECT 1; END; END"), 1),
        (body("BEGIN SELECT 1; END"), 0),
        (
            body("BEGIN IF a THEN SELECT CASE WHEN a THEN 1 END; END IF; END;"),
            0,
        ),
        (body("BEGIN BEGIN END; SELECT 1; END"), 0),
    ] {
        let dir = project(&[("db/mysql/a.sql", &text)]);
        assert_eq!(unread(dir.path()).len(), count, "{text:?}");
    }
}
