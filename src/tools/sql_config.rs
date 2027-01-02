#[cfg(feature = "sql")]
use std::io::Write as _;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SqlConfig {
    #[serde(
        default,
        deserialize_with = "sql_dialect",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("enum" = dialects_or_none()))]
    pub(crate) dialect: Option<String>,
}

pub(super) const SQL_DIALECTS: &[&str] = &[
    "ansi",
    "athena",
    "bigquery",
    "clickhouse",
    "databricks",
    "db2",
    "doris",
    "duckdb",
    "exasol",
    "flink",
    "greenplum",
    "hive",
    "impala",
    "mariadb",
    "materialize",
    "mysql",
    "oracle",
    "postgres",
    "redshift",
    "snowflake",
    "sparksql",
    "sqlite",
    "starrocks",
    "teradata",
    "trino",
    "tsql",
    "vertica",
];

fn dialects_or_none() -> Vec<Option<&'static str>> {
    SQL_DIALECTS
        .iter()
        .copied()
        .map(Some)
        .chain([None])
        .collect()
}

fn sql_dialect<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let name = String::deserialize(deserializer)?;
    if SQL_DIALECTS.contains(&name.as_str()) {
        return Ok(Some(name));
    }
    Err(serde::de::Error::custom(format!(
        "unknown SQL dialect `{name}`, expected one of {}",
        SQL_DIALECTS.join(", ")
    )))
}

#[cfg(feature = "sql")]
pub(crate) fn configure_sql(root: &Path, only: Option<&SqlConfig>) {
    super::sql::configure(root, only);
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn configure_sql(_: &Path, _: Option<&SqlConfig>) {}

#[cfg(feature = "sql")]
pub(crate) fn say_sql_dialects() {
    if let Some(note) = super::sql::take_note() {
        let note = crate::style::visible_but_colored(&note);
        drop(writeln!(std::io::stderr().lock(), "note: {note}"));
    }
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn say_sql_dialects() {}

#[cfg(feature = "sql")]
pub(crate) fn forget_sql_folders() {
    super::sql::forget_all();
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn forget_sql_folders() {}

#[cfg(feature = "sql")]
pub(crate) fn signs_of_sql_dialects(folder: &Path, files: &[String]) -> Option<String> {
    if !files.iter().any(|file| super::sql::is_sql(file)) {
        return None;
    }
    let real = folder
        .canonicalize()
        .unwrap_or_else(|_| folder.to_path_buf());
    super::sql::configure_below(&crate::config::root_of(&real));
    super::sql::signs_of(folder, files)
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn signs_of_sql_dialects(_: &Path, _: &[String]) -> Option<String> {
    None
}

#[cfg(feature = "sql")]
pub(crate) fn may_choose_sql_dialect(path: &Path) -> bool {
    super::sql::may_choose(path)
}

#[cfg(not(feature = "sql"))]
pub(crate) const fn may_choose_sql_dialect(_: &Path) -> bool {
    false
}
