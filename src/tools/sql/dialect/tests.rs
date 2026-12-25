use std::path::Path;

use sqruff_lib_core::dialects::init::DialectKind;

use super::super::config::{Settings, guess, guess_dialect, read_more};
use super::super::fixed::{Setup, Use};
use super::{COMMON, Choice, Sign, names, proof, syntax, text};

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
            "CREATE TABLE t (a text DEFAULT (datetime('now')));",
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

const SAMPLES_OF_EXTENSIONS: &[(&str, &str)] = &[
    (
        "ALTER TABLE IF EXISTS",
        "ALTER TABLE IF EXISTS t ADD COLUMN a int;",
    ),
    ("ALTER INDEX", "ALTER INDEX i RENAME TO j;"),
    ("ALTER SYSTEM", "ALTER SYSTEM SET a = 1;"),
    (
        "ALTER COLUMN x TYPE",
        "ALTER TABLE t ALTER COLUMN a TYPE bigint;",
    ),
    ("ALTER x TYPE", "ALTER TABLE t ALTER a TYPE bigint;"),
    ("DROP CONSTRAINT", "ALTER TABLE t DROP CONSTRAINT c;"),
    ("DROP PRIMARY KEY", "ALTER TABLE t DROP PRIMARY KEY;"),
    ("DROP FOREIGN KEY", "ALTER TABLE t DROP FOREIGN KEY a;"),
    (
        "RENAME CONSTRAINT",
        "ALTER TABLE t RENAME CONSTRAINT a TO b;",
    ),
    ("RENAME COLUMN", "ALTER TABLE t RENAME COLUMN a TO b;"),
    ("ADD PARTITION", "ALTER TABLE t ADD PARTITION (a = 1);"),
    ("DROP PARTITION", "ALTER TABLE t DROP PARTITION p;"),
    (
        "AS IDENTITY",
        "CREATE TABLE t (a int GENERATED BY DEFAULT AS IDENTITY);",
    ),
    ("RESTART IDENTITY", "TRUNCATE t RESTART IDENTITY CASCADE;"),
    ("TEMP TABLE", "CREATE TEMP TABLE t (a int) ON COMMIT DROP;"),
    (
        "TEMPORARY TABLE",
        "CREATE TEMPORARY TABLE t (a int) ON COMMIT DROP;",
    ),
    ("TEMP VIEW", "CREATE TEMP VIEW v AS SELECT a FROM t;"),
    (
        "TEMPORARY VIEW",
        "CREATE TEMPORARY VIEW v AS SELECT a FROM t;",
    ),
    (
        "MATERIALIZED VIEW",
        "CREATE MATERIALIZED VIEW v AS SELECT a FROM t;",
    ),
    ("CREATE STREAM", "CREATE STREAM s ON TABLE t;"),
    (
        "CREATE TASK",
        "CREATE TASK a WAREHOUSE = w SCHEDULE = '1 minute' AS SELECT 1;",
    ),
    ("CREATE STAGE", "CREATE STAGE s;"),
    ("CREATE PIPE", "CREATE PIPE p AS COPY INTO t FROM @s;"),
    ("CREATE MACRO", "CREATE MACRO f(a) AS a + 1;"),
    ("CREATE SYNONYM", "CREATE SYNONYM s FOR t;"),
    ("COMMENT ON", "COMMENT ON TABLE t IS 'x';"),
    ("COPY x", "COPY s.t FROM 'x.csv';"),
    ("REPLACE INTO", "REPLACE INTO t (a) VALUES (1);"),
    (
        "LATERAL VIEW",
        "SELECT a FROM t LATERAL VIEW explode(b) c AS d;",
    ),
    ("FROM VALUES", "SELECT a:b FROM VALUES (1), (2) AS t (a);"),
    ("* EXCEPT (", "SELECT * EXCEPT (a) FROM t;"),
    ("* EXCLUDE (", "SELECT * EXCLUDE (a) FROM t;"),
    ("ARRAY [", "SELECT ARRAY[1, 2];"),
    (
        "TRANSFORM (",
        "SELECT TRANSFORM (a, b) USING 'cat' AS (x, y) FROM t;",
    ),
    ("GROUP BY ALL", "SELECT a:b, count(*) FROM t GROUP BY ALL;"),
    (
        "WITH ROLLUP",
        "SELECT a, count(*) FROM t GROUP BY a WITH ROLLUP;",
    ),
    (
        "WITHIN GROUP",
        "SELECT listagg(a, ',') WITHIN GROUP (ORDER BY a) FROM t;",
    ),
    ("ASOF JOIN", "SELECT a:b FROM t ASOF JOIN u ON t.a = u.a;"),
    (
        "ANTI JOIN",
        "SELECT a FROM t LEFT ANTI JOIN u ON t.a = u.a;",
    ),
    (
        "SEMI JOIN",
        "SELECT a FROM t LEFT SEMI JOIN u ON t.a = u.a;",
    ),
    (
        "INTERVAL 0",
        "SELECT a FROM t WHERE b > c + INTERVAL 30 days;",
    ),
    ("TABLESAMPLE", "SELECT a FROM t TABLESAMPLE (10 ROWS);"),
    ("FOR UPDATE", "SELECT a FROM t FOR UPDATE;"),
    (
        "QUALIFY",
        "SELECT a FROM t QUALIFY count(*) OVER (PARTITION BY b) = 1;",
    ),
    (
        "PIVOT",
        "SELECT a FROM t PIVOT (sum(b) FOR c IN ('x', 'y'));",
    ),
    ("UNPIVOT", "SELECT a FROM t UNPIVOT (b FOR c IN (d, e));"),
    ("REGEXP", "SELECT a FROM t WHERE b REGEXP 'x';"),
    ("RLIKE", "SELECT a FROM t WHERE a <=> 'y' OR a RLIKE 'x';"),
    ("ILIKE", "SELECT a FROM t WHERE a @> 'x' AND b ILIKE 'y';"),
    (
        "LAMBDA",
        "SELECT list_transform(a, LAMBDA x : x + 1) FROM t;",
    ),
    ("RETURNING", "DELETE FROM t RETURNING a;"),
    (
        "ON CONFLICT",
        "INSERT INTO t (a) VALUES (1) ON CONFLICT DO NOTHING;",
    ),
    (
        "CREATE TYPE x AS ENUM (",
        "CREATE TYPE a AS ENUM ('b', 'c');",
    ),
    ("UNIQUE KEY x", "CREATE TABLE t (a int, UNIQUE KEY k (a));"),
    ("AFTER x", "ALTER TABLE t ADD COLUMN a int AFTER b;"),
    ("REINDEX", "REINDEX TABLE t;"),
    ("VACUUM", "VACUUM t;"),
    ("CALL", "CALL p(1);"),
    (
        "ADD COLUMN IF NOT EXISTS",
        "ALTER TABLE t ADD COLUMN IF NOT EXISTS a int;",
    ),
    ("DROP INDEX", "ALTER TABLE t DROP INDEX i;"),
    ("DROP KEY", "ALTER TABLE t DROP KEY a;"),
    (
        "PARTITION BY RANGE",
        "CREATE TABLE t (a int) PARTITION BY RANGE (a);",
    ),
    (
        "PARTITION BY LIST",
        "CREATE TABLE t (a int) PARTITION BY LIST (a);",
    ),
    (
        "PARTITION BY HASH",
        "CREATE TABLE t (a int) PARTITION BY HASH (a);",
    ),
    (
        "PARTITION OF",
        "CREATE TABLE t PARTITION OF u FOR VALUES FROM (1) TO (2);",
    ),
    ("ENABLE TRIGGER", "ALTER TABLE t ENABLE TRIGGER a;"),
    ("DISABLE TRIGGER", "ALTER TABLE t DISABLE TRIGGER a;"),
    ("SIMILAR TO", "SELECT a FROM t WHERE a SIMILAR TO 'x';"),
    (
        "DELETE FROM x USING",
        "DELETE FROM t USING u WHERE t.a = u.a;",
    ),
    ("INSERT INTO x SET", "INSERT INTO t SET a = 1;"),
    ("FOR SHARE", "SELECT a FROM t FOR SHARE;"),
    ("FULLTEXT", "CREATE FULLTEXT INDEX i ON t (a);"),
    ("IDENTIFIED BY", "CREATE USER a IDENTIFIED BY 'x';"),
    (
        "GENERATED ALWAYS AS (",
        "CREATE TABLE t (a int, b int GENERATED ALWAYS AS (a * 2) STORED);",
    ),
    ("RENAME TABLE", "RENAME TABLE a TO b;"),
    ("OPTIMIZE TABLE", "OPTIMIZE TABLE t;"),
    ("FLUSH", "FLUSH TABLES;"),
    ("SHOW", "SHOW TABLES;"),
    ("DESCRIBE", "DESCRIBE t;"),
    ("LISTEN", "LISTEN a;"),
    ("NOTIFY", "NOTIFY a;"),
    ("ANALYZE", "ANALYZE t;"),
    ("LOCK TABLE", "LOCK TABLE t;"),
    ("ATTACH", "ATTACH DATABASE 'a.db' AS a;"),
    ("DETACH", "DETACH DATABASE a;"),
    ("STRICT", "CREATE TABLE t (a int) STRICT;"),
    ("->", "SELECT a -> 'x' FROM t;"),
    ("->>", "SELECT a ->> 'x' FROM t;"),
    ("@@", "SELECT a FROM t WHERE a @@ to_tsquery('x');"),
    ("@ @", "SELECT a FROM t WHERE a @@ to_tsquery('x');"),
];

#[test]
fn each_extension_of_a_database_is_no_slip() {
    let tested: Vec<_> = SAMPLES_OF_EXTENSIONS
        .iter()
        .map(|(extension, _)| *extension)
        .collect();
    assert_eq!(tested, proof::EXTENSIONS);
    for (extension, text) in SAMPLES_OF_EXTENSIONS {
        let reads = |dialect: &DialectKind| {
            let choice = Choice {
                dialect: *dialect,
                sign: Sign::Parser,
                why: String::new(),
            };
            let setup = Setup::of(guess(Settings::new(), &choice), text, Use::Lint).unwrap();
            setup.reads(Path::new("a.sql"), text)
        };
        let ansi = Setup::plain(DialectKind::Ansi, false, None).unwrap();
        assert!(!ansi.reads(Path::new("a.sql"), text), "{extension}: {text}");
        assert!(COMMON.iter().any(reads), "{extension}: {text}");
    }
}
