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
        || joins_two_statements(tree)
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
    let mut parts = Vec::new();
    for part in tree.segments() {
        let mut inside = part.segments().iter();
        if !is_statement(part) && inside.any(is_statement) {
            parts.extend(part.segments());
        } else {
            parts.push(part);
        }
    }
    parts.retain(|part| part.is_code() && !part.is_type(SyntaxKind::ExecuteFileStatement));
    parts.windows(2).any(|pair| {
        let [first, next] = pair else {
            return false;
        };
        is_statement(first) && is_statement(next) && !ends_itself(first)
    })
}

fn is_statement(part: &ErasedSegment) -> bool {
    part.is_type(SyntaxKind::Statement)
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
