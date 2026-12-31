#![cfg(feature = "sql")]

use std::path::Path;
use std::process::{Command, Output};

#[path = "support/work.rs"]
mod work;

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
    work::output(
        120,
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(root)
            .env("NO_COLOR", "1")
            .env("RASP_CACHE_DIR", root.join(".cache"))
            .env_remove("GITHUB_ACTIONS"),
    )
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

fn config(dialect: &str, rules: &str) -> String {
    format!("[sqruff]\ndialect = {dialect}\nrules = {rules}\n")
}

fn formatted(dialect: &str, text: &str) -> String {
    let config = config(dialect, "all");
    let dir = project(&[(".sqruff", &config), ("dir with space/a.sql", text)]);
    let output = rasp(dir.path(), &["fmt"]);
    assert!(output.status.success(), "{text}\n{}", shown(&output));
    let once = read(dir.path(), "dir with space/a.sql");
    let output = rasp(dir.path(), &["fmt", "--check"]);
    assert!(output.status.success(), "{once}\n{}", shown(&output));
    once
}

fn fixed(dialect: &str, rules: &str, text: &str) -> String {
    let dir = project(&[(".sqruff", &config(dialect, rules)), ("a.sql", text)]);
    let output = rasp(dir.path(), &["lint", "--fix"]);
    assert!(!shown(&output).contains("damage"), "{}", shown(&output));
    assert!(!shown(&output).contains("skipped"), "{}", shown(&output));
    read(dir.path(), "a.sql")
}

fn linted(dialect: &str, rules: &str, text: &str) -> (bool, String) {
    let dir = project(&[(".sqruff", &config(dialect, rules)), ("a.sql", text)]);
    let output = rasp(dir.path(), &["lint"]);
    (output.status.success(), shown(&output))
}

fn is_clean(dialect: &str, text: &str) {
    let (good, output) = linted(dialect, "all", text);
    assert!(good && !output.contains("sqruff/"), "{text}\n{output}");
}

#[test]
fn commands_of_psql_stay_and_the_sql_around_them_is_formatted() {
    let text = "\\set ON_ERROR_STOP on\nselect   1;\n\\connect app\nselect   2\n\\gexec\n\\echo  'two  spaces'\nselect   3;\n";
    assert_eq!(
        formatted("postgres", text),
        "\\set ON_ERROR_STOP on\nselect 1;\n\\connect app\nselect 2\n\\gexec\n\\echo  'two  spaces'\nselect 3;\n"
    );
}

#[test]
fn variables_of_psql_and_marks_of_an_extension_stay() {
    for (text, expected) in [
        (
            ":RUN  select a,b from :\"t\" where c=:'c';\n:SHOW\nselect 1;\n",
            ":RUN  select\n    a,\n    b\nfrom :\"t\"\nwhere c = :'c';\n:SHOW\nselect 1;\n",
        ),
        (
            "SET ROLE :WRITER;\nGRANT SELECT ON orders  TO :READER;\n",
            "SET ROLE :WRITER;\nGRANT SELECT ON orders TO :READER;\n",
        ),
        (
            "SELECT a FROM @extschema@.orders WHERE b=@extschema@.total(1);\n",
            "SELECT a FROM @extschema@.orders\nWHERE b=@extschema@.total(1);\n",
        ),
    ] {
        assert_eq!(formatted("postgres", text), expected);
    }
}

#[test]
fn commands_of_sqlite_stay_at_the_start_of_their_line() {
    let text = ".mode csv\nCREATE TABLE a (b   INTEGER);\n.import   data.csv a\n.quit\n";
    let after = formatted("sqlite", text);
    for line in [".mode csv", ".import   data.csv a", ".quit"] {
        assert!(after.lines().any(|found| found == line), "{after}");
    }
    assert!(after.contains("(b INTEGER)"), "{after}");
}

#[test]
fn a_finding_after_a_command_names_the_line_of_the_file() {
    let (good, output) = linted("postgres", "CP01", "\\connect app\n\nSELECT 1 from a;\n");
    assert!(!good && output.contains("3:10 "), "{output}");
}

#[test]
fn slashes_end_the_statements_of_oracle_scripts() {
    let text = "SET ECHO OFF\nselect   1 from dual\n/\nselect   2 from dual\n/\n";
    let after = formatted("oracle", text);
    assert_eq!(
        after.lines().filter(|line| *line == "/").count(),
        2,
        "{after}"
    );
    assert!(after.contains("select 1 from dual"), "{after}");
}

#[test]
fn scripts_with_a_delimiter_are_formatted_as_mysql_reads_them() {
    for (text, expected) in [
        (
            "DELIMITER //\nSELECT   1//\nDELIMITER ;\nSELECT   2;\n",
            "DELIMITER //\nSELECT 1//\nDELIMITER ;\nSELECT 2;\n",
        ),
        (
            "delimiter $$\nCREATE PROCEDURE p () BEGIN SELECT   1; SELECT 2; END$$\nDELIMITER ;\n",
            "delimiter $$\nCREATE PROCEDURE p () BEGIN SELECT 1; SELECT 2; END$$\nDELIMITER ;\n",
        ),
        (
            "DELIMITER |\nSELECT   '|', 1; -- a | b\n|\nDELIMITER ;\n",
            "DELIMITER |\nSELECT\n    '|',\n    1; -- a | b\n|\nDELIMITER ;\n",
        ),
    ] {
        assert_eq!(formatted("mysql", text), expected);
        assert_eq!(fixed("mysql", "all", expected), expected);
    }
    let text = "DELIMITER //\nSELECT 1\n//\nSELECT FROM FROM //\nDELIMITER ;\n";
    let (_, output) = linted("mysql", "core", text);
    assert!(
        output.contains("could not be parsed as mysql SQL at line 4"),
        "{output}"
    );
}

#[test]
fn go_ends_a_batch_where_the_dialect_does_not_know_it() {
    let after = formatted("ansi", "select   1\nGO\nselect   2\nGO\n");
    assert_eq!(after, "select 1\nGO\nselect 2\nGO\n");
}

#[test]
fn a_template_value_keeps_every_byte_and_its_neighbours() {
    let text = "SELECT a,b FROM {{ source('x',  'y') }}   WHERE pre_{{name}}=1 AND c = '{{ d }}'\n";
    assert_eq!(
        formatted("ansi", text),
        "SELECT\n    a,\n    b\nFROM {{ source('x',  'y') }}\nWHERE pre_{{name}} = 1 AND c = '{{ d }}'\n"
    );
}

#[test]
fn a_file_with_template_code_says_what_was_not_checked() {
    let text = "SELECT a.b\nFROM {{ ref('a') }} AS a\nWHERE a.c = 1\n";
    let (good, output) = linted("ansi", "all", text);
    assert!(good, "{output}");
    assert!(output.contains("sqruff/unread"), "{output}");
    assert!(output.contains("2:6 "), "{output}");
}

#[test]
fn both_branches_of_a_template_never_become_one_expression() {
    let text = "SELECT\n    {% if a %}\n    x\n    {% else %}\n    y\n    {% endif %}\nFROM t\n";
    for rules in ["all", "AL02"] {
        assert_eq!(fixed("ansi", rules, text), text);
    }
    let after = formatted("ansi", text);
    assert_eq!(
        after.split_whitespace().collect::<Vec<_>>(),
        text.split_whitespace().collect::<Vec<_>>()
    );
}

#[test]
fn rules_that_need_every_name_do_not_judge_a_template() {
    let text = "WITH a AS (\n    SELECT 1 AS b\n)\n\nSELECT {{ columns }}\nFROM t AS u\nWHERE {{ c }} = {{ d }}\n";
    let (good, output) = linted("ansi", "all", text);
    assert!(good, "{output}");
    for rule in ["ST03", "AL05", "ST10", "RF02", "AL02"] {
        assert!(!output.contains(&["sqruff/", rule].concat()), "{output}");
    }
}

#[test]
fn rules_that_read_one_column_judge_the_columns_without_a_template_value() {
    let rest = ", {b} AS e\nFROM t\nWHERE f = '{d}' AND g = {h}\n";
    for (rule, place, column) in [
        ("AL02", "1:17 ", "count(a) c"),
        ("AL09", "1:8 ", "a AS a"),
        ("ST08", "1:16 ", "DISTINCT(a)"),
    ] {
        let text = [
            "SELECT ",
            column,
            if rule == "ST08" { "\nFROM {t}\n" } else { rest },
        ]
        .concat();
        let (good, output) = linted("bigquery", rule, &text);
        assert!(!good && output.contains(place), "{text}{output}");
        assert!(output.contains(&["sqruff/", rule].concat()), "{output}");
        assert_eq!(fixed("bigquery", rule, &text), text);
    }
    for text in [
        "SELECT '{b}' AS c, f({d}) AS e, 1 + {f} AS g, a d\n",
        "SELECT {b} AS c, a d FROM t\n",
        "SELECT b {{ c }}, a d FROM t\n",
        "WITH q AS (SELECT a FROM t WHERE {b}) SELECT a d\n",
        "SELECT a {{ from_t }};\nSELECT a d\n",
    ] {
        let (good, output) = linted("ansi", "AL02", text);
        assert!(!good && output.contains("sqruff/AL02"), "{text}{output}");
    }
    for text in [
        "SELECT\n    a,\n    b,\nFROM {t}\n",
        "WITH q AS (SELECT {a} AS b, 1 AS c,) SELECT b FROM q\n",
    ] {
        let (good, output) = linted("bigquery", "CV03", text);
        assert!(!good && output.contains("sqruff/CV03"), "{text}{output}");
    }
}

#[test]
fn a_column_with_a_template_value_is_not_judged_by_what_stands_in_its_place() {
    for (rule, text) in [
        ("AL02", "SELECT a {{ sign }} b FROM t\n"),
        ("AL02", "SELECT a, {{ b }} c FROM t\n"),
        ("AL02", "SELECT a, {% if b %} c {% endif %} d FROM t\n"),
        ("AL02", "SELECT {b} c, d AS e FROM t\n"),
        ("AL09", "SELECT {{ a }} AS {{ a }}, b AS c FROM t\n"),
        ("AL02", "SELECT a, b {{ from_t }}, other o\n"),
        ("AL09", "SELECT a, b {{ from_t }}, other AS other\n"),
        (
            "AL09",
            "SELECT {{ a }} {from}, f(b) AS c, d AS d WHERE c = 1;\nSELECT a FROM t\n",
        ),
        (
            "AL02",
            "SELECT a {{ from_t }}, (SELECT b FROM t) AS c, other o\n",
        ),
        (
            "AL02",
            "SELECT a {{ from_t }}, other o UNION SELECT b FROM t\n",
        ),
        (
            "AL02",
            "SELECT a, b {{ from_t }}, other o WHERE EXTRACT(YEAR FROM o.d) = 2020\n",
        ),
        (
            "AL09",
            "SELECT a, b {{ from_t }}, other AS other WHERE a IS DISTINCT FROM b\n",
        ),
        (
            "AL02",
            "SELECT a, (SELECT max(b) {{ from_t }}, other o) AS c FROM t\n",
        ),
        (
            "AL02",
            "WITH q AS (SELECT a, b {{ from_t }}, other o) SELECT a FROM q\n",
        ),
        ("AL02", "SELECT * {{ from_t }}, other o\n"),
        ("AL02", "SELECT a, ? {{ from_t }}, other o\n"),
        ("AL02", "SELECT a,\n{{ from_t }}, other o\n"),
        ("AL02", "SELECT {{ a_from_t }}, other o\n"),
        ("AL02", "SELECT a {{ from_t }}, other o\nDELETE FROM t\n"),
        (
            "AL02",
            "SELECT a {{ from_t }}, other o\nUPDATE t SET a = 1 FROM u\n",
        ),
        ("AL02", "SELECT {{ a }} {{ from_t }}, other o\n"),
        ("AL02", "SELECT f(a, {{ b }}) {{ from_t }}, other o\n"),
        ("CV03", "SELECT a, {{ b }} FROM t\n"),
        ("CV03", "SELECT a, {% if b %} b {% endif %} FROM t\n"),
        ("ST08", "SELECT DISTINCT({{ columns }}) FROM t\n"),
        ("ST08", "SELECT DISTINCT(coalesce(a, {{ b }})) FROM t\n"),
        ("ST08", "SELECT DISTINCT (coalesce(a, b)) {{ op }} FROM t\n"),
        (
            "ST08",
            "SELECT DISTINCT (a, (SELECT b FROM t)) {{ op }} FROM t\n",
        ),
    ] {
        let (good, output) = linted("ansi", rule, text);
        assert!(
            !output.contains(&["sqruff/", rule].concat()),
            "{text}{output}"
        );
        assert!(
            output.contains("sqruff/unread") || !good && output.contains("could not be parsed"),
            "{text}{output}"
        );
    }
}

#[test]
fn a_clause_that_sqruff_lacks_does_not_hide_the_rest_of_the_file() {
    let cases = [
        ("ansi", "DROP TABLE a IF EXISTS;\nSELECT 1 from b;\n"),
        (
            "ansi",
            "CREATE TABLE a (b INT GENERATED BY DEFAULT AS IDENTITY);\nSELECT 1 from b;\n",
        ),
        (
            "tsql",
            "DROP INDEX IF EXISTS a ON b\nGO\nSELECT 1 from b;\n",
        ),
        (
            "tsql",
            "CREATE UNIQUE NONCLUSTERED INDEX a ON b (c)\nGO\nSELECT 1 from b;\n",
        ),
        (
            "sqlite",
            "CREATE TABLE a (b INT DEFAULT (abs(1)) NOT NULL);\nSELECT 1 from b;\n",
        ),
        (
            "sparksql",
            "SET spark.sql.ansi.enabled = true;\nSELECT 1 from b;\n",
        ),
    ];
    for (dialect, text) in cases {
        let (good, output) = linted(dialect, "CP01", text);
        assert!(!good && output.contains("sqruff/CP01"), "{text}\n{output}");
        assert!(!output.contains("could not be parsed"), "{text}\n{output}");
    }
}

#[test]
fn a_condition_that_the_grammar_reads_is_checked() {
    let text = "CREATE UNIQUE INDEX a ON b (c) WHERE d is NOT NULL\nGO\n";
    let (_, output) = linted("tsql", "CP01", text);
    assert!(
        output.contains("1:40 ") && !output.contains("sqruff/unread"),
        "{output}"
    );
}

#[test]
fn a_file_with_real_errors_still_fails() {
    for text in [
        "\\connect a\nSELECT FROM WHERE;\n",
        "SELECT {{ a }} FROM FROM b\n",
        "DROP TABLE a IF EXISTS;\nSELEC 1;\n",
    ] {
        let message = "could not be parsed as postgres SQL at line";
        let (_, output) = linted("postgres", "all", text);
        assert!(output.contains(message), "{text}\n{output}");
        let dir = project(&[(".sqruff", &config("postgres", "all")), ("a.sql", text)]);
        let output = rasp(dir.path(), &["fmt", "--check"]);
        assert!(!output.status.success(), "{text}\n{}", shown(&output));
        assert!(shown(&output).contains(message), "{}", shown(&output));
        let output = rasp(dir.path(), &["lint", "--fix"]);
        assert!(shown(&output).contains(message), "{}", shown(&output));
        assert_eq!(read(dir.path(), "a.sql"), text);
    }
}

#[test]
fn line_ends_marks_and_letters_of_every_kind_are_kept() {
    let text = "\u{feff}\\connect app\r\nselect   'é漢字🙂', ü from {{ t }};\r\n\\echo é";
    let after = formatted("postgres", text);
    assert!(after.starts_with("\u{feff}\\connect app\r\n"), "{after:?}");
    assert!(
        after.contains("'é漢字🙂'") && after.contains("{{ t }};"),
        "{after:?}"
    );
    assert!(after.contains("\\echo é"), "{after:?}");
    assert_eq!(after.matches('\n').count(), after.matches("\r\n").count());
    is_clean("postgres", "");
}

#[test]
fn a_configured_template_engine_is_not_replaced() {
    let config = "[sqruff]\ndialect = ansi\ntemplater = placeholder\n\n[sqruff:templater:placeholder]\nparam_style = colon\n";
    let dir = project(&[
        (".sqruff", config),
        ("a.sql", "SELECT   {{ a }} FROM FROM b\n"),
    ]);
    let output = rasp(dir.path(), &["fmt", "--check"]);
    assert!(!output.status.success(), "{}", shown(&output));
}

const CLAUSES: &[(&str, &str, &str)] = &[
    ("ansi", "DROP TABLE a IF EXISTS;\n", ""),
    (
        "ansi",
        "CREATE TABLE a (b INT GENERATED ALWAYS AS IDENTITY);\n",
        "",
    ),
    (
        "db2",
        "CREATE TABLE a (b INT NOT NULL GENERATED BY DEFAULT AS IDENTITY);\n",
        "",
    ),
    (
        "ansi",
        "CREATE TABLE a (b INT GENERATED BY DEFAULT AS IDENTITY);\n",
        "",
    ),
    (
        "ansi",
        "CREATE TABLE a (b TIMESTAMP ON UPDATE CURRENT_TIMESTAMP);\n",
        "",
    ),
    ("ansi", "CREATE SCHEMA AUTHORIZATION a;\n", ""),
    ("ansi", "CREATE SCHEMA a AUTHORIZATION b;\n", ""),
    ("ansi", "UPSERT INTO a VALUES (1);\n", ""),
    ("ansi", "CREATE TABLE a (b INT) COMMENT = 'c';\n", ""),
    ("tsql", "CREATE NONCLUSTERED INDEX a ON b (c);\n", ""),
    (
        "tsql",
        "CREATE INDEX a\n    ON b (c)\n    WHERE d IS NOT NULL;\n",
        "",
    ),
    (
        "tsql",
        "CREATE INDEX a ON b (c) WITH (FILLFACTOR = 80);\n",
        "",
    ),
    ("tsql", "DROP INDEX a ON b;\n", ""),
    ("tsql", "ALTER TABLE a ALTER COLUMN b INT;\n", ""),
    (
        "tsql",
        "ALTER TABLE a SET (LOCK_ESCALATION = TABLE);\nGO\n",
        "",
    ),
    (
        "tsql",
        "ALTER TABLE a WITH NOCHECK ADD CONSTRAINT b PRIMARY KEY (c);\n",
        "",
    ),
    (
        "tsql",
        "ALTER TABLE a ADD CONSTRAINT b PRIMARY KEY CLUSTERED (c) WITH (FILLFACTOR = 80);\n",
        "",
    ),
    (
        "tsql",
        "ALTER TABLE a ADD CONSTRAINT b PRIMARY KEY CLUSTERED (c) ON [d];\n",
        "",
    ),
    ("tsql", "DEALLOCATE a;\n", ""),
    (
        "sqlite",
        "CREATE VIRTUAL TABLE a USING fts5 (b, tokenize = 'porter');\n",
        "",
    ),
    (
        "sqlite",
        "CREATE TABLE a (b TEXT) WITHOUT ROWID, STRICT;\n",
        "",
    ),
    ("sqlite", "SELECT [a] FROM b\nWHERE offset = 1;\n", ""),
    ("duckdb", "INSTALL a;\nPRAGMA threads = 4;\n", ""),
    ("duckdb", "EXPORT DATABASE 'a' (FORMAT parquet);\n", ""),
    ("duckdb", "SET VARIABLE a = 1;\n", ""),
    ("duckdb", "COPY a TO 'b.csv' (HEADER, DELIMITER ',');\n", ""),
    (
        "mysql",
        "GRANT SELECT, REPLICATION CLIENT ON *.* TO a;\n",
        "",
    ),
    (
        "postgres",
        "INSERT INTO a (b) VALUES (1) RETURNING *, (b = 1) AS c;\n",
        "",
    ),
    ("postgres", "CREATE USER MAPPING FOR a SERVER b;\n", ""),
    (
        "postgres",
        "CREATE OPERATOR === (LEFTARG = a, RIGHTARG = b);\n",
        "",
    ),
    (
        "oracle",
        "CREATE USER a IDENTIFIED BY b QUOTA UNLIMITED ON c;\n",
        "",
    ),
    ("oracle", "ALTER SESSION SET CONTAINER = a;\n", ""),
    ("oracle", "DROP PACKAGE BODY a;\n", ""),
];

#[test]
fn every_clause_is_read_named_and_kept() {
    let mut wrong = Vec::new();
    for (dialect, text, named) in CLAUSES {
        let (good, output) = linted(dialect, "all", text);
        let is_named = output.contains(named) && (named.is_empty() || output.contains("unread"));
        let config = config(dialect, "all");
        let dir = project(&[(".sqruff", &config), ("a.sql", text)]);
        let fmt = rasp(dir.path(), &["fmt"]);
        let fix = rasp(dir.path(), &["lint", "--fix"]);
        let kept = read(dir.path(), "a.sql") == *text;
        if !(good && is_named && fmt.status.success() && fix.status.success() && kept) {
            wrong.push(format!("{dialect} {text}{output}{}", shown(&fmt)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_clause_of_another_dialect_is_an_error() {
    for text in [
        "CREATE TABLE a (b INT ON UPDATE CURRENT_TIMESTAMP);\n",
        "CREATE TABLE a (b INT GENERATED BY AS IDENTITY);\n",
        "DROP TABLE a IF EXISTS;\n",
        "UPSERT INTO a VALUES (1);\n",
        "SELECT 1 AS a\n\n-- next\nSELECT 2 AS b;\n",
    ] {
        let (_, output) = linted("postgres", "core", text);
        assert!(
            output.contains("could not be parsed as postgres SQL"),
            "{text}\n{output}"
        );
    }
    for (dialect, text) in [
        ("tsql", "SELECT a \\ FROM FROM x\nFROM t;\n"),
        ("sqlite", "SELECT a \\ garbage )(\nFROM t;\n"),
        ("ansi", "SELECT a \\ garbage )(\nFROM t;\n"),
        ("mysql", "GRANT SELECT, ON *.* TO a;\n"),
        ("mysql", "GRANT SELECT ON a b * TO c;\n"),
        ("tsql", "CREATE INDEX a ON b (c) WHERE ((d IS NOT;\n"),
    ] {
        let (_, output) = linted(dialect, "core", text);
        assert!(
            output.contains("it could not be parsed"),
            "{text}\n{output}"
        );
    }
}

#[test]
fn a_clause_at_the_end_does_not_hide_the_semicolon() {
    let text = "DROP TABLE a IF EXISTS;\nSELECT   1 as b;\n";
    assert_eq!(
        fixed("ansi", "all", text),
        "DROP TABLE a IF EXISTS;\nSELECT 1 AS b;\n"
    );
    let (_, output) = linted(
        "postgres",
        "all",
        "SELECT 1\n\\gexec\nSELECT 2 \\gx\nSELECT 3;\n",
    );
    assert!(output.contains("no problems"), "{output}");
}

#[test]
fn a_rule_that_would_move_a_template_tag_is_left_out() {
    let lines = "SELECT   1 as x;\n";
    for (text, kept) in [
        (
            "SELECT\n    a\n    {% if b %}\n    , b\n    {% endif %}\nFROM t;\n",
            "\n    {% if b %}\n    , b\n    {% endif %}\n",
        ),
        (
            "SELECT {% if x %} DISTINCT {% endif %} a, b FROM t;\n",
            "SELECT {% if x %} DISTINCT {% endif %} a, b FROM t;\n",
        ),
        (
            "SELECT a\nFROM t\nWHERE\n    a = 1 AND\n    {% if x %}\n    b = 2 AND\n    {% endif %}\n    c = 3;\n",
            "\n    {% if x %}\n    b = 2 AND\n    {% endif %}\n",
        ),
    ] {
        let after = formatted("postgres", &[text, lines].concat());
        assert!(after.contains(kept), "{after}");
        assert!(after.ends_with("SELECT 1 AS x;\n"), "{after}");
        assert_eq!(fixed("postgres", "all", &after), after);
    }
}

#[test]
fn operators_next_to_a_template_value_get_their_spaces() {
    assert_eq!(
        formatted(
            "postgres",
            "SELECT {{ a }}||'x'||{{ a }}.b FROM {{ b }}_c WHERE {{ a }}!=1;\n"
        ),
        "SELECT {{ a }} || 'x' || {{ a }}.b FROM {{ b }}_c\nWHERE {{ a }} != 1;\n"
    );
    let (_, output) = linted("postgres", "core", "SELECT a + {{ x }}+ 1 FROM t;\n");
    assert!(output.contains("between \"{{ x }}\" and \"+\""), "{output}");
}

#[test]
fn fmt_and_fix_agree_when_only_one_statement_needs_help() {
    let text = "SELECT row FROM t;\nSELECT temp + 1 AS b FROM t;\n";
    let once = formatted("sqlite", text);
    assert_eq!(fixed("sqlite", "all", &once), once);
}

#[test]
fn indented_commands_keep_their_place() {
    let text = "\\if :a\n    \\echo hi\nSELECT 1 FROM {{ x }};\n\\endif\nSELECT 2;\n";
    assert_eq!(formatted("postgres", text), text);
    assert_eq!(fixed("postgres", "all", text), text);
}

#[test]
fn findings_beside_a_covered_word_are_kept() {
    let (_, output) = linted(
        "ansi",
        "CP01",
        "UPSERT INTO a VALUES (1);\nupsert INTO a VALUES (1);\n",
    );
    assert!(output.contains("2:1 "), "{output}");
    let text = "SELECT [row], c FROM t WHERE offset = 1;\n";
    let (_, output) = linted("sqlite", "LT09", text);
    assert!(output.contains("sqruff/LT09"), "{output}");
}

#[test]
fn unclosed_brackets_do_not_take_quadratic_time() {
    for (dialect, head, piece) in [
        ("tsql", "CREATE INDEX a ON b (c) WHERE ", "("),
        ("tsql", "CREATE PROCEDURE p @a INT = ", "("),
        ("duckdb", "PRAGMA ", "("),
        ("ansi", "", "{% else %}\n"),
    ] {
        let text = [head, &piece.repeat(30_000), "\n"].concat();
        let dir = project(&[(".sqruff", &config(dialect, "core")), ("a.sql", &text)]);
        drop(rasp(dir.path(), &["fmt"]));
        assert_eq!(read(dir.path(), "a.sql"), text);
    }
}

#[test]
fn stand_ins_never_take_part_in_a_finding() {
    for (dialect, text) in [
        (
            "tsql",
            "CREATE TABLE a (\n    CONSTRAINT ck CHECK (b > 1),\n    CONSTRAINT fk FOREIGN KEY (b) REFERENCES c (d),\n    b int\n);\n",
        ),
        (
            "tsql",
            "create table a (\n    b INT,\n    constraint ck check (b > 1)\n);\n",
        ),
        (
            "duckdb",
            "SELECT list_filter(a, LAMBDA x, y: x > y) AS b FROM t;\n",
        ),
        ("mysql", "begin;\ncommit;\n"),
    ] {
        let (good, output) = linted(dialect, "all", text);
        assert!(good && !output.contains("  error  "), "{text}\n{output}");
        assert_eq!(formatted(dialect, text), text);
    }
    let (_, output) = linted("postgres", "LT01", "SELECT %s, my_0+1 FROM t;\n");
    assert!(output.contains("between \"my_0\" and"), "{output}");
}

#[test]
fn windows_line_endings_change_no_fix() {
    let lines = "SELECT 1;\n".repeat(3);
    for text in [
        "DROP TABLE a IF EXISTS;\nselect   1;\n",
        "SELECT\n    a\n    {% if b %}\n    , b\n    {% endif %}\nFROM t;\nselect   1;\n",
    ] {
        let text = [&lines, text].concat();
        let after = fixed("ansi", "all", &text);
        assert!(after.ends_with("SELECT 1;\n"), "{after}");
        let with_returns = fixed("ansi", "all", &text.replace('\n', "\r\n"));
        assert_eq!(with_returns, after.replace('\n', "\r\n"));
    }
}

#[test]
fn a_template_value_has_no_case() {
    for (dialect, text) in [
        (
            "postgres",
            "select {{ f }}(a) as x;\nselect count(b) as y;\n",
        ),
        ("snowflake", "select $a$(a) as x;\nselect count(b) as y;\n"),
        ("postgres", "create table t (a {{ f }}, b int);\n"),
        ("tsql", "create table t (a {{ f }}, b int);\n"),
        ("postgres", "select a::{{ f }} as x;\nselect b::int as y;\n"),
    ] {
        let (good, output) = linted(dialect, "CP01,CP02,CP03,CP04,CP05", text);
        assert!(good, "{text}\n{output}");
    }
    let text = "select {{ f }}(a) as x;\nselect count(b) as y;\nselect SUM(b) as z;\n";
    let (_, output) = linted("postgres", "CP03", text);
    assert!(output.contains("3:8 "), "{output}");
}

#[test]
fn lines_that_only_look_like_a_command_are_errors() {
    for (dialect, text, line) in [
        (
            "oracle",
            "SELECT a FROM t;\nSTART WITH b = 1\nCONNECT BY PRIOR c = d;\n",
            2,
        ),
        ("oracle", "SELECT a FROM t;\nSET a = 1;\n", 2),
        ("oracle", "SELECT a FROM t\n/\nSHOW a, b FROM c WHERE;\n", 3),
        ("sqlite", "SELECT a FROM t;\n.where b = 1;\n", 2),
        ("mysql", "SELECT 1 AS a;\n\\where b = 1;\n", 2),
        ("ansi", "SELECT a FROM t\n\\where b = 1\n;\n", 2),
        ("ansi", "SELECT f(a) comment 'x' FROM t;\n", 1),
    ] {
        let (_, output) = linted(dialect, "core", text);
        let message = format!("could not be parsed as {dialect} SQL at line {line}");
        assert!(output.contains(&message), "{text}\n{output}");
    }
}

#[test]
fn odd_case_of_a_replaced_word_is_reported() {
    for (dialect, text, place) in [
        ("tsql", "ALTER TABLE a aLTER COLUMN b INT;\n", "1:15 "),
        (
            "ansi",
            "INSERT INTO t VALUES (1);\nuPSERT INTO t VALUES (1);\n",
            "2:1 ",
        ),
        (
            "redshift",
            "CREATE TABLE a (b INT, c dEC(1, 2));\n",
            "1:26 ",
        ),
    ] {
        let (good, output) = linted(dialect, "CP01,CP05", text);
        assert!(!good && output.contains(place), "{text}\n{output}");
    }
}

#[test]
fn the_end_of_a_file_is_one_line_end() {
    for (dialect, text, expected) in [
        (
            "postgres",
            "SELECT a FROM {{ x }};\n\n\n",
            "SELECT a FROM {{ x }};\n",
        ),
        (
            "sqlite",
            ".mode csv\nSELECT 1 AS a;\n\n\n",
            ".mode csv\nSELECT 1 AS a;\n",
        ),
        ("mysql", "SELECT 1 AS a\\G\n\n\n", "SELECT 1 AS a\\G\n"),
        ("tsql", "DROP INDEX a ON b;\n\n\n\n", "DROP INDEX a ON b;\n"),
        (
            "postgres",
            "SELECT 1 AS a;\n{% endif %}",
            "SELECT 1 AS a;\n{% endif %}\n",
        ),
    ] {
        let (_, output) = linted(dialect, "LT12", text);
        assert!(output.contains("sqruff/LT12"), "{text}\n{output}");
        assert_eq!(formatted(dialect, text), expected);
        assert_eq!(fixed(dialect, "all", text), expected);
    }
}

#[test]
fn an_index_with_a_condition_leaves_every_statement_to_every_rule() {
    let text = "SELECT a FROM b\nUNION\nSELECT a FROM c;\n\nCREATE INDEX a ON b (c) WHERE d = 1;\n";
    let (_, output) = linted("tsql", "AM02", text);
    assert!(
        output.contains("2:1 ") && !output.contains("sqruff/unread"),
        "{output}"
    );
}

#[test]
fn a_long_line_is_reported_with_the_clause_that_makes_it_long() {
    let options = "(PAD_INDEX = OFF, IGNORE_DUP_KEY = OFF, ALLOW_ROW_LOCKS = ON, STATISTICS = OFF)";
    let text = ["CREATE INDEX a ON b (c)\n    WITH ", options, ";\n"].concat();
    let (_, output) = linted("tsql", "LT05", &text);
    assert!(output.contains("sqruff/LT05"), "{output}");
}

#[test]
fn sql_inside_a_command_is_named() {
    let (_, output) = linted("oracle", "core", "exec pkg.p( a,b );\n");
    assert!(
        output.contains("cannot read `exec pkg.p( a,b );`"),
        "{output}"
    );
    let text = "\\echo Selecting rows\nSELECT a b FROM t;\n";
    let (_, output) = linted("ansi", "AL02", text);
    assert!(
        output.contains("2:10 ") && !output.contains("unread"),
        "{output}"
    );
}

#[test]
fn a_file_that_sqruff_reads_still_gets_the_indent_of_its_commands_fixed() {
    assert_eq!(
        fixed("postgres", "all", "SELECT 1 AS a;\n\t\\g\nselect 2 AS b;\n"),
        "SELECT 1 AS a;\n\\g\nSELECT 2 AS b;\n"
    );
}

#[test]
fn indentation_is_judged_as_in_a_file_that_sqruff_reads() {
    let query = "SELECT a\nFROM b\nWHERE c = 1\nAND (\n    d = 2\n    OR\n    d = 3\n);\n";
    let lines = |text: &str| {
        let (_, output) = linted("tsql", "LT02", text);
        let found = output.lines().filter(|line| line.contains("sqruff/LT02"));
        found.map(str::to_owned).collect::<Vec<_>>()
    };
    let covered = [query, "DROP INDEX a ON b;\n"].concat();
    assert!(lines(query).len() > 2);
    assert_eq!(lines(&covered), lines(query));
}

#[test]
fn the_word_delimiter_may_follow_the_case_of_the_file() {
    let text = "select   1;\n\ndelete from a where b = 1;\n\nDELIMITER ;\n";
    assert_eq!(
        formatted("mysql", text),
        "select 1;\n\ndelete from a\nwhere b = 1;\n\ndelimiter ;\n"
    );
}

fn is_an_error(dialect: &str, text: &str) {
    let dir = project(&[(".sqruff", &config(dialect, "LT01")), ("a.sql", text)]);
    let output = rasp(dir.path(), &["lint", "--no-cache", "a.sql"]);
    let output = shown(&output);
    assert!(output.contains("could not be parsed"), "{text}{output}");
}

#[test]
fn a_clause_in_a_wrong_place_stays_an_error() {
    for (dialect, text) in [
        ("ansi", "SELECT a ON UPDATE CURRENT_TIMESTAMP FROM t;\n"),
        ("ansi", "SELECT * FROM a GENERATED ALWAYS AS IDENTITY;\n"),
        ("ansi", "GENERATED ALWAYS AS IDENTITY;\n"),
        ("mysql", "GRANT foo bar baz ON *.* TO a;\n"),
        ("mysql", "GRANT SELECT INSERT ON *.* TO a;\n"),
        ("duckdb", "PRAGMA enable_profiling\nSELECT  1;\n"),
        ("postgres", "CREATE OPERATOR SELECT FROM\nSELECT  1;\n"),
    ] {
        is_an_error(dialect, text);
    }
}

#[test]
fn commands_without_an_end_mark_are_read() {
    for (dialect, text) in [
        ("ansi", "SELECT 1;\n\\df+\n\\dPtn\n\\zS a\nSELECT 2;\n"),
        ("vertica", "SELECT 1;\n\\e\nSELECT 2;\n"),
        ("mysql", "use a\nSELECT 1;\ntee b\nnotee\nstatus\nexit\n"),
        (
            "oracle",
            "DESC a\nHO ls\nSHUTDOWN immediate\nSELECT 1 FROM dual;\n",
        ),
        (
            "postgres",
            "SELECT 1;\n\\copy a from stdin\n1\t2 \n  b\t\n\\.\nSELECT 2;\n",
        ),
    ] {
        is_clean(dialect, text);
        assert_eq!(formatted(dialect, text), text);
    }
}

#[test]
fn a_covered_word_counts_for_the_case_of_the_others() {
    for (dialect, text, expected) in [
        (
            "mysql",
            "BEGIN;\nselect 1;\nSELECT 2;\n",
            "BEGIN;\nSELECT 1;\nSELECT 2;\n",
        ),
        ("mysql", "begin;\nSELECT 1;\n", "begin;\nselect 1;\n"),
        (
            "ansi",
            "UPSERT into a VALUES (1);\n",
            "UPSERT INTO a VALUES (1);\n",
        ),
    ] {
        assert_eq!(fixed(dialect, "CP01", text), expected);
    }
}

#[test]
fn a_large_dump_with_a_trigger_is_formatted() {
    let rows = "INSERT INTO a (b, c) VALUES (1,'d', 3);\n".repeat(4000);
    let trigger = "DELIMITER ;;\nCREATE TRIGGER x BEFORE INSERT ON a FOR EACH ROW\nBEGIN\nSET NEW.b = 1;\nEND;;\nDELIMITER ;\n";
    let after = formatted("mysql", &[&rows, trigger].concat());
    assert!(after.starts_with("INSERT INTO a (b, c) VALUES (1, 'd', 3);\n"));
    assert!(after.contains("\nDELIMITER ;;\n") && after.ends_with(";;\nDELIMITER ;\n"));
}

#[test]
fn a_tag_in_a_string_with_the_same_quotes_is_one_text() {
    for (dialect, text) in [
        (
            "tsql",
            "SELECT a FROM {{ ref('b') }}\nWHERE c = '{{ var('d') }}';\n",
        ),
        ("tsql", "SELECT a FROM b\nWHERE c = '{{ var('d') }}';\n"),
        (
            "postgres",
            "SELECT '{% if x == 'y' %}1{% endif %}' AS b FROM c;\n",
        ),
        ("oracle", "SELECT p('a {{ f('a b') }}') FROM dual;\n"),
    ] {
        assert_eq!(formatted(dialect, text), text);
        assert_eq!(fixed(dialect, "all", text), text);
        let (good, output) = linted(dialect, "all", text);
        assert!(good && output.contains("sqruff/unread"), "{text}{output}");
    }
    let text = "SELECT '{{ ' ||  a || ' }}' AS b FROM c;\n";
    assert_eq!(formatted("postgres", text), text.replace("  a", " a"));
}

#[test]
fn a_command_that_sends_a_statement_ends_it() {
    for (dialect, text) in [
        ("mysql", "SELECT 1 AS a\n\\G\nGRANT ALL ON *.* TO b;\n"),
        (
            "postgres",
            "SELECT 1 AS a\n\\gexec\n\\echo b\nSELECT 1 AS b;\n",
        ),
        ("postgres", "SELECT 1 AS a\n\\watch 5\nSELECT 2 AS b;\n"),
        ("postgres", "SELECT 1 AS a\n\\p\n\\g\nSELECT 2 AS b;\n"),
    ] {
        let (good, output) = linted(dialect, "all", text);
        assert!(good, "{text}{output}");
    }
}

#[test]
fn a_template_names_the_columns_of_a_join() {
    let text = "SELECT a FROM {{ x }} INNER JOIN b USING ({{ c }});\n";
    assert_eq!(formatted("postgres", text), text);
    let text = "SET spark.x = ${value};\n";
    assert_eq!(formatted("sparksql", text), text);
}

#[test]
fn a_key_added_with_its_column_is_read() {
    let text = "ALTER TABLE a ADD b INT NULL,\nCONSTRAINT c FOREIGN KEY (b) REFERENCES d (e);\n";
    is_clean("tsql", text);
    let text = "CREATE TABLE a (b TIMESTAMP DEFAULT (1) ON UPDATE CURRENT_TIMESTAMP);\n";
    let (_, output) = linted("mysql", "CP01", text);
    assert!(!output.contains("could not"), "{output}");
}

#[test]
fn the_nearest_settings_decide_how_a_file_is_read() {
    let text = "SELECT 1;\n\n\\connect b\nselect   2;\n";
    let dir = project(&[
        (".sqruff", &config("oracle", "all")),
        ("own dir/.sqruff", &config("postgres", "all")),
        ("a.sql", text),
        ("own dir/a.sql", text),
        ("own dir/empty.sql", ""),
    ]);
    let output = rasp(dir.path(), &["fmt"]);
    assert!(shown(&output).contains("a.sql could not be parsed as oracle SQL at line 3"));
    let check = rasp(dir.path(), &["fmt", "--check"]);
    assert_eq!(check.status.code(), Some(2), "{}", shown(&check));
    assert_eq!(read(dir.path(), "a.sql"), text);
    assert_eq!(
        read(dir.path(), "own dir/a.sql"),
        "SELECT 1;\n\n\\connect b\nSELECT 2;\n"
    );
    assert_eq!(read(dir.path(), "own dir/empty.sql"), "");
}

#[test]
fn a_mark_at_the_start_and_wide_letters_stay() {
    let text = "\u{feff}SELECT 'é日本' AS b;\r\n\r\n\\echo é 日本 🦀\r\nselect   '🦀' as c;";
    let after = formatted("postgres", text);
    assert_eq!(
        after,
        "\u{feff}SELECT 'é日本' AS b;\r\n\r\n\\echo é 日本 🦀\r\nSELECT '🦀' AS c;\r\n"
    );
}

#[cfg(unix)]
#[test]
fn a_linked_file_stays_a_link() {
    let text = "\\connect b\nselect   2;\n";
    let dir = project(&[(".sqruff", &config("postgres", "all")), ("a.sql", text)]);
    let link = dir.path().join("b.sql");
    std::os::unix::fs::symlink("a.sql", &link).expect("the link is made");
    let output = rasp(dir.path(), &["fmt"]);
    assert!(output.status.success(), "{}", shown(&output));
    let kind = std::fs::symlink_metadata(&link).expect("the link is there");
    assert!(kind.file_type().is_symlink());
    assert_eq!(read(dir.path(), "a.sql"), "\\connect b\nselect 2;\n");
}

#[test]
fn texts_that_only_look_like_a_template_stay_apart() {
    for (text, expected) in [
        (
            "SELECT '{{1,' ||  a ||  ',2}}' AS b FROM c;\n",
            "SELECT '{{1,' || a || ',2}}' AS b FROM c;\n",
        ),
        (
            "SELECT '{{a',  'b}}' FROM c;\n",
            "SELECT\n    '{{a',\n    'b}}'\nFROM c;\n",
        ),
        (
            "SELECT a FROM b WHERE c LIKE '{%a%'  AND d LIKE '%b%}';\n",
            "SELECT a FROM b\nWHERE c LIKE '{%a%' AND d LIKE '%b%}';\n",
        ),
        (
            "SELECT  '{{ a(''b'') }}' AS c;\n",
            "SELECT '{{ a(''b'') }}' AS c;\n",
        ),
    ] {
        assert_eq!(formatted("postgres", text), expected);
        let (_, output) = linted("postgres", "LT01", text);
        assert!(!output.contains("sqruff/unread"), "{output}");
    }
}

#[test]
fn a_long_text_with_many_quotes_is_read_in_one_go() {
    let text = ["SELECT  '", &"it''s {{ a ".repeat(30_000), "' AS b;\n"].concat();
    let after = formatted("postgres", &text);
    assert!(after != text && after.contains("'it''s {{ a it''s"));
}

#[test]
fn statements_without_semicolons_are_judged_one_by_one() {
    let text = "SELECT a FROM b\nUNION\nSELECT a FROM c\n\nCREATE INDEX a ON b (c) WHERE d = 1\n\nSELECT a FROM b\nUNION\nSELECT a FROM c\n";
    let (_, output) = linted("tsql", "AM02", text);
    assert!(
        output.contains("2:1 ") && output.contains("8:1 "),
        "{output}"
    );
}

#[test]
fn blank_rows_of_a_copy_are_data() {
    let text = "SELECT 1;\n\\copy a from stdin\n1\n\n\n\n2\n\\.\nSELECT 2;\n";
    is_clean("postgres", text);
    assert_eq!(formatted("postgres", text), text);
}

#[test]
fn names_of_a_block_are_no_commands() {
    let text = "BEGIN\n  a(1);\n  compute (x);\n  store (y);\nEND;\n/\n";
    let after = formatted("oracle", text);
    let types = "CREATE PROCEDURE a AS\n    b NUMBER;\n    store NUMBER := 1+2;\n    shutdown NUMBER;\nBEGIN\n    NULL;\nEND;\n/\n";
    assert_eq!(formatted("oracle", types), types.replace("1+2", "1 + 2"));
    assert!(after.contains("compute(x);\n") && after.contains("store(y);\n"));
    is_an_error(
        "oracle",
        "BEGIN\n    a := 1;\n    desc := 'a'||'b';\nEND;\n/\n",
    );
}

#[test]
fn a_label_with_the_name_of_a_command_is_code() {
    let text = "DELIMITER $$\nCREATE PROCEDURE a ()\nBEGIN\nDECLARE b INT;\n  source: LOOP\nLEAVE source;\nEND LOOP;\nEND$$\nDELIMITER ;\n";
    assert_eq!(formatted("mysql", text), text);
}
