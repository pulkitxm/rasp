use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::parser::segments::ErasedSegment;

pub(in crate::tools::sql) fn doubt(
    tree: &ErasedSegment,
    dialect: DialectKind,
    reads_more: bool,
) -> Option<String> {
    let mut words = tree.get_raw_segments();
    words.retain(|word| !word.raw().is_empty());
    if words.windows(2).any(splits_a_name) {
        return Some(format!(
            "has a name with a quote in it, which sqruff reads as two names in {} SQL",
            dialect.as_ref()
        ));
    }
    (dialect == DialectKind::Tsql && calls_barely(tree, reads_more))
        .then(|| "calls a procedure without `EXEC`, so rasp does not choose tsql for it".to_owned())
}

fn calls_barely(tree: &ErasedSegment, only_starts_a_batch: bool) -> bool {
    let calls = tree.recursive_crawl(
        &SyntaxSet::single(SyntaxKind::ExecuteScriptStatement),
        true,
        &SyntaxSet::EMPTY,
        true,
    );
    calls.iter().any(|call| {
        let raw = call.raw();
        let name = raw.split_whitespace().next().unwrap_or_default();
        let word = name.split(['(', '@', '[', '"']).next().unwrap_or_default();
        let is_exec = ["exec", "execute"]
            .iter()
            .any(|known| word.eq_ignore_ascii_case(known));
        let names_a_procedure = name.contains('.')
            || ["sp_", "xp_"].iter().any(|start| {
                let head = name.get(..start.len());
                head.is_some_and(|head| head.eq_ignore_ascii_case(start))
            });
        !(is_exec || only_starts_a_batch && names_a_procedure)
    })
}

fn splits_a_name(pair: &[ErasedSegment]) -> bool {
    let kinds = [SyntaxKind::DoubleQuote, SyntaxKind::QuotedIdentifier];
    pair.iter()
        .all(|word| word.raw().starts_with('"') && kinds.iter().any(|kind| word.is_type(*kind)))
}
