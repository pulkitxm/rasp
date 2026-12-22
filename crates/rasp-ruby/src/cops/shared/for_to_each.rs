use crate::ast::{LocKey, Node};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;

fn is_parentheses_required(collection: Node<'_>) -> bool {
    (collection.is(Kind::Send) && collection.is_operator_method())
        || collection.kind().is_range()
        || collection.kind().is_operator_keyword()
}

fn trailing_comma_in_parentheses(mlhs: Node<'_>) -> Option<Range<'_>> {
    if !mlhs.is(Kind::Mlhs) || !mlhs.loc_is(LocKey::End, ")") {
        return None;
    }
    let last = mlhs.last_child().node()?;
    let gap = last.range().end().join(mlhs.loc_end()?.begin());
    gap.source().contains(',').then_some(gap)
}

fn block_parameters(variable: Node<'_>) -> String {
    let mut gaps: Vec<_> = variable
        .each_node()
        .filter_map(trailing_comma_in_parentheses)
        .collect();
    gaps.sort_by_key(|gap| gap.begin_pos());
    let range = variable.range();
    let mut out = String::new();
    let mut at = range.begin();
    for gap in gaps {
        out.push_str(at.with_end(gap.begin_pos()).source());
        at = gap.end();
    }
    out.push_str(at.with_end(range.end_pos()).source());
    if variable.is(Kind::Mlhs) && variable.child_count() == 1 && variable.loc_begin().is_none() {
        out.push(',');
    }
    out
}

pub fn correct_for_to_each<'a>(fix: &mut Corrector<'a>, node: Node<'a>) -> Option<()> {
    let (variable, collection) = (node.node(0)?, node.node(1)?);
    let (open, close) = if is_parentheses_required(collection) {
        ("(", ")")
    } else {
        ("", "")
    };
    fix.replace(node.range().begin().join(collection.range().begin()), open);
    let collection_end = if collection.is(Kind::Begin) {
        collection.loc_end()?
    } else {
        collection.range()
    };
    let end = node
        .loc_begin()
        .filter(|_| node.is_do())
        .unwrap_or(collection_end)
        .end();
    let dot = if collection.is(Kind::Csend) {
        "&."
    } else {
        "."
    };
    fix.replace(
        collection_end.end().join(end),
        format!("{close}{dot}each do |{}|", block_parameters(variable)),
    );
    Some(())
}
