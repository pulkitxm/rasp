use std::collections::HashMap;

use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::init::DialectKind::{
    Bigquery, Clickhouse, Databricks, Duckdb, Hive, Mysql, Oracle, Postgres, Redshift, Snowflake,
    Sparksql, Sqlite, Tsql,
};

use super::super::client;
use super::hash::{is_an_operator, may_be_an_operator};

type Sign = (&'static str, &'static [(DialectKind, u32)]);

const LEAST: u32 = 2;
const SURE: u32 = 4;
const ANY_NAME: &str = "_";
const MOST_WORDS: usize = 100_000;

const SIGNS: &[Sign] = &[
    ("\\X", &[(Postgres, 4)]),
    (".X", &[(Sqlite, 3), (Duckdb, 2)]),
    (
        "::",
        &[(Postgres, 2), (Redshift, 1), (Snowflake, 1), (Duckdb, 1)],
    ),
    ("$$", &[(Postgres, 2), (Snowflake, 1)]),
    ("@>", &[(Postgres, 2)]),
    ("#>", &[(Postgres, 3)]),
    ("$1", &[(Postgres, 2), (Snowflake, 1), (Duckdb, 1)]),
    ("[ ]", &[(Postgres, 3), (Duckdb, 2)]),
    ("~SERIAL", &[(Postgres, 3)]),
    ("~BIGSERIAL", &[(Postgres, 4)]),
    ("~SMALLSERIAL", &[(Postgres, 4)]),
    ("~JSONB", &[(Postgres, 4)]),
    ("~BYTEA", &[(Postgres, 4)]),
    ("~TSVECTOR", &[(Postgres, 4)]),
    ("~REGCLASS", &[(Postgres, 4)]),
    ("~TIMESTAMPTZ", &[(Postgres, 3), (Redshift, 2), (Duckdb, 1)]),
    ("CREATE EXTENSION", &[(Postgres, 6)]),
    ("ALTER EXTENSION", &[(Postgres, 6)]),
    ("LANGUAGE PLPGSQL", &[(Postgres, 5), (Redshift, 3)]),
    ("LANGUAGE C", &[(Postgres, 5)]),
    ("AS ENUM", &[(Postgres, 5)]),
    ("ALTER TYPE", &[(Postgres, 4)]),
    ("OWNER TO", &[(Postgres, 4)]),
    ("OWNED BY", &[(Postgres, 4)]),
    ("SEARCH_PATH", &[(Postgres, 4), (Redshift, 2)]),
    ("PG_CATALOG", &[(Postgres, 4), (Redshift, 2)]),
    ("ROW LEVEL SECURITY", &[(Postgres, 5)]),
    ("CREATE POLICY", &[(Postgres, 5)]),
    ("INDEX CONCURRENTLY", &[(Postgres, 5)]),
    ("GEN_RANDOM_UUID", &[(Postgres, 4)]),
    ("UUID_GENERATE_V4", &[(Postgres, 5)]),
    ("USING GIN", &[(Postgres, 5)]),
    ("USING GIST", &[(Postgres, 5)]),
    ("USING BTREE", &[(Postgres, 2), (Mysql, 1)]),
    ("RAISE NOTICE", &[(Postgres, 4)]),
    ("RETURNS TRIGGER", &[(Postgres, 5)]),
    ("RETURNS SETOF", &[(Postgres, 4)]),
    ("EXECUTE FUNCTION", &[(Postgres, 4)]),
    ("EXECUTE PROCEDURE", &[(Postgres, 2)]),
    ("CREATE DOMAIN", &[(Postgres, 2)]),
    ("CREATE OPERATOR", &[(Postgres, 5)]),
    ("CREATE AGGREGATE", &[(Postgres, 4)]),
    ("CREATE CAST", &[(Postgres, 4)]),
    ("ALTER TABLE ONLY", &[(Postgres, 5)]),
    ("DISTINCT ON", &[(Postgres, 3), (Duckdb, 2)]),
    ("ON CONFLICT", &[(Postgres, 2), (Sqlite, 2)]),
    (
        "DROP INDEX IF EXISTS",
        &[(Postgres, 2), (Sqlite, 2), (Duckdb, 1)],
    ),
    (
        "INDEX IF NOT EXISTS",
        &[(Postgres, 2), (Sqlite, 2), (Duckdb, 1)],
    ),
    ("STATEMENT_TIMEOUT", &[(Postgres, 3)]),
    ("CURRENT_SETTING", &[(Postgres, 3)]),
    (
        "ILIKE",
        &[(Postgres, 2), (Snowflake, 1), (Redshift, 1), (Duckdb, 1)],
    ),
    (
        "SET NOT NULL",
        &[(Postgres, 2), (Snowflake, 1), (Duckdb, 1)],
    ),
    (
        "DROP NOT NULL",
        &[(Postgres, 2), (Snowflake, 1), (Duckdb, 1)],
    ),
    (
        "SET DATA TYPE",
        &[(Postgres, 2), (Bigquery, 1), (Snowflake, 1)],
    ),
    (
        "`",
        &[
            (Mysql, 2),
            (Bigquery, 1),
            (Sqlite, 1),
            (Sparksql, 1),
            (Databricks, 1),
            (Hive, 1),
            (Clickhouse, 1),
        ],
    ),
    ("`.`", &[(Bigquery, 5)]),
    ("/*!", &[(Mysql, 6)]),
    ("AUTO_INCREMENT", &[(Mysql, 6)]),
    ("ENGINE =", &[(Mysql, 2), (Clickhouse, 2)]),
    ("INNODB", &[(Mysql, 6)]),
    ("MYISAM", &[(Mysql, 6)]),
    ("~UNSIGNED", &[(Mysql, 4)]),
    ("DEFAULT CHARSET", &[(Mysql, 5)]),
    ("CHARACTER SET", &[(Mysql, 3)]),
    ("UTF8*", &[(Mysql, 3)]),
    ("~MEDIUMTEXT", &[(Mysql, 5)]),
    ("~LONGTEXT", &[(Mysql, 5)]),
    ("~TINYTEXT", &[(Mysql, 5)]),
    ("~MEDIUMINT", &[(Mysql, 5)]),
    ("~MEDIUMBLOB", &[(Mysql, 5)]),
    ("~LONGBLOB", &[(Mysql, 5)]),
    ("TINYINT ( 0 )", &[(Mysql, 3)]),
    ("LOCK TABLES", &[(Mysql, 5)]),
    ("ON DUPLICATE KEY", &[(Mysql, 6)]),
    ("DELIMITER", &[(Mysql, 4)]),
    ("DELIMITER X", &[(Mysql, 4)]),
    ("UNIQUE KEY", &[(Mysql, 3)]),
    ("MODIFY COLUMN", &[(Mysql, 3), (Clickhouse, 2)]),
    ("CHANGE COLUMN", &[(Mysql, 3), (Hive, 1)]),
    ("FOREIGN_KEY_CHECKS", &[(Mysql, 6)]),
    ("ON UPDATE CURRENT_TIMESTAMP", &[(Mysql, 6)]),
    ("INSERT IGNORE", &[(Mysql, 5)]),
    ("SET NAMES", &[(Mysql, 3)]),
    ("SET GLOBAL", &[(Mysql, 4)]),
    ("SET @ @ GLOBAL", &[(Mysql, 4)]),
    ("SQL SECURITY", &[(Mysql, 3)]),
    ("AUTOINCREMENT", &[(Sqlite, 5), (Snowflake, 3)]),
    ("PRAGMA", &[(Sqlite, 6), (Duckdb, 3)]),
    ("PRAGMA AUTONOMOUS_TRANSACTION", &[(Oracle, 9)]),
    ("PRAGMA EXCEPTION_INIT", &[(Oracle, 9)]),
    ("PRAGMA SERIALLY_REUSABLE", &[(Oracle, 9)]),
    ("WITHOUT ROWID", &[(Sqlite, 6)]),
    (") STRICT", &[(Sqlite, 6)]),
    ("INSERT OR", &[(Sqlite, 5), (Duckdb, 2)]),
    ("CREATE VIRTUAL TABLE", &[(Sqlite, 6)]),
    ("SQLITE_MASTER", &[(Sqlite, 6)]),
    ("SQLITE_SEQUENCE", &[(Sqlite, 6)]),
    ("DEFAULT ( DATETIME (", &[(Sqlite, 4)]),
    ("STRFTIME (", &[(Sqlite, 3), (Duckdb, 1)]),
    ("DATETIME ( '", &[(Sqlite, 4)]),
    ("JULIANDAY (", &[(Sqlite, 5)]),
    ("UNIXEPOCH (", &[(Sqlite, 5)]),
    ("RAISE (", &[(Sqlite, 4)]),
    ("GO", &[(Tsql, 5)]),
    ("[X]", &[(Tsql, 4)]),
    ("N'", &[(Tsql, 2)]),
    ("~NVARCHAR", &[(Tsql, 3)]),
    ("VARCHAR ( MAX )", &[(Tsql, 5)]),
    ("IDENTITY ( 0", &[(Tsql, 4), (Redshift, 3), (Snowflake, 1)]),
    ("DBO .", &[(Tsql, 4)]),
    ("DECLARE @", &[(Tsql, 6)]),
    ("OBJECT_ID (", &[(Tsql, 5)]),
    ("GETDATE (", &[(Tsql, 3), (Redshift, 2)]),
    ("NOLOCK", &[(Tsql, 6)]),
    ("~UNIQUEIDENTIFIER", &[(Tsql, 6)]),
    ("~DATETIME2", &[(Tsql, 6)]),
    ("~DATETIMEOFFSET", &[(Tsql, 6)]),
    ("NONCLUSTERED", &[(Tsql, 6)]),
    ("PRIMARY KEY CLUSTERED", &[(Tsql, 6)]),
    ("SET NOCOUNT", &[(Tsql, 6)]),
    ("SET ANSI_NULLS", &[(Tsql, 6)]),
    ("SET QUOTED_IDENTIFIER", &[(Tsql, 6)]),
    ("SELECT TOP", &[(Tsql, 4), (Snowflake, 1), (Redshift, 1)]),
    ("BEGIN TRY", &[(Tsql, 6)]),
    ("BEGIN TRAN", &[(Tsql, 6)]),
    ("CROSS APPLY", &[(Tsql, 3), (Oracle, 1)]),
    ("SP_EXECUTESQL", &[(Tsql, 6)]),
    ("SP_RENAME", &[(Tsql, 6)]),
    ("CREATE OR ALTER", &[(Tsql, 6)]),
    ("~VARCHAR2", &[(Oracle, 6)]),
    ("~NVARCHAR2", &[(Oracle, 6)]),
    ("NUMBER (", &[(Oracle, 3), (Snowflake, 2)]),
    ("FROM DUAL", &[(Oracle, 4), (Mysql, 1)]),
    ("SYSDATE", &[(Oracle, 4), (Redshift, 1), (Mysql, 1)]),
    (
        "NVL (",
        &[(Oracle, 2), (Snowflake, 1), (Redshift, 1), (Hive, 1)],
    ),
    (". NEXTVAL ,", &[(Oracle, 3), (Snowflake, 2)]),
    (". NEXTVAL FROM", &[(Oracle, 3), (Snowflake, 2)]),
    ("DBMS_OUTPUT", &[(Oracle, 6)]),
    ("PACKAGE BODY", &[(Oracle, 6)]),
    ("~PLS_INTEGER", &[(Oracle, 6)]),
    ("ROWNUM <", &[(Oracle, 4)]),
    ("ROWNUM =", &[(Oracle, 4)]),
    ("CONNECT BY", &[(Oracle, 3), (Snowflake, 1)]),
    (
        "EXECUTE IMMEDIATE",
        &[(Oracle, 2), (Snowflake, 1), (Bigquery, 1)],
    ),
    ("STRUCT <", &[(Bigquery, 5), (Sparksql, 2), (Hive, 2)]),
    ("ARRAY <", &[(Bigquery, 3), (Sparksql, 2), (Hive, 2)]),
    ("SAFE_CAST", &[(Bigquery, 5)]),
    ("SAFE_DIVIDE", &[(Bigquery, 5)]),
    ("~INT64", &[(Bigquery, 4), (Clickhouse, 3)]),
    ("~FLOAT64", &[(Bigquery, 4), (Clickhouse, 3)]),
    ("_TABLE_SUFFIX", &[(Bigquery, 6)]),
    ("GENERATE_DATE_ARRAY", &[(Bigquery, 6)]),
    ("TIMESTAMP_TRUNC", &[(Bigquery, 4)]),
    ("TIMESTAMP_SUB", &[(Bigquery, 4)]),
    ("COUNTIF", &[(Bigquery, 4), (Clickhouse, 4)]),
    ("SETTINGS _ =", &[(Clickhouse, 2)]),
    ("*MERGETREE", &[(Clickhouse, 9)]),
    ("LOWCARDINALITY", &[(Clickhouse, 9)]),
    ("NULLABLE (", &[(Clickhouse, 6)]),
    ("DATETIME64", &[(Clickhouse, 6)]),
    ("~UINT64", &[(Clickhouse, 5)]),
    ("~UINT32", &[(Clickhouse, 5)]),
    ("~UINT8", &[(Clickhouse, 5)]),
    ("ON CLUSTER", &[(Clickhouse, 6)]),
    ("CODEC (", &[(Clickhouse, 6)]),
    ("PREWHERE", &[(Clickhouse, 9)]),
    ("TODATE (", &[(Clickhouse, 4)]),
    ("TODATETIME (", &[(Clickhouse, 4)]),
    ("TOSTARTOF*", &[(Clickhouse, 4)]),
    ("TOYYYYMM*", &[(Clickhouse, 4)]),
    ("UNIQEXACT*", &[(Clickhouse, 4)]),
    ("COUNTDISTINCT (", &[(Clickhouse, 4)]),
    ("ARRAYJOIN (", &[(Clickhouse, 4)]),
    ("SPLITBYCHAR (", &[(Clickhouse, 4)]),
    ("SPLITBYSTRING (", &[(Clickhouse, 4)]),
    ("DICTGET*", &[(Clickhouse, 4)]),
    ("GLOBAL ANY", &[(Clickhouse, 4)]),
    ("GLOBAL ALL", &[(Clickhouse, 4)]),
    ("~VARIANT", &[(Snowflake, 4)]),
    ("~TIMESTAMP_NTZ", &[(Snowflake, 6)]),
    ("~TIMESTAMP_LTZ", &[(Snowflake, 6)]),
    ("~TIMESTAMP_TZ", &[(Snowflake, 6)]),
    ("LATERAL FLATTEN", &[(Snowflake, 6)]),
    ("CREATE WAREHOUSE", &[(Snowflake, 6)]),
    ("USE WAREHOUSE", &[(Snowflake, 6)]),
    ("USE ROLE", &[(Snowflake, 5)]),
    ("FILE FORMAT", &[(Snowflake, 4)]),
    ("COPY INTO", &[(Snowflake, 4), (Databricks, 2)]),
    ("OBJECT_CONSTRUCT", &[(Snowflake, 6)]),
    ("IFF (", &[(Snowflake, 4)]),
    ("MASKING POLICY", &[(Snowflake, 6)]),
    ("DISTKEY (", &[(Redshift, 8)]),
    ("SORTKEY (", &[(Redshift, 8)]),
    ("DISTSTYLE", &[(Redshift, 8)]),
    ("UNLOAD (", &[(Redshift, 6)]),
    ("READ_CSV_AUTO", &[(Duckdb, 8)]),
    ("READ_CSV", &[(Duckdb, 6)]),
    ("READ_PARQUET", &[(Duckdb, 8)]),
    (
        "TBLPROPERTIES",
        &[(Sparksql, 5), (Hive, 5), (Databricks, 4)],
    ),
    ("USING DELTA", &[(Databricks, 6), (Sparksql, 5)]),
    ("USING PARQUET", &[(Sparksql, 6)]),
    ("STORED AS", &[(Hive, 6), (Sparksql, 3)]),
    ("ROW FORMAT", &[(Hive, 5), (Sparksql, 3)]),
    ("LATERAL VIEW", &[(Sparksql, 5), (Hive, 5)]),
];

const NAMES: &[&str] = &[
    "AS ENUM",
    "CODEC (",
    "COUNTIF",
    "CURRENT_SETTING",
    "DBO .",
    "DELIMITER",
    "DISTSTYLE",
    "FILE FORMAT",
    "IFF (",
    "LANGUAGE C",
    "NULLABLE (",
    "ROW FORMAT",
    "SEARCH_PATH",
    "SET GLOBAL",
    "SETTINGS _ =",
    "STORED AS",
    "SYSDATE",
    "UNLOAD (",
    "~VARIANT",
];

const BEFORE_A_VALUE: &[&str] = &[
    "SELECT",
    "DISTINCT",
    "ALL",
    "BY",
    "AS",
    "WHERE",
    "AND",
    "OR",
    "NOT",
    "ON",
    "SET",
    "FROM",
    "JOIN",
    "INTO",
    "UPDATE",
    "TABLE",
    "COLUMN",
    "WHEN",
    "THEN",
    "ELSE",
    "CASE",
    "IN",
    "LIKE",
    "HAVING",
    "VALUES",
    "USING",
    "EXISTS",
    "BETWEEN",
    "IS",
    "INDEX",
    "CONSTRAINT",
    "TO",
    "KEY",
];

const HEADERS: &[(&str, DialectKind)] = &[
    ("PostgreSQL database dump", Postgres),
    ("MySQL dump", Mysql),
    ("MariaDB dump", DialectKind::Mariadb),
    ("phpMyAdmin SQL Dump", Mysql),
    ("dbms:postgresql", Postgres),
    ("dbms:mysql", Mysql),
    ("dbms:mariadb", DialectKind::Mariadb),
    ("dbms:mssql", Tsql),
    ("dbms:oracle", Oracle),
    ("dbms:sqlite", Sqlite),
];

pub(super) fn dialect(text: &str) -> Option<DialectKind> {
    dialects(text).clear
}

pub(super) struct Scores {
    pub(super) clear: Option<DialectKind>,
    pub(super) all: Vec<Score>,
}

pub(super) struct Score {
    pub(super) dialect: DialectKind,
    pub(super) points: u32,
    not_from_names: u32,
}

impl Score {
    pub(super) const fn is_sure(&self) -> bool {
        self.not_from_names >= SURE
    }
}

pub(super) fn dialects(text: &str) -> Scores {
    let Tokens { words, header } = Tokens::of(text);
    if header.is_some() {
        return Scores {
            clear: header,
            all: Vec::new(),
        };
    }
    let mut scores: Vec<Score> = Vec::new();
    for (sign, points) in SIGNS {
        if !words.contain(sign) {
            continue;
        }
        let may_be_a_name = NAMES.contains(sign);
        for (dialect, weight) in *points {
            let not_from_names = if may_be_a_name { 0 } else { *weight };
            match scores.iter_mut().find(|known| known.dialect == *dialect) {
                Some(score) => {
                    score.points += weight;
                    score.not_from_names += not_from_names;
                }
                None => scores.push(Score {
                    dialect: *dialect,
                    points: *weight,
                    not_from_names,
                }),
            }
        }
    }
    scores.sort_by_key(|score| std::cmp::Reverse(score.points));
    scores.retain(|score| score.points >= LEAST);
    let next = scores.get(1).map_or(0, |score| score.points);
    let clear = scores.first().filter(|score| score.points > next);
    let clear = clear.map(|score| score.dialect);
    Scores { clear, all: scores }
}

struct Tokens {
    words: Words,
    header: Option<DialectKind>,
}

#[derive(Default)]
struct Words {
    list: Vec<String>,
    places: HashMap<String, Vec<usize>>,
}

impl Words {
    fn push(&mut self, word: &str) {
        let word = word.to_ascii_uppercase();
        self.places
            .entry(word.clone())
            .or_default()
            .push(self.list.len());
        self.list.push(word);
    }

    fn contain(&self, sign: &str) -> bool {
        if let Some(end) = sign.strip_prefix('*') {
            return self.places.keys().any(|word| word.ends_with(end));
        }
        if let Some(start) = sign.strip_suffix('*') {
            return self.places.keys().any(|word| word.starts_with(start));
        }
        if let Some(name) = sign.strip_prefix('~') {
            return self.places.get(name).is_some_and(|places| {
                places.iter().any(|place| {
                    let before = place.checked_sub(1).and_then(|at| self.list.get(at));
                    before.is_some_and(|word| ends_a_name(word))
                })
            });
        }
        let mut parts = sign.split(' ');
        let first = parts.next().unwrap_or_default();
        self.places.get(first).is_some_and(|places| {
            places.iter().any(|place| {
                parts
                    .clone()
                    .zip(place + 1..)
                    .all(|(part, at)| self.list.get(at).is_some_and(|word| fits(word, part)))
            })
        })
    }
}

fn fits(word: &str, part: &str) -> bool {
    word == part || (part == ANY_NAME && word.starts_with(is_word))
}

fn ends_a_name(word: &str) -> bool {
    matches!(word, "\"" | "`" | "[X]" | "::")
        || (word.starts_with(|first: char| first.is_alphabetic() || first == '_')
            && !BEFORE_A_VALUE.contains(&word))
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn end_of_quoted(text: &str, quote: char) -> usize {
    let mut letters = text.char_indices().skip(1).peekable();
    while let Some((at, letter)) = letters.next() {
        let next = letters.peek().map(|(_, letter)| *letter);
        if letter == '\\' && quote == '\'' {
            let after = text.get(at + 2..).and_then(|rest| rest.chars().next());
            if next == Some('\\')
                || (next == Some('\'') && after.is_some_and(char::is_alphanumeric))
            {
                _ = letters.next();
            }
        } else if letter == quote {
            if next != Some(quote) {
                return at + quote.len_utf8();
            }
            _ = letters.next();
        }
    }
    text.len()
}

fn end_of_dollars(text: &str) -> Option<usize> {
    let tag = text
        .get(1..)?
        .find('$')
        .and_then(|end| text.get(..end + 2))?;
    let name = tag.trim_matches('$');
    if !name.chars().all(is_word) || name.starts_with(|first: char| first.is_ascii_digit()) {
        return None;
    }
    let body = text.get(tag.len()..)?;
    Some(tag.len() + body.find(tag).map_or(body.len(), |end| end + tag.len()))
}

fn stands_alone(before: &str, after: &str) -> bool {
    let is_blank = |letter: char| letter != '\n' && letter.is_whitespace();
    let start = before.trim_end_matches(is_blank);
    let end = after
        .trim_start_matches(is_blank)
        .trim_start_matches(|letter: char| letter.is_ascii_digit())
        .trim_start_matches(';')
        .trim_start_matches(is_blank);
    [start.chars().next_back(), end.chars().next()]
        .into_iter()
        .flatten()
        .all(|letter| letter == '\n')
}

fn bracketed(before: &str, rest: &str) -> Option<usize> {
    if before.ends_with(|last: char| is_word(last) || matches!(last, ']' | ')' | '"'))
        && !before.ends_with('.')
    {
        return None;
    }
    let end = rest.find([']', '\n'])?;
    let name = rest.get(1..end)?;
    if !rest.get(end..)?.starts_with(']') {
        return None;
    }
    (name.starts_with(|first: char| first.is_alphabetic() || first == '_')
        && !name.contains(['\'', '"', ',', '[', '(']))
    .then_some(end + 1)
}

impl Tokens {
    fn of(text: &str) -> Self {
        let mut words = Words::default();
        let mut headers = Vec::new();
        let mut at = 0;
        let mut arrays = 0_usize;
        while words.list.len() < MOST_WORDS
            && let Some(rest) = text.get(at..)
            && let Some(letter) = rest.chars().next()
        {
            let before = text.get(..at).unwrap_or_default();
            let line = || memchr::memchr(b'\n', rest.as_bytes()).unwrap_or(rest.len());
            let starts_a_line = before.is_empty() || before.ends_with('\n');
            at += if letter.is_whitespace() {
                letter.len_utf8()
            } else if starts_a_line
                && let Some(owner) = client::owner(rest.lines().next().unwrap_or_default())
            {
                words.push(if owner == Sqlite { ".X" } else { "\\X" });
                line()
            } else if letter == '#' && is_an_operator(rest) {
                words.push("#>");
                2
            } else if rest.starts_with("--")
                || (letter == '#' && (stands_alone(before, "") || may_be_an_operator(rest)))
            {
                let end = line();
                let comment = rest.get(..end).unwrap_or_default();
                headers.extend(
                    HEADERS
                        .iter()
                        .filter(|(header, _)| comment.contains(header))
                        .map(|(_, dialect)| *dialect),
                );
                end
            } else if rest.starts_with("/*") {
                if rest.starts_with("/*!") {
                    words.push("/*!");
                }
                rest.find("*/").map_or(rest.len(), |end| end + 2)
            } else if letter == '\'' {
                let national = before.ends_with(['N', 'n'])
                    && words.list.last().is_some_and(|word| word == "N");
                words.push(if national { "N'" } else { "'" });
                end_of_quoted(rest, letter)
            } else if letter == '"' {
                words.push("\"");
                end_of_quoted(rest, letter)
            } else if letter == '`' {
                let end = end_of_quoted(rest, letter);
                words.push("`");
                if rest
                    .get(..end)
                    .is_some_and(|name| name.contains('.') && !name.contains("{{"))
                {
                    words.push("`.`");
                }
                end
            } else if letter == '$'
                && let Some(end) = end_of_dollars(rest)
            {
                words.push("$$");
                end
            } else if letter == '$'
                && rest
                    .get(1..)
                    .is_some_and(|rest| rest.starts_with(|next: char| next.is_ascii_digit()))
            {
                words.push("$1");
                1
            } else if letter == '['
                && arrays == 0
                && let Some(end) = bracketed(before, rest)
            {
                words.push("[X]");
                end
            } else if letter.is_ascii_digit() {
                words.push("0");
                rest.find(|letter: char| !is_word(letter))
                    .unwrap_or(rest.len())
            } else if is_word(letter) {
                let end = rest
                    .find(|letter: char| !is_word(letter))
                    .unwrap_or(rest.len());
                let word = rest.get(..end).unwrap_or_default();
                let after = rest.get(end..).unwrap_or_default();
                let sets_a_sign = || {
                    let next = after.trim_start().chars().next();
                    next.is_none_or(|next| !next.is_alphanumeric() && !matches!(next, '\'' | '"'))
                };
                let is_part_of_a_statement = (word.eq_ignore_ascii_case("go")
                    && !stands_alone(before, after))
                    || (word.eq_ignore_ascii_case("delimiter") && !sets_a_sign());
                if !is_part_of_a_statement {
                    words.push(word);
                }
                let line = after.lines().next().unwrap_or_default().trim();
                if starts_a_line
                    && word.eq_ignore_ascii_case("delimiter")
                    && ["//", "$$"].contains(&line)
                {
                    words.push("X");
                }
                end
            } else if let Some(sign) = ["::", "@>"].iter().find(|sign| rest.starts_with(**sign)) {
                words.push(sign);
                sign.len()
            } else {
                match letter {
                    '[' => arrays += 1,
                    ']' => arrays = arrays.saturating_sub(1),
                    ';' => arrays = 0,
                    _ => {}
                }
                words.push(letter.encode_utf8(&mut [0; 4]));
                letter.len_utf8()
            };
        }
        headers.dedup();
        Self {
            words,
            header: headers.first().copied().filter(|_| headers.len() == 1),
        }
    }
}
