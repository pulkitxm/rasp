use hashbrown::HashSet;
use sqruff_lib::core::linter::common::ParsedString;
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::parser::segments::ErasedSegment;
use sqruff_lib_core::parser::segments::fix::FixPatch;
use sqruff_lib_core::templaters::{TemplateSliceKind, TemplatedFile};

pub(super) fn unread_line(parsed: &ParsedString) -> Option<usize> {
    let lines = parsed.violations.iter().map(|problem| problem.line_no);
    (!is_read(parsed)).then(|| lines.min().unwrap_or_default())
}

fn is_read(parsed: &ParsedString) -> bool {
    let is_read = |tree: &ErasedSegment| {
        !tree.is_type(SyntaxKind::Unparsable)
            && !tree.descendant_type_set().contains(SyntaxKind::Unparsable)
    };
    parsed.violations.is_empty()
        && parsed.alternate_variants.is_empty()
        && parsed.tree.as_ref().is_some_and(is_read)
}

pub(super) fn patches(tree: &ErasedSegment, file: &TemplatedFile) -> Vec<FixPatch> {
    let mut seen = HashSet::new();
    let mut kept: Vec<_> = tree
        .iter_patches(file)
        .into_iter()
        .filter(|patch| {
            let slices = file.raw_slices_spanning_source_slice(&patch.source_slice);
            let is_literal = slices
                .iter()
                .all(|slice| slice.has_slice_kind(TemplateSliceKind::Literal));
            let starts_a_slice = patch.is_zero_length_source()
                && slices
                    .first()
                    .is_some_and(|slice| slice.source_idx == patch.source_slice.start);
            seen.insert(patch.dedupe_tuple())
                && (is_literal || patch.is_source_fix() || starts_a_slice)
        })
        .collect();
    kept.sort_by_key(|patch| patch.source_slice.start);
    kept
}
