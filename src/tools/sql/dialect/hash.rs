use std::path::Path;

use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::parser::segments::ErasedSegment;

use super::super::fixed::Setup;
use super::{Guess, Hash, are_kin};

pub(super) const WITH_COMMENTS: &[DialectKind] = &[
    DialectKind::Ansi,
    DialectKind::Mysql,
    DialectKind::Mariadb,
    DialectKind::Doris,
    DialectKind::Starrocks,
    DialectKind::Bigquery,
    DialectKind::Snowflake,
    DialectKind::Clickhouse,
];

const LONGEST_OPERATOR: usize = 16;

fn operand(rest: &str) -> Option<&str> {
    let after = rest.strip_prefix("#>>").or_else(|| rest.strip_prefix("#>"));
    after.or_else(|| {
        rest.strip_prefix("#-")
            .filter(|rest| !rest.starts_with('-'))
    })
}

pub(super) fn may_be_an_operator(rest: &str) -> bool {
    operand(rest).is_some()
}

pub(super) fn is_an_operator(rest: &str) -> bool {
    operand(rest).is_some_and(|operand| {
        let operand = operand.trim_start();
        let is_an_array = || {
            let word = operand.get(..5);
            let rest = operand.get(5..).unwrap_or_default().trim_start();
            word.is_some_and(|word| word.eq_ignore_ascii_case("array")) && rest.starts_with('[')
        };
        operand.starts_with("'{") || is_an_array()
    })
}

fn comments_in_statements(tree: &ErasedSegment) -> Vec<ErasedSegment> {
    let mut is_in_a_statement = false;
    let mut words = tree.get_raw_segments();
    words.retain(|word| {
        let raw = word.raw();
        if word.is_code() && !raw.is_empty() {
            is_in_a_statement = raw != ";";
        }
        is_in_a_statement && word.is_comment() && raw.starts_with('#')
    });
    words
}

pub(crate) fn hides_an_operator(tree: &ErasedSegment, has_no_comments: bool) -> bool {
    if memchr::memchr(b'#', tree.raw().as_bytes()).is_none() {
        return false;
    }
    let comments = comments_in_statements(tree);
    comments
        .iter()
        .any(|comment| has_no_comments || may_be_an_operator(comment.raw()))
}

fn has_an_unclear_operator(tree: &ErasedSegment, is_mysql: bool) -> bool {
    let words = tree.get_raw_segments();
    words.iter().enumerate().any(|(at, word)| {
        if !word.is_code() || !word.raw().starts_with('#') {
            return false;
        }
        let mut rest = String::new();
        for word in words.iter().skip(at).filter(|word| !word.is_whitespace()) {
            rest.push_str(word.raw());
            if rest.len() > LONGEST_OPERATOR {
                break;
            }
        }
        may_be_an_operator(&rest) && (is_mysql || !is_an_operator(&rest))
    })
}

pub(super) fn misreads_a_hash(guess: Guess, tree: &ErasedSegment) -> bool {
    if memchr::memchr(b'#', tree.raw().as_bytes()).is_none() {
        return false;
    }
    let comments = comments_in_statements(tree);
    if comments.iter().any(|word| is_an_operator(word.raw())) {
        return true;
    }
    let has_no_comments =
        guess.hash == Hash::StartsNoComment || !WITH_COMMENTS.contains(&guess.dialect);
    if has_no_comments && !comments.is_empty() {
        return true;
    }
    if guess
        .shown
        .is_some_and(|shown| are_kin(shown, guess.dialect))
    {
        return false;
    }
    let is_unclear = comments.iter().any(|word| may_be_an_operator(word.raw()));
    if is_unclear
        && guess.shown == Some(DialectKind::Postgres)
        && guess.hash != Hash::StartsAComment
    {
        return true;
    }
    let mysql = [Some(DialectKind::Mysql), Some(DialectKind::Mariadb)];
    let other = if is_unclear {
        DialectKind::Postgres
    } else if has_an_unclear_operator(tree, mysql.contains(&guess.shown)) {
        DialectKind::Mysql
    } else {
        return false;
    };
    let other = Setup::plain(other, false, None);
    other.is_some_and(|other| other.parses(Path::new("other.sql"), tree.raw()))
}
