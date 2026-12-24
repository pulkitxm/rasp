use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::parser::segments::ErasedSegment;

use super::slip::has_a_slip;

pub(crate) fn misread(
    dialect: DialectKind,
    tree: &ErasedSegment,
    reads_more: bool,
    only_the_parser_chose: bool,
) -> Option<&'static str> {
    if splits_a_name(tree) {
        return Some("sqruff reads a name with a quote in it as two names");
    }
    if only_the_parser_chose && has_a_slip(tree) {
        return Some("only a dialect that nothing points to reads it, and it looks like a slip");
    }
    if dialect == DialectKind::Tsql {
        if calls_without_exec(tree, reads_more) {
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

fn calls_without_exec(tree: &ErasedSegment, only_starts_a_batch: bool) -> bool {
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
        let is_exec = ["exec", "execute", "throw"]
            .iter()
            .any(|word| first.eq_ignore_ascii_case(word));
        !(is_exec || only_starts_a_batch && names_a_procedure(call))
    })
}

fn names_a_procedure(call: &ErasedSegment) -> bool {
    let raw = call.raw();
    let name = raw.split_whitespace().next().unwrap_or_default();
    let starts_with = |start: &&str| {
        let head = name.get(..start.len());
        head.is_some_and(|head| head.eq_ignore_ascii_case(start))
    };
    name.contains('.') || ["sp_", "xp_"].iter().any(|start| starts_with(start))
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
