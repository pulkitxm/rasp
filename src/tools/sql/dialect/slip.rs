use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::parser::segments::ErasedSegment;

pub(super) fn has_a_slip(tree: &ErasedSegment) -> bool {
    let mut words = tree.get_raw_segments();
    words.retain(|word| !word.raw().is_empty());
    let hides_a_command = words
        .iter()
        .any(|word| word.is_comment() && word.raw().starts_with('\\'));
    words.retain(ErasedSegment::is_code);
    hides_a_command
        || words.windows(2).any(is_a_slip)
        || lacks_a_semicolon(tree)
        || selects_nothing(tree)
}

fn is_a_slip(pair: &[ErasedSegment]) -> bool {
    let [first, next] = pair else {
        return false;
    };
    let values = [SyntaxKind::NumericLiteral, SyntaxKind::QuotedLiteral];
    let ends_a_list = first.raw() == "," && next.raw() == ")";
    let lacks_a_comma = first.is_type(SyntaxKind::NumericLiteral)
        && values.iter().any(|kind| next.is_type(*kind))
        && !next.raw().starts_with(['+', '-']);
    ends_a_list || lacks_a_comma
}

fn lacks_a_semicolon(tree: &ErasedSegment) -> bool {
    let mut is_open = false;
    tree.segments().iter().any(|part| {
        let starts = part.is_type(SyntaxKind::Statement);
        let follows = starts && is_open;
        if starts {
            is_open = true;
        } else if part.is_code() {
            is_open = false;
        }
        follows
    })
}

fn selects_nothing(tree: &ErasedSegment) -> bool {
    let has = |part: &ErasedSegment, kind| part.segments().iter().any(|part| part.is_type(kind));
    let clauses = SyntaxSet::new(&[SyntaxKind::SelectStatement, SyntaxKind::SelectClause]);
    let found = tree.recursive_crawl(&clauses, true, &SyntaxSet::EMPTY, true);
    found.iter().any(|part| {
        if part.is_type(SyntaxKind::SelectClause) {
            !has(part, SyntaxKind::SelectClauseElement)
        } else {
            !has(part, SyntaxKind::SelectClause)
        }
    })
}
