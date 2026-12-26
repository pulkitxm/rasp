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
        ".nothing 30000\nSELECT a FROM t;\n",
        " .timeout 30000\nSELECT a FROM t;\n",
        "SELECT a FROM\n.timeout 30000\nt WHERE;\n",
        "\\echo one \\\\ (SELECT 1;\nSELECT a FROM t;\n",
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
        "DELIMITER  $$\ncreate trigger ins after insert on film for each row begin\n    insert into film_text (film_id) values (new.film_id);\nend$$\nDELIMITER  ;\nselect a from t;\n",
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
        ("SELECT {COLUMN} FROM t WHERE WHERE a IN ({VALUES})\n", "{"),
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
fn a_name_does_not_hide_the_statement_on_the_next_line() {
    let text = "delete from \"t\" where a = $1 returning \"id\"\n\n-- two\ndelete from \"t\" where a = $1\n";
    let dir = project(&[("queries/a.sql", text)]);
    assert_eq!(unread(dir.path()).len(), 1);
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
    for args in [
        &["lint"][..],
        &["lint", "--output-format", "json"],
        &["lint", "--exit-zero"],
    ] {
        let output = rasp(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    }
    let forgiven = rasp(dir.path(), &["lint", "--exit-zero"]);
    assert_eq!(forgiven.status.code(), Some(2), "{forgiven:?}");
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
            "RELEASE x; \\gx \nSELECT  a FROM t;\n",
            "RELEASE x; \\gx \nSELECT a FROM t;\n",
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
        "CREATE TABLE t (a INT, b INT NOT);\n",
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
fn a_command_on_the_next_line_ends_a_statement() {
    for (rel, text) in [
        ("db/mysql/a.sql", "SELECT 1 AS a\n\\G\nSELECT 2 AS b;\n"),
        ("db/postgres/a.sql", "SELECT 1 AS a\n\\gexec\n"),
        ("db/postgres/b.sql", "SELECT 1 AS a -- c\n\\p\n\\g\n"),
        (
            "db/oracle/a.sql",
            "SET DEFINE OFF\nSELECT 1 AS a FROM dual\n/\n",
        ),
    ] {
        let dir = project(&[(rel, text)]);
        assert_eq!(unread(dir.path()), Vec::<String>::new(), "{text:?}");
        let ends: Vec<_> = findings(dir.path())
            .into_iter()
            .filter(|(rule, _)| rule == "sqruff/CV06")
            .collect();
        assert_eq!(ends, [], "{text:?}");
        let output = rasp(dir.path(), &["lint", "--fix", "."]);
        let after = std::fs::read_to_string(dir.path().join(rel)).unwrap();
        assert_eq!(after, text, "{output:?}");
    }
}

#[test]
fn a_command_never_hides_a_statement_behind_it() {
    for (rel, text) in [
        (
            "db/oracle/a.sql",
            "SET DEFINE OFF; SELECT x FROM WHERE (;\nselect 1 from dual;\n",
        ),
        ("db/mysql/a.sql", "SELECT b FROM t \\g SELECT x FROM (;\n"),
    ] {
        let dir = project(&[(rel, text)]);
        assert_eq!(unread(dir.path()).len(), 1, "{text:?}");
    }
}

#[test]
fn a_routine_without_its_end_stays_unread() {
    let routine = |body: &str| format!("CREATE PROCEDURE p ()\nBEGIN\n{body}\nEND");
    let good = [
        "SELECT 1;",
        "IF a THEN SELECT CASE WHEN a THEN 1 END; END IF;",
        "BEGIN END; SELECT 1;",
        "WHILE a < 1 DO SELECT 1; END WHILE;",
        "l: LOOP LEAVE l; END LOOP;",
        "REPEAT SELECT 1; UNTIL a END REPEAT;",
        "SELECT REPEAT('a', 2);",
        "SELECT IF(a, 1, 2);",
        "SELECT CASE WHEN a THEN IF(b, 1, 2) ELSE 3 END;",
        "SELECT start, end FROM t WHERE end > a;",
        "DECLARE begin INT; DECLARE end INT; SET end = 2;",
        "DECLARE EXIT HANDLER FOR SQLEXCEPTION BEGIN ROLLBACK; END;",
        "DO IF(RELEASE_LOCK('x'), 1, 0);",
        "DO REPEAT('a', 1);",
        "IF a THEN DO IF(1, 2, 3); END IF;",
        "x :LOOP LEAVE x; END LOOP x;",
        "SELECT handler, begin FROM t;",
        "CREATE TEMPORARY TABLE log (id INT, event INT); SELECT MIN(a) AS begin FROM t;",
        "l: BEGIN IF a THEN BEGIN END; END IF; END;",
    ];
    let bad = [
        "SELECT 1",
        "SELECT 1; END;",
        "BEGIN SELECT 1;",
        "WHILE a < 1 DO SELECT 1;",
        "l: LOOP SELECT 1;",
        "REPEAT SELECT 1;",
        "SELECT 1; END WHILE;",
        "SELECT 1; END LOOP;",
        "SELECT 1; END END;",
        "CREATE TEMPORARY TABLE log (id INT, event INT); SELECT 1; END LOOP;",
        "CREATE TABLE event (id INT); SELECT 1; END WHILE;",
        "SELECT 1;\nEND;\nCREATE DEFINER=CURRENT_USER() PROCEDURE q ()\nBEGIN\n  BEGIN\n  SELECT 1;",
        "SET a = 1; UNTIL a = 1 END REPEAT;",
        "SELECT 1;\nCREATE PROCEDURE q ()\nBEGIN\n  SELECT 2;",
        "WHILE a < 1 DO SELECT 1; END LOOP;",
    ];
    let bodies = good.map(|body| (body, 0)).into_iter();
    let bodies: Vec<_> = bodies.chain(bad.map(|body| (body, 1))).collect();
    let mut files = Vec::new();
    for (at, (body, count)) in bodies.iter().enumerate() {
        let text = routine(body);
        let drop = "DROP PROCEDURE IF EXISTS p;\n";
        for (kind, text) in [
            ("alone", format!("DELIMITER $$\n{text}$$\nDELIMITER ;\n")),
            (
                "after",
                format!("{drop}DELIMITER $$\n{text}$$\nDELIMITER ;\n"),
            ),
            (
                "inside",
                format!("DELIMITER $$\n{drop}{text}$$\nDELIMITER ;\n"),
            ),
            ("open", format!("DELIMITER $$\n{text};\n")),
        ] {
            files.push((format!("db/mysql/{at}_{kind}_{count}.sql"), text));
        }
    }
    let files: Vec<_> = files
        .iter()
        .map(|(rel, text)| (rel.as_str(), text.as_str()))
        .collect();
    let dir = project(&files);
    let found = unread(dir.path());
    for (rel, text) in files {
        let is_unread = found.iter().any(|line| line.contains(rel));
        assert_eq!(
            is_unread,
            rel.contains("_1.sql"),
            "{rel}: {text}\n{found:?}"
        );
    }
}

#[test]
fn sql_that_starts_like_a_command_of_sqlplus_stays_sql() {
    for (at, text) in [
        "UPDATE t SET a = 1 WHERE b = 2;\nSET c = 3 WHERE ((( d = 4;\n",
        "SELECT a FROM t;\nSTART WITH mgr IS NULL CONNECT BY PRIOR id = mgr;\n",
        "COLUMN FROM WHERE (((\nSELECT 1 FROM dual;\n",
        "PRINT (((;\n",
        "SELECT a FROM t;\nSTART  WITH a = 1;\n",
        "SELECT a FROM t;\nCONNECT BY PRIOR a = b;\n",
        "CREATE TABLE t (a NUMBER);\nCOLUMN b NUMBER;\n",
        "UPDATE t SET a = 1;\nSET echo b = 2;\n",
        "BEGIN\n  NULL;\n/\nEND;\n/\n",
        "DECLARE\n  a NUMBER;\n/\nBEGIN\n  NULL;\nEND;\n/\n",
        "BEGIN\n  x := a\n  /\n  b;\n  col := ;\nEND;\n/\n",
        "CREATE OR REPLACE PACKAGE BODY pk IS\n  PROCEDURE a IS\n  BEGIN\n    NULL;\n  END;\n/\n  PROCEDURE b IS\n  BEGIN\n    NULL;\n  END;\nEND;\n/\n",
        "SHOW ME THE MONEY FROM t WHERE\n",
    ]
    .into_iter()
    .enumerate()
    {
        let dir = project(&[("db/oracle/a.sql", text)]);
        assert_eq!(unread(dir.path()).len(), 1, "{at}: {text:?}");
    }
    let text = "SET SERVEROUTPUT ON SIZE 1000000\nSET  ECHO   OFF;\nset pages 0 lines 200\nPROMPT (from here); go on\nCOLUMN a FORMAT A10\nSTART other.sql\nSELECT a FROM t;\nEXIT\n";
    formats_to("db/oracle/a.sql", text, text);
}

#[test]
fn commands_of_psql_are_a_sign_of_postgres_and_not_of_the_driver() {
    let module = "pymysql==1.1.1\n";
    let dir = project(&[
        ("requirements.txt", module),
        ("a.sql", "\\d t\nSELECT 1;\n"),
    ]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
    assert!(note(dir.path()).contains("chose postgres for 1 file"));
}

#[test]
fn an_unrelated_dialect_needs_a_file_of_the_project_that_shows_it() {
    let broken = "INSERT INTO users (id, name) VALUES\n(1, 'ann'),\n(2 'bob');\n";
    let trailing = "INSERT INTO users (id, name) VALUES\n(1, 'ann',),\n(2, 'bob');\n";
    for text in [broken, trailing] {
        let dir = project(&[("x/q.sql", text), ("x/r.sql", "SELECT a FROM t;\n")]);
        assert_eq!(unread(dir.path()).len(), 1, "{text}");
    }
    let spark = "CREATE TABLE t (a INT) USING parquet;\n";
    let partition = "ALTER TABLE t ADD PARTITION (p = 1);\n";
    let dir = project(&[("x/a.sql", partition), ("y/b.sql", spark)]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
    let with_a_sign = format!("CREATE TABLE z (a INT AUTO_INCREMENT PRIMARY KEY);\n{broken}");
    let files = [
        ("app/requirements.txt", "PyMySQL==1.1.0\n"),
        ("e/s.sql", spark),
        ("x/1/y/q.sql", &with_a_sign),
    ];
    let dir = project(&files);
    assert_eq!(unread(dir.path()).len(), 1);
    let outside = project(&[("sibling/s.sql", spark), ("own/sub/q.sql", broken)]);
    std::fs::remove_dir(outside.path().join(".git")).unwrap();
    assert_eq!(unread(&outside.path().join("own")).len(), 1);
}

#[test]
fn a_driver_keeps_ansi_but_no_unrelated_dialect() {
    let pom = "<artifactId>mysql-connector-j</artifactId>\n";
    let other = "CREATE TABLE t (a INT, b LONG VARBINARY, PRIMARY KEY (a));\n";
    let dir = project(&[("app/pom.xml", pom), ("init/tables.sql", other)]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
    for driver in ["pymysql==1.1.1\n", "aiosqlite==0.20.0\n"] {
        for broken in [
            "INSERT INTO users (id, name) VALUES\n(1, 'ann'),\n(2 'bob');\n",
            "INSERT INTO users (id, name) VALUES\n(1, 'ann',),\n(2, 'bob');\n",
            "UPDATE t SET a = FROM t INNER JOIN u ON t.a = u.a;\n",
            "CREATE TABLE t AS SELECT FROM u;\n",
        ] {
            let dir = project(&[("app/requirements.txt", driver), ("x/q.sql", broken)]);
            assert_eq!(unread(dir.path()).len(), 1, "{driver}{broken}");
        }
    }
}

#[test]
fn no_note_asks_for_a_dialect_that_is_set() {
    let dir = project(&[
        ("rasp.toml", "[sql]\ndialect = \"postgres\"\n"),
        ("a.sql", "SELECT a FROM t WHERE;\n"),
    ]);
    assert_eq!(unread(dir.path()).len(), 1);
    assert_eq!(note(dir.path()), "");
}

#[test]
fn a_global_variable_is_a_sign_of_mysql() {
    let dir = project(&[("a.sql", "SET @@GLOBAL.max_connections = 1000;\n")]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
    assert!(note(dir.path()).contains("chose mysql for 1 file"));
}

#[test]
fn a_routine_in_a_comment_that_mysql_runs_is_named_as_unread() {
    let dump = "DELIMITER $$\n/*!50003 CREATE*/ /*!50017 DEFINER=`a`@`b`*/ /*!50003 TRIGGER `t` BEFORE INSERT ON `a` FOR EACH ROW BEGIN\n  SELECT BROKEN (((;\nEND */$$\nDELIMITER ;\n";
    let drop = "/*!50003 DROP PROCEDURE IF EXISTS `p` */;\nDELIMITER ;;\nCREATE PROCEDURE `p` ()\nBEGIN\n  SELECT 1;\nEND ;;\nDELIMITER ;\n";
    let dir = project(&[("db/mysql/dump.sql", dump), ("db/mysql/drop.sql", drop)]);
    let found = unread(dir.path());
    assert_eq!(found.len(), 1, "{found:?}");
    let line = &found[0];
    assert!(line.contains("dump.sql"), "{line}");
    assert!(
        line.contains("hides a routine from sqruff in a comment that MySQL runs at line 2"),
        "{line}"
    );
}

#[test]
fn a_routine_without_a_block_of_its_own_is_read() {
    for body in [
        "CREATE TRIGGER t1 BEFORE INSERT ON x FOR EACH ROW\nIF NEW.a = 1 THEN\n    SET NEW.a = 2;\nEND IF",
        "CREATE TRIGGER t1 BEFORE INSERT ON x FOR EACH ROW SET NEW.a = CASE WHEN NEW.b THEN 1 END",
        "CREATE EVENT e ON SCHEDULE EVERY 1 HOUR DO IF 1 THEN DELETE FROM t; END IF",
        "CREATE TABLE t (begin INT, end INT)",
        "ALTER EVENT e DO\nBEGIN\n  SELECT 1;\nEND",
        "CREATE VIEW v AS SELECT t.end FROM t",
    ] {
        let text = format!("DELIMITER //\n{body} //\nDELIMITER ;\n");
        let dir = project(&[("db/mysql/a.sql", &text)]);
        assert_eq!(unread(dir.path()), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_block_that_does_not_match_is_named_with_its_line() {
    let good = "CREATE PROCEDURE good ()\nBEGIN\n  SELECT 1;\nEND$$\n";
    for (body, problem) in [
        ("BEGIN\n  SELECT 1;\n", "a BEGIN without its END at line 7"),
        (
            "BEGIN\n  WHILE a DO\n  SELECT 1;\nEND",
            "a WHILE without its END at line 8",
        ),
        (
            "BEGIN\n  SELECT 1;\nEND WHILE;\nEND",
            "an END that closes nothing at line 9",
        ),
        (
            "BEGIN\n  SELECT 1;\nEND;\nEND",
            "an END that closes nothing at line 10",
        ),
    ] {
        let text =
            format!("DELIMITER $$\n{good}CREATE PROCEDURE p ()\n{body}$$\n{good}DELIMITER ;\n");
        let dir = project(&[("db/mysql/a.sql", &text)]);
        let found = unread(dir.path());
        assert!(
            found.len() == 1 && found[0].contains(problem),
            "{text}{found:?}"
        );
    }
}

#[test]
fn the_layout_inside_a_routine_of_a_script_stays() {
    let text = "DELIMITER $$\nCREATE PROCEDURE p (a INT)\nBEGIN\n    IF a > 1 THEN\n        WHILE a > 1 DO\n            SET a = a - 1;\n        END WHILE;\n    END IF;\n    SELECT a, b FROM t;\nEND$$\nDELIMITER ;\nSELECT a FROM t;\n";
    formats_to("db/mysql/a.sql", text, text);
    let shout = text
        .replace("SET a = a - 1", "SET a=a - 1")
        .replace("SELECT a FROM", "SELECT  a FROM");
    formats_to("db/mysql/a.sql", &shout, text);
}

#[test]
fn a_tab_after_delimiter_and_quoted_words_of_sqlplus_are_read() {
    for (file, text) in [
        (
            "db/mysql/a.sql",
            "DELIMITER\t//\nCREATE PROCEDURE p ()\nBEGIN\n  SELECT 1;\nEND //\nDELIMITER ;\n",
        ),
        (
            "db/oracle/a.sql",
            "COLUMN y HEADING 'Copied from db' FORMAT A10\nCOLUMN \"Total Sales\" FORMAT 999\nSET LINESIZE 200 UNDERLINE =\nDEFINE d = 'a (b)'\nVARIABLE x VARCHAR2(30)\nSELECT y FROM t;\n",
        ),
    ] {
        let dir = project(&[(file, text)]);
        assert_eq!(unread(dir.path()), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn lines_of_a_plsql_block_are_no_commands_of_sqlplus() {
    for line in [
        "col := ;",
        "start := ;",
        "var := * ;",
        "rem := ;",
        "pause := 1 +;",
        "host := (( ;",
    ] {
        let block = format!("BEGIN\n  a := 1;\n  {line}\n  b := 2;\nEND;\n/\n");
        let create = format!(
            "CREATE OR REPLACE PROCEDURE q IS\n  a NUMBER;\n  {line}\nBEGIN\n  NULL;\nEND;\n/\n"
        );
        let dir = project(&[("db/oracle/a.sql", &block), ("db/oracle/b.sql", &create)]);
        assert_eq!(unread(dir.path()).len(), 2, "{line}");
    }
    let text = "SET ECHO OFF\nBEGIN\n  NULL;\nEND;\n/\nSHOW ERRORS\nSELECT a FROM t;\n";
    let dir = project(&[("db/oracle/a.sql", text)]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
}

#[test]
fn whole_plsql_blocks_end_at_their_slash() {
    for block in [
        "BEGIN\n  IF a THEN NULL; END IF;\n  FOR i IN 1..3 LOOP NULL; END LOOP;\nEND;",
        "DECLARE\n  a NUMBER;\nBEGIN\n  BEGIN NULL; END;\nEND;",
        "CREATE OR REPLACE PROCEDURE q IS\n  a NUMBER;\nBEGIN\n  a := CASE WHEN a = 1 THEN 2 ELSE 3 END;\nEND q;",
        "CREATE OR REPLACE PACKAGE pk IS\n  PROCEDURE a;\nEND pk;",
        "CREATE OR REPLACE PACKAGE BODY pk IS\n  PROCEDURE a IS\n  BEGIN\n    NULL;\n  END;\nEND pk;",
        "BEGIN\n  UPDATE t SET body = 'x' WHERE a = 1;\nEND;",
        "CREATE OR REPLACE PACKAGE BODY k IS\nPROCEDURE p IS\n  PROCEDURE i IS\n  BEGIN\n    BEGIN\n      NULL;\n    END;\n  END i;\nBEGIN\n  NULL;\nEND p;\nEND k;",
        "CREATE OR REPLACE PROCEDURE p IS\n  language VARCHAR2(10);\nBEGIN\n  NULL;\nEND;",
        "CREATE OR REPLACE FUNCTION f (a NUMBER) RETURN NUMBER AS LANGUAGE JAVA NAME 'a.b()';",
        "CREATE OR REPLACE PROCEDURE p IS\n  body CLOB;\n  compound NUMBER;\n  language VARCHAR2(10);\nBEGIN\n  NULL;\nEND;",
        "CREATE OR REPLACE TYPE t AS OBJECT (\n  a NUMBER,\n  CONSTRUCTOR FUNCTION t (a NUMBER) RETURN SELF AS RESULT\n);",
        "CREATE OR REPLACE PROCEDURE p IS\nBEGIN\n  WHILE i < CASE WHEN a = 1 THEN 1 ELSE 2 END LOOP\n    i := i + 1;\n  END LOOP;\nEND;",
    ] {
        let text = format!("SET ECHO OFF\n{block}\n/\nSHOW ERRORS\nSELECT a FROM t;\n");
        let dir = project(&[("db/oracle/a.sql", &text)]);
        assert_eq!(unread(dir.path()), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_comment_for_mysql_without_a_routine_is_left_alone() {
    let text = "DELIMITER $$\n/*!40000 ALTER TABLE event DISABLE KEYS */$$\n/*!50003 ALTER EVENT e ENABLE */$$\n/*!50003 CREATE TABLE event (a INT) */$$\nCREATE PROCEDURE p ()\nBEGIN\n  SELECT 1;\nEND$$\nDELIMITER ;\n";
    let dir = project(&[("db/mysql/a.sql", text)]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
}

#[test]
fn a_routine_in_part_of_a_comment_for_mysql_is_named_as_unread() {
    for hidden in [
        "/*!50003 CREATE*/ /*!50020 DEFINER=`a`@`b` PROCEDURE p () BEGIN SELECT (((; END */",
        "/*!50003 ALTER EVENT e DO BEGIN SELECT (((; END */",
        "/*!50003 CREATE DEFINER=`user`@`localhost` PROCEDURE p () BEGIN SELECT (((; END */",
        "/*!50003 CREATE*/ /*!50020 DEFINER='app'@'server' PROCEDURE p () BEGIN SELECT (((; END */",
        "/*!50003 DROP PROCEDURE p; CREATE PROCEDURE p () BEGIN SELECT (; END */",
    ] {
        let text = format!("DELIMITER $$\n{hidden}$$\nDELIMITER ;\n");
        let dir = project(&[("db/mysql/a.sql", &text)]);
        assert_eq!(unread(dir.path()).len(), 1, "{text}");
    }
}

#[test]
fn a_fix_that_adds_a_word_works_next_to_a_command() {
    let sqlite = "[sqruff]\ndialect = sqlite\n";
    let mysql = "[sqruff]\ndialect = mysql\nrules = all\n";
    for (rel, config, before, after) in [
        (
            "sqlite/a.sql",
            sqlite,
            ".mode csv\nselect  a b from t;\n",
            ".mode csv\nselect a as b from t;\n",
        ),
        (
            "sqlite/a.sql",
            sqlite,
            "select a b from t;\n.timeout 5\n",
            "select a as b from t;\n.timeout 5\n",
        ),
        (
            "mysql/a.sql",
            mysql,
            "DELIMITER $$\nselect a from t c join d on c.a = d.a$$\nDELIMITER ;\n",
            "DELIMITER $$\nselect a from t as c inner join d on c.a = d.a$$\nDELIMITER ;\n",
        ),
    ] {
        let dir = project(&[(".sqruff", config), (rel, before)]);
        let output = rasp(dir.path(), &["lint", "--fix", "."]);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(!said.contains("would damage"), "{said}");
        let written = std::fs::read_to_string(dir.path().join(rel)).unwrap();
        for (written, after) in written.lines().zip(after.lines()) {
            assert_eq!(written.to_lowercase(), after.to_lowercase(), "{said}");
        }
        drop(rasp(dir.path(), &["lint", "--fix", "."]));
        let again = std::fs::read_to_string(dir.path().join(rel)).unwrap();
        assert_eq!(again, written);
    }
}

#[test]
fn no_blank_line_ends_a_statement_of_sqlplus() {
    for command in ["", "set echo off\n"] {
        let text = format!(
            "{command}with c as (select 1 as a from dual)\nselect a from c;\nprompt done\n"
        );
        let dir = project(&[
            ("rasp.toml", "[sql]\ndialect = \"oracle\"\n"),
            ("a.sql", &text),
        ]);
        for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
            drop(rasp(dir.path(), args));
            let written = std::fs::read_to_string(dir.path().join("a.sql")).unwrap();
            assert!(!written.contains("\n\n"), "{written}");
        }
        let rules: Vec<_> = findings(dir.path())
            .into_iter()
            .map(|(rule, _)| rule)
            .collect();
        assert!(rules.contains(&"sqruff/LT08".to_owned()), "{rules:?}");
    }
}

#[test]
fn copied_rows_after_a_tab_are_no_sql() {
    let text = "\\copy\tt from stdin\nselect  1;\n\\.\n";
    let dir = project(&[
        ("rasp.toml", "[sql]\ndialect = \"postgres\"\n"),
        ("a.sql", text),
    ]);
    drop(rasp(dir.path(), &["fmt", "."]));
    let written = std::fs::read_to_string(dir.path().join("a.sql")).unwrap();
    assert_eq!(written, text);
}

#[test]
fn a_slip_is_no_sign_of_a_dialect_that_nothing_points_to() {
    let slips = [
        "INSERT INTO t (a, b) VALUES\n(1, 'ann'),\n(2 'bob');\n",
        "INSERT INTO t (a, b) VALUES\n(1, 'ann',),\n(2, 'bob');\n",
        "INSERT INTO t (a) VALUES ('ann')\nINSERT INTO t (a) VALUES ('bob')\n",
        "INSERT INTO t (a) VALUES ('ann')@@\nINSERT INTO t (a) VALUES ('bob')@@\n",
        "SELECT a FROM t WHERE a IN (1 2);\n",
        "INSERT INTO t (a, b) VALUES ('bob' 2);\n",
        "INSERT INTO t (a, b) VALUES (1 NULL);\n",
        "FROM t;\n",
        "FROM t WHERE a = 1;\n",
        "CREATE TABLE t (a int, b int,);\n",
        "CREATE TABLE t AS SELECT FROM u;\n",
        "UPDATE t SET a = FROM t INNER JOIN u ON t.a = u.a;\n",
        "UPDATE t SET a = 2 WHERE a = 1\n\nSELECT b FROM u;\n",
        "DELETE FROM t WHERE a = 1\n\nSELECT b FROM u;\n",
        "ALTER TABLE t ADD COLUMN a int\nALTER TABLE t ADD COLUMN b int;\n",
        "app.set_config('search_path', '', false);\n",
        "SELECT 10 // 3 AS x, 'see\nFROM   t   // x' AS z;\n",
        "CREATE TABLE a (x int)\nCREATE INDEX i ON a (x);\n",
        "CREATE TABLE a (x int)\nUPDATE a SET x = 1;\n",
        "CREATE TABLE a (x int) this is garbage (y);\n",
        "BEGIN\nUPDATE t SET a = 1;\nCOMMIT;\n",
        "SET a = 1\nSELECT b FROM t;\n",
        "GRANT lookup ON a TO b;\n",
        "INSERT INTO t (a, b) VALUES\n('ann' 31),\n('bob', 12);\n",
        "SELECT a FROM t WHERE b IN ('x' 'y', 'z');\n",
        "SELECT 'a' 1 FROM t;\n",
        "CREATE TABLE t (\n  id integer,\n  name text\n  primary key (id)\n);\n",
        "CREATE TABLE t (\n  id int,\n  enabled\n);\n",
        "CREATE TABLE t (a int REFERENCES u (id) DELETE CASCADE);\n",
        "SELECT 1;\n/* open\nCREATE TABLE a (;\n",
        "INSERT INTO t;\n",
        "INSERT INTO t FORMAT;\n",
        "SELECT a, count(*) FROM t GROUP BY a,;\n",
        "SELECT a FROM t WHERE a =! 1;\n",
        "ALTER TABLE t DROP CONSTRAINT c;\nGRANT lookup ON a TO b;\n",
        "ALTER TABLE t DROP CONSTRAINT c\nSELECT b FROM u;\n",
        "CREATE TABLE t (a int DEFAULT (1))\nDROP TABLE u;\n",
        "CREATE TABLE t (a int DEFAULT (1))\nthese words are no sql;\n",
        "SET a := 1\nthese words are no sql;\n",
        "BEGIN;\nALTER TABLE t DROP CONSTRAINT c\nCOMMIT;\n",
        "ALTER TABLE t DROP CONSTRAINT c\r\nDELETE FROM u;\r\n",
        "VACUUM t\nROLLBACK;\n",
        "CALL p(1)\nDELETE FROM u;\n",
        "UPDATE t SET a = 1 RETURNING a\nSELECT b FROM u;\n",
        "INSERT INTO t (a) VALUES (1) RETURNING id\nWITH q AS (SELECT 1) SELECT a FROM q;\n",
        "CREATE TABLE t (\n  id int,\n  call text\n  primary key (id)\n);\n",
        "GRANT lookup ON call TO b;\n",
        "INSERT INTO call FORMAT;\n",
        "app.regexp('search_path', '', false);\n",
        "SELECT a FROM t WHERE b =! 'x \\' call ';\n",
        "start here\nSELECT a FROM t;\n",
        "@me please review\n",
        "@me please review a/b\n",
        "SET a = ''\n\nSELECT a FROM t WHERE b REGEXP 'x';\n",
        "BEGIN\nUPDATE t SET a = 1 WHERE b REGEXP 'x';\nCOMMIT;\n",
        "CREATE TABLE t (a int DEFAULT (1))\nCREATE INDEX i ON t (a);\n",
    ];
    let names: Vec<_> = (0..slips.len()).map(|at| format!("{at}/a.sql")).collect();
    let files: Vec<_> = names.iter().map(String::as_str).zip(slips).collect();
    let dir = project(&files);
    let found = unread(dir.path());
    for (name, text) in files {
        assert!(
            found.iter().any(|line| line.contains(name)),
            "{text}{found:#?}"
        );
    }
}

#[test]
fn sql_without_a_slip_still_finds_the_dialect_that_reads_it() {
    let texts = [
        "INSERT INTO t (a) VALUES (1), (-2);\nALTER TABLE t DROP CONSTRAINT c;\n",
        "ALTER SYSTEM SET ob_vector_memory_limit_percentage = 30;\n",
        "SELECT 'a' 'b', -1, 2 FROM t;\nALTER TABLE t DROP CONSTRAINT c;\nSELECT 1",
        "ALTER TABLE t DROP CONSTRAINT c;;\n\n-- \\ is no command\nSELECT a FROM t;\n",
        "SELECT TRANSFORM (a, b) USING 'cat' AS (x, y) FROM t;\n",
        "\u{feff}ALTER TABLE t DROP CONSTRAINT c;\n",
        "SELECT a FROM t WHERE b REGEXP 'x';\n",
        "SELECT a FROM t WHERE b > cast(c AS date) + INTERVAL 30 days;\n",
        "CREATE MATERIALIZED VIEW v AS SELECT a FROM t;\nMERGE INTO t USING u ON t.a = u.a\nWHEN MATCHED THEN\n  UPDATE SET b = u.b\nWHEN NOT MATCHED THEN\n  INSERT (a) VALUES (u.a);\n",
        "WITH q AS (\n  INSERT INTO t (a) VALUES (1) RETURNING a\n)\nSELECT a FROM q;\n",
        "SELECT a FROM t\nFOR\nUPDATE;\n",
        "CREATE SYNONYM s FOR t\n/\n",
        "CREATE MATERIALIZED VIEW v AS SELECT a FROM t;\n/\n",
        "SELECT a FROM t WHERE b = 'a\\' b' AND c REGEXP 'x';\n",
        "ALTER TABLE t RENAME COLUMN a TO b;\n",
        "ALTER TABLE t ALTER COLUMN a TYPE bigint;\n",
        "ALTER TABLE t ALTER a TYPE bigint;\n",
        "ALTER TABLE t DROP PRIMARY KEY;\n",
        "COPY s.t FROM 'x.csv';\n",
        "CREATE TEMP TABLE t (a int) ON COMMIT DROP;\n",
        "TRUNCATE t RESTART IDENTITY CASCADE;\n",
        "SELECT * EXCLUDE (a) FROM t;\n",
        "ALTER TABLE t ADD COLUMN b INT DEFAULT 1 NULL, DROP CONSTRAINT c;\n",
    ];
    for text in texts {
        let dir = project(&[("db/a.sql", text)]);
        assert_eq!(unread(dir.path()), Vec::<String>::new(), "{text}");
        assert!(note(dir.path()).contains("the first that can read them"));
    }
}

#[test]
fn a_division_of_duckdb_is_no_comment_of_snowflake() {
    let text = "SELECT a // 2, 'x\n  // y' FROM t QUALIFY count(*) OVER (PARTITION BY b) = 1;\n";
    let dir = project(&[("db/a.sql", text)]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
    assert!(note(dir.path()).contains("chose duckdb for 1 file"));
}

#[test]
fn a_name_of_a_database_keeps_the_parser_from_choosing_another() {
    let text = "SELECT a FROM t WHERE b REGEXP 'x';\n";
    let dir = project(&[("postgres/a.sql", text), ("db/a.sql", text)]);
    let found = unread(dir.path());
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("as postgres SQL"), "{found:?}");
    assert!(note(dir.path()).contains("chose mysql for 1 file"));
}

#[test]
fn a_command_of_a_shell_is_a_sign_of_its_database() {
    for text in [
        "\\connect foo\nREINDEX TABLE t;\n",
        "\\set ON_ERROR_STOP on\nVACUUM t;\n",
        "LOCK TABLE t;\n\\echo done\n",
    ] {
        let dir = project(&[("db/a.sql", text)]);
        assert_eq!(unread(dir.path()), Vec::<String>::new(), "{text}");
        assert!(note(dir.path()).contains("chose postgres"), "{text}");
    }
    let dir = project(&[("db/a.sql", ".mode csv\nVACUUM;\nREINDEX t;\n")]);
    assert_eq!(unread(dir.path()), Vec::<String>::new());
    assert!(note(dir.path()).contains("chose sqlite"));
    let dir = project(&[("db/a.sql", "SELECT a FROM t WHERE (;\n-- \\connect foo\n")]);
    assert!(!note(dir.path()).contains("postgres"));
}
