use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::parser::segments::ErasedSegment;

use super::proof::is_of_a_database;

pub(crate) fn misread(
    dialect: DialectKind,
    tree: &ErasedSegment,
    only_the_parser_chose: bool,
) -> Option<&'static str> {
    if only_the_parser_chose && !is_of_a_database(tree) {
        return Some("nothing in it shows a database that has such SQL");
    }
    if dialect == DialectKind::Ansi {
        return hides_an_operator(tree)
            .then_some("ansi reads an operator with `#` in it as a comment");
    }
    if splits_a_name(tree) {
        return Some("sqruff reads a name with a quote in it as two names");
    }
    if dialect == DialectKind::Tsql {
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

fn hides_an_operator(tree: &ErasedSegment) -> bool {
    let mut follows_code = false;
    tree.get_raw_segments().iter().any(|word| {
        let raw = word.raw();
        if raw.contains('\n') {
            follows_code = false;
        } else if word.is_code() {
            follows_code |= !raw.is_empty();
        }
        follows_code && !word.is_code() && starts_with_an_operator(raw)
    })
}

fn starts_with_an_operator(comment: &str) -> bool {
    let Some(rest) = comment.strip_prefix("#-") else {
        return comment.starts_with("#>");
    };
    rest.trim_start().starts_with(['\'', '$', '@', '(', ':'])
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
        .map(|word| word.raw().starts_with('"'));
    let mut before = false;
    quoted.into_iter().any(|is_quoted| {
        let after_another = before && is_quoted;
        before = is_quoted;
        after_another
    })
}
