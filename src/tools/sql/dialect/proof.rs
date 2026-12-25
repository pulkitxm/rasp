use std::path::Path;

use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::parser::segments::ErasedSegment;

use super::super::fixed::Setup;

pub(super) const EXTENSIONS: &[&str] = &[
    "ALTER TABLE IF EXISTS",
    "ALTER INDEX",
    "ALTER SYSTEM",
    "ALTER COLUMN x TYPE",
    "ALTER x TYPE",
    "DROP CONSTRAINT",
    "DROP PRIMARY KEY",
    "DROP FOREIGN KEY",
    "RENAME CONSTRAINT",
    "RENAME COLUMN",
    "ADD PARTITION",
    "DROP PARTITION",
    "AS IDENTITY",
    "RESTART IDENTITY",
    "TEMP TABLE",
    "TEMPORARY TABLE",
    "TEMP VIEW",
    "TEMPORARY VIEW",
    "MATERIALIZED VIEW",
    "CREATE STREAM",
    "CREATE TASK",
    "CREATE STAGE",
    "CREATE PIPE",
    "CREATE MACRO",
    "CREATE SYNONYM",
    "COMMENT ON",
    "COPY x",
    "REPLACE INTO",
    "LATERAL VIEW",
    "FROM VALUES",
    "* EXCEPT (",
    "* EXCLUDE (",
    "ARRAY [",
    "TRANSFORM (",
    "GROUP BY ALL",
    "WITH ROLLUP",
    "WITHIN GROUP",
    "ASOF JOIN",
    "ANTI JOIN",
    "SEMI JOIN",
    "INTERVAL 0",
    "TABLESAMPLE",
    "FOR UPDATE",
    "QUALIFY",
    "PIVOT",
    "UNPIVOT",
    "REGEXP",
    "RLIKE",
    "ILIKE",
    "LAMBDA",
    "RETURNING",
    "ON CONFLICT",
    "CREATE TYPE x AS ENUM (",
    "UNIQUE KEY x",
    "AFTER x",
    "REINDEX",
    "VACUUM",
    "CALL",
    "ADD COLUMN IF NOT EXISTS",
    "DROP INDEX",
    "DROP KEY",
    "PARTITION BY RANGE",
    "PARTITION BY LIST",
    "PARTITION BY HASH",
    "PARTITION OF",
    "ENABLE TRIGGER",
    "DISABLE TRIGGER",
    "SIMILAR TO",
    "DELETE FROM x USING",
    "INSERT INTO x SET",
    "FOR SHARE",
    "FULLTEXT",
    "IDENTIFIED BY",
    "GENERATED ALWAYS AS (",
    "RENAME TABLE",
    "OPTIMIZE TABLE",
    "FLUSH",
    "SHOW",
    "DESCRIBE",
    "LISTEN",
    "NOTIFY",
    "ANALYZE",
    "LOCK TABLE",
    "ATTACH",
    "DETACH",
    "STRICT",
    "->",
    "->>",
    "@@",
    "@ @",
];

const HOLDS_OTHERS: &[&str] = &["BEGIN", "SET"];
const NAME: &str = "x";
const NUMBER: &str = "0";

pub(super) fn is_of_a_database(tree: &ErasedSegment) -> bool {
    !has_a_slip(tree) && is_standard(&without_extensions(tree))
}

fn is_standard(text: &str) -> bool {
    let ansi = Setup::plain(DialectKind::Ansi, false, None);
    ansi.is_some_and(|ansi| ansi.reads(Path::new("standard.sql"), text))
}

fn without_extensions(tree: &ErasedSegment) -> String {
    let mut rest = String::new();
    for part in parts(tree) {
        let raw = part.raw();
        if !part.is_code() {
            rest.push_str(raw);
        } else if (is_statement(part) && !is_extended(part)) || is_text(part) {
            rest.push_str(raw.trim_end().trim_end_matches(';'));
            rest.push_str(";\n");
        }
    }
    rest
}

fn is_text(part: &ErasedSegment) -> bool {
    if !part.is_type(SyntaxKind::ExecuteFileStatement) {
        return false;
    }
    let mut words = part.raw().split_whitespace();
    let command = words.next().unwrap_or_default();
    let file = words.next().filter(|_| !command.starts_with('@'));
    !file.unwrap_or(command).contains(['.', '/'])
}

fn is_extended(statement: &ErasedSegment) -> bool {
    let words = statement.get_raw_segments();
    let words = words.iter().filter(|word| word.is_code());
    let words: Vec<_> = words.map(word_of).collect();
    if words
        .first()
        .is_some_and(|word| HOLDS_OTHERS.contains(&word.as_str()))
    {
        return false;
    }
    EXTENSIONS.iter().any(|extension| {
        let parts = || extension.split(' ');
        let mut places = words.windows(parts().count());
        places.any(|place| parts().eq(place.iter().map(String::as_str)))
    })
}

fn word_of(segment: &ErasedSegment) -> String {
    let raw = segment.raw();
    if segment.is_type(SyntaxKind::NumericLiteral) {
        NUMBER.to_owned()
    } else if segment.is_type(SyntaxKind::Keyword) || !raw.contains(char::is_alphanumeric) {
        raw.to_ascii_uppercase()
    } else {
        NAME.to_owned()
    }
}

fn parts(tree: &ErasedSegment) -> Vec<&ErasedSegment> {
    let mut parts = Vec::new();
    for part in tree.segments() {
        if !is_statement(part) && part.segments().iter().any(is_statement) {
            parts.extend(part.segments());
        } else {
            parts.push(part);
        }
    }
    parts
}

fn is_statement(part: &ErasedSegment) -> bool {
    part.is_type(SyntaxKind::Statement)
}

fn has_a_slip(tree: &ErasedSegment) -> bool {
    let mut words = tree.get_raw_segments();
    words.retain(|word| !word.raw().is_empty());
    if words.iter().any(hides_code) || lacks_a_semicolon(tree) || joins_two_statements(tree) {
        return true;
    }
    words.retain(ErasedSegment::is_code);
    words.iter().any(takes_a_statement_for_a_name)
        || words.windows(2).any(lacks_a_comma)
        || lacks_a_type_or_a_bracket(&words)
}

fn lacks_a_type_or_a_bracket(words: &[ErasedSegment]) -> bool {
    let is = |word: &ErasedSegment, other: &str| word.raw().eq_ignore_ascii_case(other);
    let starts = |at: usize, with: &[&str]| {
        let words = words.get(at..).unwrap_or_default();
        words.len() >= with.len() && words.iter().zip(with).all(|(word, with)| is(word, with))
    };
    (0..words.len()).any(|at| {
        if starts(at, &["LESS", "THAN"]) {
            let bound = words.get(at + 2);
            return !bound.is_some_and(|word| is(word, "(") || is(word, "MAXVALUE"));
        }
        if !starts(at, &["ADD", "COLUMN"]) {
            return false;
        }
        let condition = ["IF", "NOT", "EXISTS"];
        let name = at + 2 + if starts(at + 2, &condition) { 3 } else { 0 };
        let of_the_column = words.get(name + 1);
        of_the_column.is_none_or(|word| is(word, ";") || is(word, ","))
    })
}

fn hides_code(word: &ErasedSegment) -> bool {
    let hides = ["\\", "//"];
    word.is_comment() && hides.iter().any(|start| word.raw().starts_with(start))
}

fn lacks_a_semicolon(tree: &ErasedSegment) -> bool {
    let mut parts = parts(tree);
    parts.retain(|part| part.is_code() && !part.is_type(SyntaxKind::ExecuteFileStatement));
    parts.windows(2).any(|pair| {
        let [first, next] = pair else {
            return false;
        };
        is_statement(first) && is_statement(next) && !ends_itself(first)
    })
}

fn ends_itself(statement: &ErasedSegment) -> bool {
    let words = statement.get_raw_segments();
    let last = words.iter().rfind(|word| word.is_code());
    last.is_some_and(|word| matches!(word.raw().as_str(), ";" | "/"))
}

fn joins_two_statements(tree: &ErasedSegment) -> bool {
    let joined = SyntaxSet::single(SyntaxKind::MetaCommandStatement);
    let found = tree.recursive_crawl(&joined, true, &SyntaxSet::EMPTY, true);
    found.iter().any(|joined| {
        let parts = joined.segments().iter();
        parts.filter(|part| !part.segments().is_empty()).count() > 1
    })
}

fn takes_a_statement_for_a_name(word: &ErasedSegment) -> bool {
    let starts = [
        "ALTER", "COMMIT", "CREATE", "DELETE", "DROP", "GRANT", "INSERT", "MERGE", "ROLLBACK",
        "SELECT", "UPDATE", "WITH",
    ];
    !word.is_type(SyntaxKind::Keyword)
        && starts
            .iter()
            .any(|start| word.raw().eq_ignore_ascii_case(start))
}

fn lacks_a_comma(pair: &[ErasedSegment]) -> bool {
    let [first, next] = pair else {
        return false;
    };
    let is_a_number = |word: &ErasedSegment| word.is_type(SyntaxKind::NumericLiteral);
    let is_a_value =
        |word: &ErasedSegment| is_a_number(word) || word.is_type(SyntaxKind::QuotedLiteral);
    let has_one_too_many = first.raw() == "," && matches!(next.raw().as_str(), ")" | "," | ";");
    let lacks_one = is_a_value(first)
        && is_a_value(next)
        && (is_a_number(first) || is_a_number(next))
        && !next.raw().starts_with(['+', '-']);
    has_one_too_many || lacks_one
}
