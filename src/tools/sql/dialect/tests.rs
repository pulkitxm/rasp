use std::path::Path;

use sqruff_lib_core::dialects::init::DialectKind;

use super::super::config::{Settings, guess_dialect, read_more};
use super::super::fixed::{Setup, Use};
use super::{Configs, names, syntax, text};

const SAMPLES: &[(&str, &[&str])] = &[
    (
        "postgres",
        &[
            "SELECT a::text FROM t;",
            "CREATE FUNCTION f() RETURNS int AS $body$ SELECT 1 $body$ LANGUAGE sql;",
            "CREATE TABLE t (id SERIAL PRIMARY KEY);",
            "CREATE EXTENSION IF NOT EXISTS vector;",
            "CREATE TABLE t (id serial); COPY t FROM '/a.csv' DELIMITER ',' CSV;",
            "CREATE FUNCTION f(a internal) RETURNS internal AS 'MODULE_PATHNAME' LANGUAGE C;",
            "CREATE TABLE t (tags text[] NOT NULL);",
            "CREATE TYPE \"Role\" AS ENUM ('A', 'B');",
            "ALTER TABLE \"t\" ALTER COLUMN \"a\" SET DATA TYPE text;",
            "-- PostgreSQL database dump\nSELECT `a`;",
            "SELECT e'it\\'s' FROM t WHERE a @> 'b';",
        ],
    ),
    (
        "mysql",
        &[
            "SELECT `a` FROM `t`;",
            "ALTER TABLE `t` ADD value int;",
            "DELIMITER //\nCREATE TRIGGER x BEFORE INSERT ON t FOR EACH ROW SET a = 1//\nDELIMITER ;",
            "CREATE TABLE t (id int NOT NULL AUTO_INCREMENT);",
            "CREATE TABLE t (id int) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
            "/*!40101 SET character_set_client = utf8 */;",
            "INSERT INTO t VALUES (1) ON DUPLICATE KEY UPDATE a = 2;",
            "# a comment\nINSERT IGNORE INTO t VALUES ('it\\'s [dbo].[x] $$');",
        ],
    ),
    (
        "sqlite",
        &[
            "CREATE TABLE t (id integer PRIMARY KEY AUTOINCREMENT);",
            "PRAGMA foreign_keys = OFF;",
            "CREATE TABLE `t` (`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL);",
            "INSERT OR REPLACE INTO t VALUES (1);",
            "DROP INDEX IF EXISTS `t_a`;",
        ],
    ),
    (
        "tsql",
        &[
            "SELECT [a] FROM [dbo].[t];",
            "SELECT 1\nGO\n",
            "SELECT 1\r\ngo 5\r\nSELECT 2",
            "CREATE TABLE t (a NVARCHAR(50));",
            "DECLARE @a int = 1;",
        ],
    ),
    (
        "bigquery",
        &[
            "SELECT a FROM `project.dataset.t`;",
            "SELECT SAFE_CAST(a AS INT64) FROM t;",
        ],
    ),
    (
        "snowflake",
        &[
            "CREATE TABLE t (a VARIANT, b TIMESTAMP_NTZ);",
            "USE WAREHOUSE w;",
        ],
    ),
    (
        "redshift",
        &["CREATE TABLE t (a int) DISTSTYLE KEY DISTKEY (a) SORTKEY (a);"],
    ),
    (
        "clickhouse",
        &["CREATE TABLE t (a UInt64) ENGINE = ReplacingMergeTree() ORDER BY a;"],
    ),
    ("duckdb", &["SELECT * FROM read_csv_auto('a.csv');"]),
    (
        "oracle",
        &[
            "CREATE TABLE t (a VARCHAR2(10));",
            "SELECT SYSDATE FROM dual;",
        ],
    ),
];

const WITHOUT_A_SIGN: &[&str] = &[
    "",
    "\u{feff}",
    "SELECT a FROM t;",
    "CREATE TABLE t (id integer PRIMARY KEY, name varchar(10));",
    "-- uses `AUTO_INCREMENT` and a::text\nSELECT 1;",
    "/* CREATE EXTENSION vector; */ SELECT 1;",
    "SELECT 'AUTO_INCREMENT', 'a::text', '$$';",
    "SELECT \"serial\" FROM t;",
    "SELECT go FROM t;",
    "SELECT variant, serial, unsigned FROM t WHERE jsonb = 1;",
    "SELECT sortkey, t.variant FROM t ORDER BY serial;",
    "SELECT row_number() OVER (ORDER BY a) AS rownum FROM safe.t;",
    "CREATE INDEX variant ON t (variant, a);",
    "DROP INDEX IF EXISTS t_a;",
    "SELECT '\u{e9}\u{1f600}",
    "SELECT \"",
    "/* open",
    "$",
];

#[test]
fn the_syntax_of_a_file_names_its_dialect() {
    for (dialect, samples) in SAMPLES {
        for sample in *samples {
            let found = syntax::dialect(sample);
            assert_eq!(
                found.as_ref().map(AsRef::as_ref),
                Some(*dialect),
                "{sample}"
            );
        }
    }
}

#[test]
fn comments_strings_and_plain_sql_name_no_dialect() {
    for sample in WITHOUT_A_SIGN {
        assert_eq!(syntax::dialect(sample), None, "{sample}");
    }
}

#[test]
fn white_space_and_the_case_of_words_do_not_change_the_dialect() {
    for (_, samples) in SAMPLES {
        for sample in *samples {
            if sample.contains("--") || sample.starts_with('#') || sample.contains('\n') {
                continue;
            }
            let expected = syntax::dialect(sample);
            let spaced = sample.replace(' ', "\r\n    ");
            assert_eq!(syntax::dialect(&spaced), expected, "{spaced}");
            assert_eq!(
                syntax::dialect(&sample.to_lowercase()),
                expected,
                "{sample}"
            );
            let marked = format!("\u{feff}{sample}");
            assert_eq!(syntax::dialect(&marked), expected, "{sample}");
        }
    }
}

#[test]
fn a_very_large_text_is_read_only_in_part() {
    let mut text = "SELECT a FROM t;\n".repeat(100_000);
    text.push_str("CREATE EXTENSION vector;\n");
    assert_eq!(syntax::dialect(&text), None);
    text.insert_str(0, "CREATE EXTENSION vector;\n");
    assert_eq!(syntax::dialect(&text), Some(DialectKind::Postgres));
}

#[test]
fn a_name_counts_as_a_whole_word_only() {
    for (path, dialect) in [
        ("db/postgres/a.sql", Some("postgres")),
        ("db/PostgreSQL/a.sql", Some("postgres")),
        ("a.pg.sql", Some("postgres")),
        ("pg15/a.sql", Some("postgres")),
        ("MySQL/estado.sql", Some("mysql")),
        ("mysql/mariadb-only.sql", Some("mariadb")),
        ("schema_sqlite3.sql", Some("sqlite")),
        ("sql-server/a.sql", Some("tsql")),
        ("SQL Server/a.sql", Some("tsql")),
        ("mssql/a.sql", Some("tsql")),
        ("oracle/a.sql", Some("oracle")),
        ("mysql-to-postgres/a.sql", None),
        ("0001_init_postgres.up.sql", Some("postgres")),
        ("mysql-5.7/a.sql", Some("mysql")),
        ("queries_mysql/a.sql", Some("mysql")),
        ("11_pg_stat_monitor.down.sql", None),
        ("20231016_add_bigquery_triggers/migration.sql", None),
        ("pgx/a.sql", None),
        ("mysqlish/a.sql", None),
        ("sql/a.sql", None),
    ] {
        let found = names::dialects(Path::new(path))
            .first()
            .map(|(dialect, _)| *dialect);
        assert_eq!(found.as_ref().map(AsRef::as_ref), dialect, "{path}");
    }
}

#[test]
fn values_skip_comments_and_text() {
    let config = "// dialect: 'mysql'\n/* dialect: 'mysql' */\nexport default { url: \"dialect: 'mysql'\", 'dialect': 'postgresql', out: `./a`, dialect: `${x}` }";
    let pieces = text::pieces(config);
    assert_eq!(text::values(&pieces, "dialect"), ["postgresql"]);
    assert_eq!(text::values(&pieces, "out"), ["./a"]);
    for open in ["'", "\"a", "`a", "/*", "//", "#", "'\\", "\u{e9}'"] {
        drop(text::pieces(open));
    }
}

#[test]
fn lines_are_keys_and_values() {
    let found: Vec<_> = text::lines(
        "# a: b\n; c = d\n  \"type\": 'postgres' # why\r\n- engine: mysql\nurl = jdbc:mysql://h/a\nnothing\n",
    )
    .collect();
    assert_eq!(
        found,
        [
            ("type", "postgres"),
            ("engine", "mysql"),
            ("url", "jdbc:mysql://h/a"),
        ]
    );
}

#[test]
fn a_dialect_that_misreads_a_file_is_not_chosen() {
    let splits = "SELECT \"a\"\"b\" FROM t;\n";
    let rename = "sp_rename 'a', 'b';\n";
    let slip = "SELECT FROM t;\n";
    for (kind, text, fails) in [
        (DialectKind::Postgres, splits, [true; 3]),
        (DialectKind::Postgres, "SELECT \"a\" FROM t;\n", [false; 3]),
        (DialectKind::Postgres, slip, [false, false, true]),
        (DialectKind::Mysql, "SELECT \"\", \"\";\n", [false; 3]),
        (DialectKind::Mysql, splits, [false; 3]),
        (DialectKind::Tsql, "drop everything\n", [true; 3]),
        (DialectKind::Tsql, "exec everything\n", [false, false, true]),
        (DialectKind::Tsql, rename, [true, false, true]),
        (DialectKind::Tsql, "SELECT 1\nGO\n", [false; 3]),
        (DialectKind::Bigquery, "SELECT 1\n", [false; 3]),
    ] {
        let chosen = guess_dialect(Settings::new(), kind, false);
        let guessed = guess_dialect(Settings::new(), kind, true);
        let readings = [chosen.clone(), read_more(chosen), guessed];
        for (settings, fails) in readings.into_iter().zip(fails) {
            for used_for in [Use::Lint, Use::Fix, Use::Format] {
                let setup = Setup::of(settings.clone(), text, used_for).unwrap();
                let result = setup.lint(Path::new("a.sql"), text).unwrap();
                assert_eq!(result.has_errors(), fails, "{kind:?}: {text}");
            }
        }
    }
}

#[test]
fn the_dialects_of_the_config_are_those_of_sqruff() {
    let mut known = sqruff_lib_core::dialects::init::dialect_readout();
    known.sort_unstable();
    assert_eq!(known, crate::tools::sql_config::SQL_DIALECTS);
}

#[test]
fn a_named_config_without_a_dialect_reaches_the_helper_as_one() {
    for configs in [
        Configs::OfFolders,
        Configs::Only(None),
        Configs::Only(Some("mysql".to_owned())),
    ] {
        let sent = serde_json::to_string(&configs).unwrap();
        assert_eq!(serde_json::from_str::<Configs>(&sent).unwrap(), configs);
    }
}
