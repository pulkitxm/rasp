use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use sqruff_lib_core::dialects::init::DialectKind;

use super::super::fixed::BYTE_ORDER_MARK;
use super::text::{Piece, lines, pieces, values};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rank {
    Prisma,
    Drizzle,
    Sqlc,
    Beside,
    Tool,
    Extension,
    Driver,
}

impl Rank {
    pub(super) const fn settles(self) -> bool {
        matches!(self, Self::Prisma | Self::Drizzle | Self::Sqlc)
    }
}

#[derive(Debug)]
enum Scope {
    Hint,
    Under(PathBuf),
    Listed(PathBuf),
    Glob(PathBuf, globset::GlobMatcher),
    Migrations(PathBuf),
    Written(PathBuf),
}

impl Scope {
    fn of_pattern(from: &Path, pattern: &str) -> Option<Self> {
        if pattern.len() > LONGEST_PATTERN {
            return None;
        }
        let Some((start, _)) = pattern.split_once('*') else {
            return Some(Self::Listed(normal(&from.join(pattern))));
        };
        let folder = start.rsplit_once('/').map_or("", |(folder, _)| folder);
        let glob = pattern.get(folder.len()..)?.trim_start_matches('/');
        let mut glob = globset::GlobBuilder::new(glob);
        let glob = glob.literal_separator(true).build().ok()?;
        Some(Self::Glob(
            normal(&from.join(folder)),
            glob.compile_matcher(),
        ))
    }
}

#[derive(Debug)]
pub(super) struct Evidence {
    pub(super) rank: Rank,
    pub(super) dialect: DialectKind,
    pub(super) source: PathBuf,
    scope: Scope,
}

impl Evidence {
    pub(super) fn covers(&self, file: &Path) -> bool {
        match &self.scope {
            Scope::Hint => false,
            Scope::Under(folder) => file.starts_with(folder),
            Scope::Listed(path) => file == path || file.parent() == Some(path),
            Scope::Glob(folder, glob) => file.strip_prefix(folder).is_ok_and(|inside| {
                glob.is_match(inside) || inside.parent().is_some_and(|own| glob.is_match(own))
            }),
            Scope::Written(folder) => {
                let own = file.parent();
                own == Some(folder)
                    || (file.ends_with("migration.sql")
                        && own.and_then(Path::parent) == Some(folder))
            }
            Scope::Migrations(folder) => {
                file.strip_prefix(folder).is_ok_and(is_versioned_migration)
            }
        }
    }
}

fn is_versioned_migration(file: &Path) -> bool {
    let name = file.file_name().and_then(|name| name.to_str());
    let versioned = name
        .and_then(|name| name.split_once("__"))
        .is_some_and(|(version, _)| {
            version == "R"
                || version
                    .strip_prefix(['V', 'U', 'B'])
                    .is_some_and(|version| {
                        version.starts_with(|first: char| first.is_ascii_digit())
                            && version.chars().all(|letter| {
                                letter.is_ascii_digit() || matches!(letter, '.' | '_')
                            })
                    })
        });
    let folders: Vec<_> = file.iter().collect();
    versioned || folders.windows(2).any(|pair| pair == ["db", "migration"])
}

pub(super) fn engine(name: &str) -> Option<DialectKind> {
    Some(match name.to_ascii_lowercase().as_str() {
        "postgres" | "postgresql" | "postgis" | "pg" | "cockroach" | "cockroachdb" | "pglite"
        | "aws-data-api" | "neon" => DialectKind::Postgres,
        "mysql" | "mysql2" | "trilogy" | "singlestore" => DialectKind::Mysql,
        "mariadb" => DialectKind::Mariadb,
        "sqlite" | "sqlite3" | "turso" | "libsql" | "better-sqlite" | "d1" | "d1-http" | "expo"
        | "durable-sqlite" | "spatialite" => DialectKind::Sqlite,
        "sqlserver" | "mssql" | "jtds" | "fabric" | "synapse" => DialectKind::Tsql,
        "oracle" | "oracle_enhanced" => DialectKind::Oracle,
        "snowflake" => DialectKind::Snowflake,
        "bigquery" => DialectKind::Bigquery,
        "redshift" => DialectKind::Redshift,
        "clickhouse" | "ch" => DialectKind::Clickhouse,
        "duckdb" | "motherduck" => DialectKind::Duckdb,
        "databricks" => DialectKind::Databricks,
        "spark" => DialectKind::Sparksql,
        "trino" => DialectKind::Trino,
        "athena" => DialectKind::Athena,
        "hive" | "hive2" => DialectKind::Hive,
        "impala" => DialectKind::Impala,
        "db2" => DialectKind::Db2,
        "exasol" | "exa" => DialectKind::Exasol,
        "teradata" => DialectKind::Teradata,
        "vertica" => DialectKind::Vertica,
        "materialize" => DialectKind::Materialize,
        "greenplum" => DialectKind::Greenplum,
        "doris" => DialectKind::Doris,
        "starrocks" => DialectKind::Starrocks,
        _ => return None,
    })
}

fn only(dialects: impl IntoIterator<Item = DialectKind>) -> Option<DialectKind> {
    let dialects: BTreeSet<_> = dialects.into_iter().collect();
    dialects.first().copied().filter(|_| dialects.len() == 1)
}

fn agreed(found: Vec<(DialectKind, PathBuf)>) -> Option<(DialectKind, PathBuf)> {
    let dialect = only(found.iter().map(|(dialect, _)| *dialect))?;
    let (_, source) = found.into_iter().next()?;
    Some((dialect, source))
}

pub(super) fn normal(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = normal.pop(),
            part => normal.push(part),
        }
    }
    normal
}

const LARGEST_CONFIG: u64 = 1024 * 1024;
const LONGEST_PATTERN: usize = 1024;
const DEEPEST_YAML: usize = 64;
const MOST_ALIASES: usize = 8;
const LARGEST_YAML_WITH_ALIASES: usize = 16 * 1024;
const LARGEST_YAML: usize = 128 * 1024;

pub(super) fn read(path: &Path, most: u64) -> Option<String> {
    if let Some(held) = rasp_write::held(path) {
        let is_small = u64::try_from(held.len()).is_ok_and(|length| length <= most);
        return is_small.then(|| String::from_utf8_lossy(&held).into_owned());
    }
    let known = std::fs::metadata(path).ok()?;
    if !known.is_file() || known.len() > most {
        return None;
    }
    let read = rasp_write::once_a_file_is_free(|| std::fs::File::open(path)).and_then(|file| {
        let mut bytes = Vec::new();
        _ = file.take(most).read_to_end(&mut bytes)?;
        Ok(bytes)
    });
    let bytes = rasp_write::named(path, read)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn nests_deeply(text: &str) -> bool {
    let mut depth = 0_usize;
    text.bytes().any(|byte| {
        match byte {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth > DEEPEST_YAML
    })
}

fn aliases(text: &str) -> usize {
    let may_precede = |byte: u8| byte.is_ascii_whitespace() || b"[,{:".contains(&byte);
    let is_a_name = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-');
    text.lines()
        .map(|line| {
            let code = without_a_comment(line).as_bytes();
            let stars = memchr::memchr_iter(b'*', code);
            stars
                .filter(|at| {
                    let before = at.checked_sub(1).and_then(|before| code.get(before));
                    before.is_none_or(|before| may_precede(*before))
                        && code.get(at + 1).is_some_and(|next| is_a_name(*next))
                })
                .count()
        })
        .sum()
}

fn without_a_comment(line: &str) -> &str {
    if line.contains(['"', '\'', '\r', '\u{85}', '\u{2028}', '\u{2029}']) {
        return line;
    }
    let comment = line.char_indices().find(|(at, letter)| {
        let before = line.get(..*at).unwrap_or_default();
        *letter == '#' && (before.is_empty() || before.ends_with(char::is_whitespace))
    });
    let end = comment.map_or(line.len(), |(at, _)| at);
    line.get(..end).unwrap_or(line)
}

fn repeats_too_much(text: &str) -> bool {
    match aliases(text) {
        0 => false,
        1..=MOST_ALIASES => text.len() > LARGEST_YAML_WITH_ALIASES,
        _ => true,
    }
}

fn yaml(text: &str) -> Option<serde_yaml_ng::Value> {
    if text.len() > LARGEST_YAML || nests_deeply(text) || repeats_too_much(text) {
        return None;
    }
    let mut value: serde_yaml_ng::Value = serde_yaml_ng::from_str(text).ok()?;
    drop(value.apply_merge());
    Some(value)
}

pub(super) fn is_a_file_of_sqruff(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    matches!(name, Some(".sqruff" | ".sqlfluff"))
}

pub(super) fn dialect_of_sqlfluff(path: &Path) -> Option<String> {
    let text = config(path)?;
    let is_of_sqruff = is_a_file_of_sqruff(path);
    let mut inside = false;
    let mut found = None;
    for line in text.lines() {
        if line.starts_with('[') {
            let section = line.trim_end();
            inside = section == "[sqlfluff]" || is_of_sqruff && section == "[sqruff]";
        } else if inside
            && !line.starts_with(char::is_whitespace)
            && let Some((key, value)) = line.split_once(['=', ':'])
            && key.trim() == "dialect"
        {
            found = Some(value.trim().to_owned());
        }
    }
    found.filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case("none"))
}

pub(super) fn config(path: &Path) -> Option<String> {
    let text = read(path, LARGEST_CONFIG)?;
    Some(text.trim_start_matches(BYTE_ORDER_MARK).to_owned())
}

struct Folder<'a> {
    path: &'a Path,
    names: &'a BTreeSet<String>,
    found: Vec<Evidence>,
}

impl Folder<'_> {
    fn text(&self, name: &str) -> Option<String> {
        self.names
            .contains(name)
            .then(|| config(&self.path.join(name)))?
    }

    fn matching(&self, fits: impl Fn(&str) -> bool) -> Vec<(PathBuf, String)> {
        self.names
            .iter()
            .filter(|name| fits(name))
            .filter_map(|name| {
                let path = self.path.join(name);
                let text = config(&path)?;
                Some((path, text))
            })
            .collect()
    }

    fn add(&mut self, rank: Rank, dialect: DialectKind, source: PathBuf, scope: Scope) {
        self.found.push(Evidence {
            rank,
            dialect,
            source,
            scope,
        });
    }

    fn here(&mut self, rank: Rank, dialect: Option<DialectKind>, source: &str) {
        if let Some(dialect) = dialect {
            let under = Scope::Under(self.path.to_path_buf());
            self.add(rank, dialect, self.path.join(source), under);
        }
    }

    fn prisma(&mut self) {
        let lock = self.text("migration_lock.toml").and_then(|text| {
            only(
                values(&pieces(&text), "provider")
                    .iter()
                    .filter_map(|name| engine(name)),
            )
        });
        self.here(Rank::Prisma, lock, "migration_lock.toml");
        let mut schemas = self.matching(|name| name.ends_with(".prisma"));
        if schemas.is_empty() && self.names.contains("schema") {
            let folder = self.path.join("schema");
            schemas = names_in(&folder)
                .iter()
                .filter(|name| name.ends_with(".prisma"))
                .filter_map(|name| Some((folder.join(name), config(&folder.join(name))?)))
                .collect();
        }
        let providers: Vec<_> = schemas
            .into_iter()
            .filter_map(|(path, text)| Some((datasource(&text)?, path)))
            .collect();
        if let Some((dialect, source)) = agreed(providers) {
            if self.path.ends_with("prisma") {
                let beside = Scope::Under(self.path.to_path_buf());
                self.add(Rank::Beside, dialect, source.clone(), beside);
            }
            let migrations = Scope::Under(self.path.join("migrations"));
            self.add(Rank::Prisma, dialect, source, migrations);
        }
    }

    fn written(&mut self, dialect: Option<DialectKind>, source: impl AsRef<Path>, out: &Path) {
        if let Some(dialect) = dialect {
            let source = self.path.join(source);
            let written = Scope::Written(out.to_path_buf());
            self.add(Rank::Drizzle, dialect, source.clone(), written);
            self.add(
                Rank::Beside,
                dialect,
                source,
                Scope::Under(out.to_path_buf()),
            );
        }
    }

    fn drizzle(&mut self) {
        #[derive(Deserialize)]
        struct Snapshot {
            dialect: String,
        }
        let snapshot = |text: String| {
            let Snapshot { dialect } = serde_json::from_str(&text).ok()?;
            engine(&dialect)
        };
        if self.names.contains("meta") {
            let journal = config(&self.path.join("meta/_journal.json")).and_then(snapshot);
            self.written(journal, "meta/_journal.json", self.path);
        }
        if self.names.contains("migration.sql") {
            let beside = self.text("snapshot.json").and_then(snapshot);
            self.written(beside, "snapshot.json", self.path);
        }
        let configs =
            self.matching(|name| name.starts_with("drizzle") && name.contains(".config."));
        for (source, text) in configs {
            let pieces = pieces(&text);
            let mut names = values(&pieces, "dialect");
            if names.is_empty() {
                names = values(&pieces, "driver");
            }
            let dialects: Option<Vec<_>> = names.iter().map(|name| engine(name)).collect();
            let Some(dialect) = dialects.and_then(only) else {
                continue;
            };
            let outs = values(&pieces, "out");
            let written = pieces.windows(2).any(|pair| {
                matches!(
                    pair,
                    [
                        Piece::Word("out") | Piece::Text("out"),
                        Piece::Sign(':' | ',' | '}')
                    ]
                )
            });
            if outs.is_empty() && !written {
                let source = source.strip_prefix(self.path).unwrap_or(&source);
                self.written(Some(dialect), source, &self.path.join("drizzle"));
                continue;
            }
            for out in outs {
                let out = normal(&self.path.join(out));
                let source = source.strip_prefix(self.path).unwrap_or(&source);
                self.written(Some(dialect), source, &out);
            }
        }
    }

    fn dbt(&mut self) {
        let Some(project) = self.text("dbt_project.yml") else {
            return;
        };
        let profile = lines(&project)
            .find(|(key, _)| *key == "profile")
            .map(|(_, value)| value.to_owned());
        let adapters = self.text("profiles.yml").and_then(|text| {
            let profiles: serde_yaml_ng::Value = yaml(&text)?;
            let chosen = profile.and_then(|profile| profiles.get(profile));
            let outputs = chosen?.get("outputs")?.as_mapping()?;
            let target = chosen?.get("target").and_then(|target| outputs.get(target));
            if let Some(adapter) = target.and_then(|output| engine(output.get("type")?.as_str()?)) {
                return Some(adapter);
            }
            only(
                outputs
                    .values()
                    .filter_map(|output| engine(output.get("type")?.as_str()?)),
            )
        });
        if adapters.is_some() {
            self.here(Rank::Tool, adapters, "profiles.yml");
            return;
        }
        let listed = self.matching(|name| {
            name == "pyproject.toml" || name.starts_with("requirements") || name == "Pipfile"
        });
        for (source, text) in listed {
            let adapters = text
                .lines()
                .filter_map(|line| line.split('#').next())
                .flat_map(|line| line.split("dbt-").skip(1))
                .filter_map(|rest| {
                    rest.split(|letter: char| !letter.is_ascii_alphanumeric())
                        .next()
                })
                .filter_map(engine);
            if let Some(dialect) = only(adapters) {
                let under = Scope::Under(self.path.to_path_buf());
                self.add(Rank::Tool, dialect, source, under);
            }
        }
    }

    fn sqlc(&mut self) {
        for (source, text) in
            self.matching(|name| matches!(name, "sqlc.yaml" | "sqlc.yml" | "sqlc.json"))
        {
            let Some(config) = yaml(&text) else {
                continue;
            };
            let sets = ["sql", "packages"]
                .into_iter()
                .filter_map(|key| config.get(key)?.as_sequence())
                .flatten();
            for set in sets {
                let name = set
                    .get("engine")
                    .map_or(Some("postgresql"), |name| name.as_str());
                let Some(dialect) = name.and_then(engine) else {
                    continue;
                };
                for paths in ["schema", "queries"].iter().filter_map(|key| set.get(key)) {
                    let many = paths.as_sequence().into_iter().flatten();
                    for path in many.chain([paths]).filter_map(|path| path.as_str()) {
                        let below = Scope::Under(normal(&self.path.join(path)));
                        self.add(Rank::Beside, dialect, source.clone(), below);
                        let scope = Scope::of_pattern(self.path, path);
                        self.found.extend(scope.map(|scope| Evidence {
                            rank: Rank::Sqlc,
                            dialect,
                            source: source.clone(),
                            scope,
                        }));
                    }
                }
            }
        }
    }

    fn jvm(&mut self) {
        let configs = self.matching(|name| {
            matches!(name, "flyway.conf" | "flyway.toml" | "liquibase.properties")
                || (name.starts_with("application")
                    && [".properties", ".yml", ".yaml"]
                        .iter()
                        .any(|end| name.ends_with(end)))
        });
        self.urls(&configs, |folder| Scope::Under(folder.to_path_buf()));
        self.drivers(
            |name| matches!(name, "pom.xml" | "build.gradle" | "build.gradle.kts"),
            Rank::Tool,
            JVM_DRIVERS,
        );
    }

    fn drivers(&mut self, fits: impl Fn(&str) -> bool, rank: Rank, known: &[(&str, DialectKind)]) {
        let manifests = self.matching(fits);
        let named: Vec<_> = manifests
            .iter()
            .flat_map(|(path, text)| {
                known
                    .iter()
                    .filter(|(name, _)| depends_on(text, name))
                    .map(move |(_, dialect)| (*dialect, path.clone()))
            })
            .collect();
        if rank == Rank::Driver {
            for (dialect, source) in named {
                self.add(rank, dialect, source, Scope::Hint);
            }
        } else if let Some((dialect, source)) = agreed(named) {
            let scope = Scope::Migrations(self.path.to_path_buf());
            self.add(rank, dialect, source, scope);
        }
    }

    fn manifests(&mut self) {
        self.drivers(
            |name| {
                matches!(
                    name,
                    "go.mod"
                        | "package.json"
                        | "pyproject.toml"
                        | "Pipfile"
                        | "Gemfile"
                        | "Cargo.toml"
                ) || (name.starts_with("requirements")
                    && Path::new(name).extension().is_some_and(|end| end == "txt"))
            },
            Rank::Driver,
            DRIVERS,
        );
    }

    fn urls(&mut self, configs: &[(PathBuf, String)], scope: impl Fn(&Path) -> Scope) {
        let found: Vec<_> = configs
            .iter()
            .flat_map(|(path, text)| {
                url_dialects(text)
                    .into_iter()
                    .map(move |known| (known, path.clone()))
            })
            .collect();
        if let Some((dialect, source)) = agreed(found) {
            self.add(Rank::Tool, dialect, source, scope(self.path));
        }
    }

    fn rails(&mut self) {
        if !self.names.contains("config") {
            return;
        }
        let folder = self.path.join("config");
        let mut names: Vec<_> = names_in(&folder)
            .into_iter()
            .filter(|name| name.starts_with("database") && name.contains(".yml"))
            .collect();
        if names.iter().any(|name| name == "database.yml") {
            names = vec!["database.yml".to_owned()];
        }
        let found: Vec<_> = names
            .iter()
            .filter_map(|name| {
                let path = folder.join(name);
                let text = config(&path)?;
                let adapters: Option<Vec<_>> = lines(&text)
                    .filter(|(key, _)| *key == "adapter")
                    .map(|(_, value)| engine(value))
                    .collect();
                Some((
                    only(adapters?.into_iter().chain(url_dialects(&text)))?,
                    path,
                ))
            })
            .collect();
        if let Some((dialect, source)) = agreed(found) {
            let scope = Scope::Under(self.path.join("db"));
            self.add(Rank::Tool, dialect, source, scope);
        }
    }

    fn python(&mut self) {
        let alembic = self.matching(|name| name == "alembic.ini");
        self.urls(&alembic, |folder| Scope::Under(folder.to_path_buf()));
        let Some(manage) = self.text("manage.py") else {
            return;
        };
        let module = pieces(&manage).windows(3).find_map(|three| match three {
            [
                Piece::Text("DJANGO_SETTINGS_MODULE"),
                Piece::Sign(','),
                Piece::Text(module),
            ] => Some((*module).to_owned()),
            _ => None,
        });
        let Some(module) = module else {
            return;
        };
        let file: PathBuf = self.path.join(module.replace('.', "/"));
        let mut files = vec![file.with_extension("py"), file.join("__init__.py")];
        if let Some(folder) = file.parent().filter(|folder| folder.ends_with("settings")) {
            files.extend(SETTINGS.map(|name| folder.join(name)));
        }
        files.extend(SETTINGS.map(|name| file.join(name)));
        let mut found = Vec::new();
        for path in files {
            if let Some(text) = config(&path) {
                let engines = text
                    .lines()
                    .filter(|line| !line.trim_start().starts_with('#'))
                    .flat_map(|line| line.split("db.backends.").skip(1))
                    .filter_map(|rest| {
                        rest.split(|letter: char| !letter.is_ascii_alphanumeric())
                            .next()
                    })
                    .filter_map(engine);
                let engines = engines.chain(url_dialects(&text));
                found.extend(engines.map(|dialect| (dialect, path.clone())));
            }
        }
        if let Some((dialect, source)) = agreed(found) {
            let scope = Scope::Under(self.path.to_path_buf());
            self.add(Rank::Tool, dialect, source, scope);
        }
    }

    fn extension(&mut self) {
        let controls = self.matching(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|ending| ending == "control")
        });
        let control = controls.iter().find(|(_, text)| {
            lines(text).any(|(key, _)| matches!(key, "default_version" | "module_pathname"))
        });
        let builds = || {
            self.matching(|name| matches!(name, "Makefile" | "GNUmakefile" | "makefile"))
                .into_iter()
                .find(|(_, text)| text.contains("PGXS"))
        };
        let source = control.map(|(path, _)| path.clone());
        if let Some(source) = source.or_else(|| builds().map(|(path, _)| path)) {
            let under = Scope::Under(self.path.to_path_buf());
            self.add(Rank::Extension, DialectKind::Postgres, source, under);
        }
    }
}

const DRIVERS: &[(&str, DialectKind)] = &[
    ("github.com/lib/pq", DialectKind::Postgres),
    ("github.com/jackc/pgx", DialectKind::Postgres),
    ("github.com/go-sql-driver/mysql", DialectKind::Mysql),
    ("github.com/mattn/go-sqlite3", DialectKind::Sqlite),
    ("modernc.org/sqlite", DialectKind::Sqlite),
    ("github.com/microsoft/go-mssqldb", DialectKind::Tsql),
    ("github.com/denisenkom/go-mssqldb", DialectKind::Tsql),
    (
        "github.com/ClickHouse/clickhouse-go",
        DialectKind::Clickhouse,
    ),
    ("gorm.io/driver/postgres", DialectKind::Postgres),
    ("gorm.io/driver/mysql", DialectKind::Mysql),
    ("gorm.io/driver/sqlite", DialectKind::Sqlite),
    ("gorm.io/driver/sqlserver", DialectKind::Tsql),
    ("\"pg\"", DialectKind::Postgres),
    ("\"postgres\"", DialectKind::Postgres),
    ("\"@neondatabase/serverless\"", DialectKind::Postgres),
    ("\"@vercel/postgres\"", DialectKind::Postgres),
    ("\"mysql\"", DialectKind::Mysql),
    ("\"mysql2\"", DialectKind::Mysql),
    ("\"better-sqlite3\"", DialectKind::Sqlite),
    ("\"sqlite3\"", DialectKind::Sqlite),
    ("\"sqlite\"", DialectKind::Sqlite),
    ("\"@libsql/client\"", DialectKind::Sqlite),
    ("\"mssql\"", DialectKind::Tsql),
    ("psycopg", DialectKind::Postgres),
    ("psycopg2", DialectKind::Postgres),
    ("psycopg2-binary", DialectKind::Postgres),
    ("asyncpg", DialectKind::Postgres),
    ("mysqlclient", DialectKind::Mysql),
    ("pymysql", DialectKind::Mysql),
    ("PyMySQL", DialectKind::Mysql),
    ("mysql-connector-python", DialectKind::Mysql),
    ("oracledb", DialectKind::Oracle),
    ("cx_Oracle", DialectKind::Oracle),
    ("clickhouse-connect", DialectKind::Clickhouse),
    ("clickhouse-driver", DialectKind::Clickhouse),
    ("aiosqlite", DialectKind::Sqlite),
    ("pymssql", DialectKind::Tsql),
    ("'pg'", DialectKind::Postgres),
    ("'mysql2'", DialectKind::Mysql),
    ("'sqlite3'", DialectKind::Sqlite),
    ("tokio-postgres", DialectKind::Postgres),
    ("rusqlite", DialectKind::Sqlite),
    ("cloud.google.com/go/bigquery", DialectKind::Bigquery),
    ("\"@google-cloud/bigquery\"", DialectKind::Bigquery),
    ("google-cloud-bigquery", DialectKind::Bigquery),
    ("sqlalchemy-bigquery", DialectKind::Bigquery),
    ("github.com/snowflakedb/gosnowflake", DialectKind::Snowflake),
    ("\"snowflake-sdk\"", DialectKind::Snowflake),
    ("snowflake-connector-python", DialectKind::Snowflake),
    ("snowflake-sqlalchemy", DialectKind::Snowflake),
    ("github.com/marcboeker/go-duckdb", DialectKind::Duckdb),
    ("github.com/duckdb/duckdb-go", DialectKind::Duckdb),
    ("\"@duckdb/node-api\"", DialectKind::Duckdb),
    ("\"@duckdb/duckdb-wasm\"", DialectKind::Duckdb),
    ("duckdb", DialectKind::Duckdb),
    ("github.com/trinodb/trino-go-client", DialectKind::Trino),
    ("trino", DialectKind::Trino),
];

const JVM_DRIVERS: &[(&str, DialectKind)] = &[
    ("org.postgresql", DialectKind::Postgres),
    ("flyway-database-postgresql", DialectKind::Postgres),
    ("mysql-connector-java", DialectKind::Mysql),
    ("mysql-connector-j", DialectKind::Mysql),
    ("flyway-mysql", DialectKind::Mysql),
    ("mariadb-java-client", DialectKind::Mariadb),
    ("mssql-jdbc", DialectKind::Tsql),
    ("flyway-sqlserver", DialectKind::Tsql),
    ("ojdbc8", DialectKind::Oracle),
    ("ojdbc11", DialectKind::Oracle),
    ("sqlite-jdbc", DialectKind::Sqlite),
    ("clickhouse-jdbc", DialectKind::Clickhouse),
    ("snowflake-jdbc", DialectKind::Snowflake),
];

const PLAIN_WORDS: &[&str] = &["duckdb", "trino"];

fn depends_on(text: &str, name: &str) -> bool {
    let is_name = |letter: char| letter.is_alphanumeric() || matches!(letter, '_' | '-');
    let is_quoted = name.starts_with(['"', '\'']);
    text.match_indices(name).any(|(at, _)| {
        let before = text.get(..at).unwrap_or_default();
        let after = text.get(at + name.len()..).unwrap_or_default();
        if before.ends_with(is_name) || after.starts_with(is_name) {
            return false;
        }
        if is_quoted {
            let before = before.trim_end().trim_end_matches('(').trim_end();
            return after.trim_start().starts_with(':') || before.ends_with("gem");
        }
        !PLAIN_WORDS.contains(&name) || has_a_version(before, after)
    })
}

fn has_a_version(before: &str, after: &str) -> bool {
    let blanks = [' ', '\t', '\r'];
    let line = before.trim_end_matches(blanks);
    let is_first = line.is_empty() || line.ends_with('\n');
    if !is_first && !before.ends_with(['"', '\'']) {
        return false;
    }
    let is_of_an_extra = |letter: char| letter.is_alphanumeric() || "-_,. ".contains(letter);
    let extras = after.strip_prefix('[').and_then(|rest| {
        let end = rest.trim_start_matches(is_of_an_extra);
        end.strip_prefix(']')
    });
    let rest = extras.unwrap_or(after).trim_start_matches(blanks);
    if is_first && (rest.is_empty() || rest.starts_with(['#', ';', '\n'])) {
        return true;
    }
    let rest = rest
        .trim_start_matches(['"', '\''])
        .trim_start_matches(blanks);
    let is_sign = |letter: char| "=<>~!:^ \"'".contains(letter);
    let version = rest.trim_start_matches(is_sign);
    let is_given = version.starts_with(|first: char| first.is_ascii_digit() || first == '*')
        || rest.starts_with('=') && version.starts_with('{');
    rest.starts_with('@') || rest.starts_with(is_sign) && is_given
}

const SETTINGS: [&str; 3] = ["base.py", "common.py", "production.py"];

const SCHEMES: &[&str] = &[
    "postgres",
    "postgresql",
    "postgis",
    "cockroachdb",
    "mysql",
    "mysql2",
    "mariadb",
    "sqlite",
    "sqlite3",
    "sqlserver",
    "mssql",
    "oracle",
    "snowflake",
    "bigquery",
    "redshift",
    "clickhouse",
    "duckdb",
];

fn url_dialects(text: &str) -> BTreeSet<DialectKind> {
    let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    let mut found = BTreeSet::new();
    for line in text.lines() {
        if line.trim_start().starts_with(['#', ';', '!']) || line.trim_start().starts_with("//") {
            continue;
        }
        for rest in line.split("jdbc:").skip(1) {
            let mut names = rest.split(|letter| !is_name(letter)).take(2);
            found.extend(names.find_map(engine));
        }
        for (at, _) in line.match_indices("://") {
            let before = line.get(..at).unwrap_or_default();
            let scheme = before
                .rsplit(|letter| !(is_name(letter) || letter == '+'))
                .next()
                .unwrap_or_default();
            let scheme = scheme.split('+').next();
            found.extend(
                scheme
                    .filter(|name| SCHEMES.contains(name))
                    .and_then(engine),
            );
        }
    }
    found
}

fn datasource(text: &str) -> Option<DialectKind> {
    let pieces = pieces(text);
    let start = pieces.windows(3).position(|three| {
        matches!(
            three,
            [Piece::Word("datasource"), Piece::Word(_), Piece::Sign('{')]
        )
    })?;
    let block = pieces.get(start..)?;
    let end = block
        .iter()
        .position(|piece| *piece == Piece::Sign('}'))
        .unwrap_or(block.len());
    only(
        values(block.get(..end)?, "provider")
            .iter()
            .filter_map(|name| engine(name)),
    )
}

fn names_in(folder: &Path) -> BTreeSet<String> {
    rasp_write::folder_if_allowed(folder)
        .iter()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

pub(super) fn may_be_read(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let ends = |endings: &[&str]| endings.iter().any(|ending| name.ends_with(ending));
    let is_in = |folder: &str| path.parent().is_some_and(|parent| parent.ends_with(folder));
    matches!(
        name,
        "migration_lock.toml"
            | "snapshot.json"
            | "sqlc.yaml"
            | "sqlc.yml"
            | "sqlc.json"
            | "dbt_project.yml"
            | "profiles.yml"
            | "pyproject.toml"
            | "Pipfile"
            | "flyway.conf"
            | "flyway.toml"
            | "liquibase.properties"
            | "pom.xml"
            | "build.gradle"
            | "build.gradle.kts"
            | "go.mod"
            | "package.json"
            | "Gemfile"
            | "Cargo.toml"
            | "alembic.ini"
            | "manage.py"
            | "Makefile"
            | "GNUmakefile"
            | "makefile"
    ) || ends(&[".prisma", ".control"])
        || name.starts_with("requirements")
        || (name.starts_with("drizzle") && name.contains(".config."))
        || (name.starts_with("application") && ends(&[".properties", ".yml", ".yaml"]))
        || (name.starts_with("database") && name.contains(".yml") && is_in("config"))
        || (name == "_journal.json" && is_in("meta"))
        || (name == "config.toml" && is_in("supabase"))
        || SETTINGS.contains(&name)
        || (ends(&[".py"]) && path.to_string_lossy().contains("settings"))
}

pub(super) fn evidence(folder: &Path) -> Vec<Evidence> {
    let names = names_in(folder);
    let mut folder = Folder {
        path: folder,
        names: &names,
        found: Vec::new(),
    };
    folder.prisma();
    folder.drizzle();
    if folder
        .path
        .file_name()
        .is_some_and(|name| name == "supabase")
        && (names.contains("config.toml") || names.contains("migrations"))
    {
        folder.here(Rank::Tool, Some(DialectKind::Postgres), "");
    }
    folder.sqlc();
    folder.dbt();
    folder.jvm();
    folder.rails();
    folder.python();
    folder.extension();
    folder.manifests();
    folder.found
}
