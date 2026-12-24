use std::borrow::Cow;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::helpers::{Config as _, ToMatchable as _};
use sqruff_lib_core::parser::grammar::Ref;
use sqruff_lib_core::parser::grammar::anyof::one_of;
use sqruff_lib_core::parser::lexer::{Cursor, Matcher, Pattern};
use sqruff_lib_core::parser::matchable::{Matchable, MatchableTrait as _, MatchableTraitImpl};
use sqruff_lib_core::parser::node_matcher::NodeMatcher;

use self::notation::Notation;
use super::config::has_at_parameters;
use super::engine::completed;

mod ansi;
mod db2;
mod duckdb;
mod mysql;
mod notation;
mod oracle;
mod postgres;
mod redshift;
mod sparksql;
mod sqlite;
#[cfg(test)]
mod tests;
mod tsql;

type Rules = &'static [&'static str];
type Tokens = &'static [(&'static str, &'static str, SyntaxKind)];

const fn tokens(kind: DialectKind) -> Tokens {
    match kind {
        DialectKind::Sqlite => sqlite::TOKENS,
        _ => &[],
    }
}

const fn rules(kind: DialectKind) -> Rules {
    match kind {
        DialectKind::Ansi => ansi::RULES,
        DialectKind::Db2 => db2::RULES,
        DialectKind::Duckdb => duckdb::RULES,
        DialectKind::Mysql | DialectKind::Mariadb => mysql::RULES,
        DialectKind::Oracle => oracle::RULES,
        DialectKind::Postgres => postgres::RULES,
        DialectKind::Redshift => redshift::RULES,
        DialectKind::Sparksql | DialectKind::Databricks => sparksql::RULES,
        DialectKind::Sqlite => sqlite::RULES,
        DialectKind::Tsql => tsql::RULES,
        _ => &[],
    }
}

struct Known {
    kind: DialectKind,
    section: Option<Value>,
    has_at_parameters: bool,
    dialect: Arc<OnceLock<Arc<Dialect>>>,
}

static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());
const MOST_KNOWN: usize = 32;

pub(super) fn extended(config: &FluffConfig) -> Arc<Dialect> {
    let dialect = known(config);
    Arc::clone(dialect.get_or_init(|| Arc::new(fresh(config).0)))
}

fn known(config: &FluffConfig) -> Arc<OnceLock<Arc<Dialect>>> {
    let kind = config.dialect_kind();
    let section = config.dialect_section(kind);
    let has_at_parameters = has_at_parameters(config);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let found = known
        .iter()
        .filter(|known| known.has_at_parameters == has_at_parameters)
        .find(|known| known.kind == kind && known.section.as_ref() == section);
    if let Some(found) = found {
        return Arc::clone(&found.dialect);
    }
    if known.len() >= MOST_KNOWN {
        known.clear();
    }
    let dialect = Arc::default();
    known.push(Known {
        kind,
        section: section.cloned(),
        has_at_parameters,
        dialect: Arc::clone(&dialect),
    });
    dialect
}

fn fresh(config: &FluffConfig) -> (Dialect, Vec<&'static str>) {
    let mut own = config.clone();
    drop(own.override_dialect(config.dialect_kind()));
    let mut dialect = own.get_dialect().clone();
    let broken = broken(&mut dialect);
    (completed(dialect, has_at_parameters(config)), broken)
}

fn broken(dialect: &mut Dialect) -> Vec<&'static str> {
    let tokens = tokens(dialect.name()).iter();
    let tokens: Vec<_> = tokens
        .map(|(name, pattern, kind)| Matcher::regex(name, pattern, *kind))
        .collect();
    if !tokens.is_empty() {
        dialect.insert_lexer_matchers(tokens, "whitespace");
    }
    if dialect.name() == DialectKind::Sqlite {
        end_comments_at_their_first_end(dialect);
    }
    let rules = rules(dialect.name()).iter().copied();
    let found = rules.filter(|rule| add(dialect, rule).is_none()).collect();
    dialect.expand();
    found
}

fn flat_comment(cursor: &mut Cursor<'_>) -> bool {
    if (cursor.shift(), cursor.shift()) != ('/', '*') {
        return false;
    }
    loop {
        match cursor.shift() {
            '\0' => return true,
            '*' if cursor.peek() == '/' => {
                _ = cursor.shift();
                return true;
            }
            _ => {}
        }
    }
}

fn end_comments_at_their_first_end(dialect: &mut Dialect) {
    let line_end = Pattern::legacy("newline", |_| true, r"\r\n|\n", SyntaxKind::Newline);
    let blanks = Pattern::legacy(
        "whitespace",
        |_| true,
        r"[^\S\r\n]+",
        SyntaxKind::Whitespace,
    );
    let comment = Matcher::native("block_comment", flat_comment, SyntaxKind::BlockComment)
        .subdivider(line_end)
        .post_subdivide(blanks);
    dialect.patch_lexer_matchers(vec![comment]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Replace,
    Or,
    Then,
}

fn add(dialect: &mut Dialect, rule: &'static str) -> Option<()> {
    let (head, body) = rule.split_once('=')?;
    let head = head.trim_end();
    let (head, change) = match (head.strip_suffix('|'), head.strip_suffix('+')) {
        (Some(head), _) => (head, Change::Or),
        (_, Some(head)) => (head, Change::Then),
        _ => (head, Change::Replace),
    };
    let (name, kind) = match head.split_once(':') {
        Some((name, kind)) => (name.trim(), Some(kind.trim().parse::<SyntaxKind>().ok()?)),
        None => (head.trim(), None),
    };
    let notation = Notation::read(body)?;
    for word in notation.keywords {
        if !dialect.sets("reserved_keywords").contains(word) {
            dialect.add_keyword_to_set("unreserved_keywords", word);
        }
    }
    let new = notation.matchable;
    if let Some(kind) = kind {
        let mut node = NodeMatcher::new(kind, |_| Ref::new("FileSegment").to_matchable());
        node.replace(new);
        dialect.add([(Cow::Borrowed(name), node.to_matchable().into())]);
        return Some(());
    }
    let changed = match change {
        Change::Replace => new,
        Change::Or => either(inner(dialect, name), new),
        Change::Then => notation::sequence(vec![inner(dialect, name), new]),
    };
    dialect.replace_grammar(name, changed);
    Some(())
}

fn either(old: Matchable, new: Matchable) -> Matchable {
    let ends = match &*old {
        MatchableTraitImpl::AnyNumberOf(old) => old.terminators.clone(),
        _ => Vec::new(),
    };
    one_of(vec![old, new])
        .config(|either| either.terminators = ends)
        .to_matchable()
}

fn inner(dialect: &Dialect, name: &str) -> Matchable {
    let found = dialect.grammar(name);
    found.match_grammar(dialect).unwrap_or(found)
}
