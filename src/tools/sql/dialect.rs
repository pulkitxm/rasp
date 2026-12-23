use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const NAMES: &[(&str, &str)] = &[
    ("postgres", "postgres"),
    ("postgresql", "postgres"),
    ("pg", "postgres"),
    ("pgsql", "postgres"),
    ("psql", "postgres"),
    ("plpgsql", "postgres"),
    ("supabase", "postgres"),
    ("cockroachdb", "postgres"),
    ("timescaledb", "postgres"),
    ("greenplum", "greenplum"),
    ("mysql", "mysql"),
    ("mariadb", "mariadb"),
    ("sqlite", "sqlite"),
    ("sqlite3", "sqlite"),
    ("mssql", "tsql"),
    ("sqlserver", "tsql"),
    ("tsql", "tsql"),
    ("bigquery", "bigquery"),
    ("snowflake", "snowflake"),
    ("redshift", "redshift"),
    ("clickhouse", "clickhouse"),
    ("duckdb", "duckdb"),
    ("oracle", "oracle"),
    ("plsql", "oracle"),
    ("trino", "trino"),
    ("presto", "trino"),
    ("athena", "athena"),
    ("databricks", "databricks"),
    ("sparksql", "sparksql"),
    ("spark", "sparksql"),
    ("hive", "hive"),
    ("db2", "db2"),
    ("teradata", "teradata"),
    ("vertica", "vertica"),
    ("exasol", "exasol"),
    ("impala", "impala"),
    ("starrocks", "starrocks"),
    ("doris", "doris"),
    ("materialize", "materialize"),
];

const PRISMA: &[(&str, &str)] = &[
    ("postgresql", "postgres"),
    ("postgres", "postgres"),
    ("cockroachdb", "postgres"),
    ("mysql", "mysql"),
    ("sqlite", "sqlite"),
    ("sqlserver", "tsql"),
];

const DRIZZLE: &[(&str, &str)] = &[
    ("postgresql", "postgres"),
    ("pg", "postgres"),
    ("mysql", "mysql"),
    ("mysql2", "mysql"),
    ("singlestore", "mysql"),
    ("sqlite", "sqlite"),
    ("turso", "sqlite"),
    ("libsql", "sqlite"),
    ("better-sqlite", "sqlite"),
    ("d1-http", "sqlite"),
];

const DRIZZLE_CONFIGS: &[&str] = &[
    "drizzle.config.ts",
    "drizzle.config.mts",
    "drizzle.config.cts",
    "drizzle.config.js",
    "drizzle.config.mjs",
    "drizzle.config.cjs",
    "drizzle.config.json",
];

const MARKERS: &[(&str, &[&str])] = &[
    (
        "postgres",
        &[
            "create extension",
            "$$",
            "::",
            "bigserial",
            " serial",
            "language plpgsql",
            "returns trigger",
            "on conflict",
            " ilike ",
            "jsonb",
            "timestamptz",
            "create type",
        ],
    ),
    (
        "mysql",
        &[
            "auto_increment",
            "engine=",
            "engine =",
            " unsigned",
            "`",
            "default charset",
            "lock tables",
            "unlock tables",
        ],
    ),
    (
        "tsql",
        &[
            "\ngo\n",
            "nvarchar",
            "[dbo]",
            "identity(",
            "set nocount",
            "create or alter",
        ],
    ),
    ("sqlite", &["autoincrement", "pragma ", "without rowid"]),
];

pub(super) struct Inferred {
    pub(super) dialect: &'static str,
}

pub(super) fn infer(path: &Path, text: &str) -> Option<Inferred> {
    from_place(path)
        .or_else(|| from_text(text))
        .map(|dialect| Inferred { dialect })
}

fn from_place(path: &Path) -> Option<&'static str> {
    if let Some(found) = stem(path).and_then(by_name) {
        return Some(found);
    }
    let in_migrations = path
        .components()
        .any(|part| part.as_os_str() == "migrations");
    for dir in path.ancestors().skip(1) {
        if let Some(found) = known_dir(dir, in_migrations) {
            return Some(found);
        }
        if dir.join(".git").exists() {
            break;
        }
    }
    None
}

fn known_dir(dir: &Path, in_migrations: bool) -> Option<&'static str> {
    static SEEN: OnceLock<Mutex<HashMap<(PathBuf, bool), Option<&'static str>>>> = OnceLock::new();
    let seen = SEEN.get_or_init(Mutex::default);
    let key = (dir.to_path_buf(), in_migrations);
    if let Some(found) = seen.lock().ok().and_then(|seen| seen.get(&key).copied()) {
        return found;
    }
    let found = look_in(dir, in_migrations);
    if let Ok(mut seen) = seen.lock() {
        _ = seen.insert(key, found);
    }
    found
}

fn look_in(dir: &Path, in_migrations: bool) -> Option<&'static str> {
    if in_migrations
        && let Some(found) = std::fs::read_to_string(dir.join("schema.prisma"))
            .ok()
            .and_then(|schema| prisma(&schema))
    {
        return Some(found);
    }
    if let Some(found) = DRIZZLE_CONFIGS.iter().find_map(|name| {
        std::fs::read_to_string(dir.join(name))
            .ok()
            .and_then(|config| drizzle(&config))
    }) {
        return Some(found);
    }
    if has_control_file(dir) {
        return Some("postgres");
    }
    dir.file_name()
        .and_then(|name| name.to_str())
        .and_then(by_name)
}

fn has_control_file(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry.path().extension().is_some_and(|ext| ext == "control")
                && entry.file_type().is_ok_and(|kind| kind.is_file())
        })
    })
}

fn stem(path: &Path) -> Option<&str> {
    path.file_stem().and_then(|stem| stem.to_str())
}

fn by_name(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .find_map(|word| lookup(NAMES, word))
}

fn lookup(table: &[(&str, &'static str)], word: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, dialect)| *dialect)
}

fn quoted_after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let at = text.find(key)?;
    let rest = text.get(at + key.len()..)?;
    let rest = rest.trim_start().strip_prefix([':', '='])?.trim_start();
    let quote = rest
        .chars()
        .next()
        .filter(|c| ['"', '\'', '`'].contains(c))?;
    let value = rest.get(quote.len_utf8()..)?;
    value.split(quote).next()
}

fn prisma(schema: &str) -> Option<&'static str> {
    let datasource = schema.find("datasource")?;
    let block = schema.get(datasource..)?;
    let value = quoted_after(block, "provider")?;
    lookup(PRISMA, &value.to_ascii_lowercase())
}

fn drizzle(config: &str) -> Option<&'static str> {
    ["dialect", "driver"].iter().find_map(|key| {
        quoted_after(config, key).and_then(|value| lookup(DRIZZLE, &value.to_ascii_lowercase()))
    })
}

fn from_text(text: &str) -> Option<&'static str> {
    let lower = format!("\n{}\n", text.to_ascii_lowercase().replace("\r\n", "\n"));
    let mut scores: Vec<(usize, &'static str)> = MARKERS
        .iter()
        .map(|(dialect, markers)| {
            let score = markers
                .iter()
                .filter(|marker| lower.contains(**marker))
                .count();
            (score, *dialect)
        })
        .collect();
    scores.sort_by(|a, b| b.0.cmp(&a.0));
    let mut ranked = scores.into_iter();
    let (best, dialect) = ranked.next()?;
    let second = ranked.next().map_or(0, |(score, _)| score);
    (best >= 2 && best > second).then_some(dialect)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn dialect(dir: &tempfile::TempDir, rel: &str, text: &str) -> Option<&'static str> {
        infer(&dir.path().join(rel), text).map(|found| found.dialect)
    }

    #[test]
    fn prisma_migrations_take_the_provider_of_the_schema() {
        let dir = project(&[(
            "prisma/schema.prisma",
            "generator client {\n  provider = \"prisma-client-js\"\n}\n\ndatasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n",
        )]);
        assert_eq!(
            dialect(
                &dir,
                "prisma/migrations/20230312_add/migration.sql",
                "select 1;\n"
            ),
            Some("postgres")
        );
    }

    #[test]
    fn drizzle_output_takes_the_dialect_of_its_config() {
        let dir = project(&[(
            "drizzle.config.ts",
            "export default defineConfig({ schema: './src/schema.ts', out: './drizzle', dialect: 'mysql' });\n",
        )]);
        assert_eq!(
            dialect(&dir, "drizzle/0000_first.sql", "select 1;\n"),
            Some("mysql")
        );
    }

    #[test]
    fn an_older_drizzle_config_names_its_driver() {
        let dir = project(&[(
            "drizzle.config.js",
            "module.exports = { out: './drizzle', driver: \"pg\" };\n",
        )]);
        assert_eq!(
            dialect(&dir, "drizzle/0001.sql", "select 1;\n"),
            Some("postgres")
        );
    }

    #[test]
    fn a_postgres_extension_is_found_by_its_control_file() {
        let dir = project(&[("vector.control", "comment = 'vector'\n")]);
        assert_eq!(
            dialect(&dir, "sql/vector--0.1.0--0.1.1.sql", "select 1;\n"),
            Some("postgres")
        );
    }

    #[test]
    fn folder_and_file_names_say_the_dialect() {
        let dir = project(&[]);
        assert_eq!(
            dialect(&dir, "MySQL/estado.sql", "select 1;\n"),
            Some("mysql")
        );
        assert_eq!(
            dialect(&dir, "db/schema_postgres.sql", "select 1;\n"),
            Some("postgres")
        );
        assert_eq!(
            dialect(&dir, "supabase/migrations/1_init.sql", "select 1;\n"),
            Some("postgres")
        );
        assert_eq!(
            dialect(&dir, "warehouse/snowflake/model.sql", "select 1;\n"),
            Some("snowflake")
        );
    }

    #[test]
    fn the_text_decides_when_the_place_says_nothing() {
        let dir = project(&[]);
        let mysql = "CREATE TABLE `pais` (\n  `id` int(11) unsigned NOT NULL AUTO_INCREMENT\n) ENGINE=InnoDB DEFAULT CHARSET=utf8;\n";
        assert_eq!(dialect(&dir, "data/pais.sql", mysql), Some("mysql"));
        let postgres = "CREATE FUNCTION f() RETURNS trigger AS $$ BEGIN RETURN NEW; END $$ LANGUAGE plpgsql;\n";
        assert_eq!(dialect(&dir, "data/f.sql", postgres), Some("postgres"));
        let tsql = "SET NOCOUNT ON\nGO\nCREATE TABLE [dbo].[t] (id INT IDENTITY(1,1), name NVARCHAR(10))\nGO\n";
        assert_eq!(dialect(&dir, "data/t.sql", tsql), Some("tsql"));
    }

    #[test]
    fn plain_sql_keeps_no_dialect() {
        let dir = project(&[]);
        assert_eq!(
            dialect(
                &dir,
                "queries/report.sql",
                "select a, b from t where c = 1;\n"
            ),
            None
        );
        assert_eq!(
            dialect(&dir, "queries/one.sql", "select '::' from t;\n"),
            None
        );
    }

    #[test]
    fn the_search_stops_at_the_repository() {
        let outer = tempfile::tempdir().unwrap();
        std::fs::write(outer.path().join("outer.control"), "").unwrap();
        let inner = outer.path().join("project");
        std::fs::create_dir_all(inner.join(".git")).unwrap();
        std::fs::create_dir_all(inner.join("sql")).unwrap();
        assert_eq!(
            infer(&inner.join("sql/a.sql"), "select 1;\n").map(|found| found.dialect),
            None
        );
    }

    #[test]
    fn a_word_inside_a_name_is_no_dialect() {
        let dir = project(&[]);
        assert_eq!(
            dialect(&dir, "apgx/hiveless/report.sql", "select 1;\n"),
            None
        );
    }
}
