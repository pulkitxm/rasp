use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::parser::segments::ErasedSegment;

use super::super::fixed::UNCLEAR_HASH;
use super::hash::misreads_a_hash;
use super::proof::is_of_a_database;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Guess {
    pub(crate) dialect: DialectKind,
    pub(crate) only_the_parser_chose: bool,
    pub(crate) shown: Option<DialectKind>,
    pub(crate) has_no_comments_with_a_hash: bool,
}

pub(crate) fn misread(guess: Guess, tree: &ErasedSegment) -> Option<&'static str> {
    if guess.only_the_parser_chose && !is_of_a_database(tree) {
        return Some("nothing in it shows a database that has such SQL");
    }
    if misreads_a_hash(guess, tree) {
        return Some(UNCLEAR_HASH);
    }
    if splits_a_name(tree) {
        return Some("sqruff reads a name with a quote in it as two names");
    }
    if guess.dialect == DialectKind::Tsql {
        if calls_without_exec(tree) {
            return Some(
                "it calls a procedure without `EXEC`, so rasp does not choose tsql for it",
            );
        }
        if names_nothing(tree) {
            return Some("tsql reads `[]` as a name, so rasp does not choose tsql for it");
        }
    }
    None
}

fn calls_without_exec(tree: &ErasedSegment) -> bool {
    let calls = tree.recursive_crawl(
        &SyntaxSet::single(SyntaxKind::ExecuteScriptStatement),
        true,
        &SyntaxSet::EMPTY,
        true,
    );
    calls.iter().any(|call| {
        let words = call.get_raw_segments();
        let first = words.iter().find(|word| word.is_code());
        let first = first.map_or("", |word| word.raw().as_str());
        !["exec", "execute", "throw"]
            .iter()
            .any(|word| first.eq_ignore_ascii_case(word))
    })
}

fn names_nothing(tree: &ErasedSegment) -> bool {
    let mut words = tree.get_raw_segments().into_iter();
    words.any(|word| {
        word.raw().starts_with('[') && word.raw().trim_matches(['[', ']']).trim().is_empty()
    })
}

fn splits_a_name(tree: &ErasedSegment) -> bool {
    let words = tree.get_raw_segments();
    let quoted = words
        .iter()
        .filter(|word| !word.raw().is_empty())
        .map(|word| {
            ['"', '`']
                .into_iter()
                .find(|quote| word.raw().starts_with(*quote))
        });
    let mut before = None;
    quoted.into_iter().any(|quote| {
        let after_another = quote.is_some() && before == quote;
        before = quote;
        after_another
    })
}
