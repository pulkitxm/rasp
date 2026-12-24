use std::path::Path;

use sqruff_lib_core::dialects::init::DialectKind;

const NAMES: &[(&str, DialectKind)] = &[
    ("postgres", DialectKind::Postgres),
    ("postgresql", DialectKind::Postgres),
    ("postgis", DialectKind::Postgres),
    ("pg", DialectKind::Postgres),
    ("pgsql", DialectKind::Postgres),
    ("psql", DialectKind::Postgres),
    ("plpgsql", DialectKind::Postgres),
    ("cockroach", DialectKind::Postgres),
    ("cockroachdb", DialectKind::Postgres),
    ("mysql", DialectKind::Mysql),
    ("mariadb", DialectKind::Mariadb),
    ("sqlite", DialectKind::Sqlite),
    ("mssql", DialectKind::Tsql),
    ("tsql", DialectKind::Tsql),
    ("sqlserver", DialectKind::Tsql),
    ("bigquery", DialectKind::Bigquery),
    ("snowflake", DialectKind::Snowflake),
    ("redshift", DialectKind::Redshift),
    ("clickhouse", DialectKind::Clickhouse),
    ("duckdb", DialectKind::Duckdb),
    ("oracle", DialectKind::Oracle),
    ("plsql", DialectKind::Oracle),
    ("databricks", DialectKind::Databricks),
    ("greenplum", DialectKind::Greenplum),
    ("trino", DialectKind::Trino),
    ("vertica", DialectKind::Vertica),
    ("teradata", DialectKind::Teradata),
    ("starrocks", DialectKind::Starrocks),
];

const ENDS: &[&str] = &["up", "down"];

fn named(part: &str) -> Option<DialectKind> {
    let part = part
        .to_ascii_lowercase()
        .replace("sql-server", "sqlserver")
        .replace("sql_server", "sqlserver")
        .replace("sql server", "sqlserver");
    let mut words: Vec<_> = part
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .collect();
    let says_nothing =
        |word: &str| ENDS.contains(&word) || word.bytes().all(|letter| letter.is_ascii_digit());
    while words.last().is_some_and(|word| says_nothing(word)) {
        _ = words.pop();
    }
    let known = |word: &str| {
        let word = word.trim_end_matches(|letter: char| letter.is_ascii_digit());
        let found = NAMES.iter().find(|(name, _)| *name == word);
        found.map(|(_, dialect)| *dialect)
    };
    let mut named = words.iter().filter_map(|word| known(word));
    let first = named.next()?;
    let is_clear = named.all(|other| other == first);
    let is_at_an_end = [words.first(), words.last()]
        .into_iter()
        .flatten()
        .any(|word| known(word).is_some());
    (is_clear && is_at_an_end).then_some(first)
}

pub(super) fn dialects(inside: &Path) -> Vec<(DialectKind, String)> {
    let stem = inside.with_extension("");
    stem.components()
        .rev()
        .filter_map(|part| {
            let part = part.as_os_str().to_str()?;
            Some((named(part)?, part.to_owned()))
        })
        .collect()
}
