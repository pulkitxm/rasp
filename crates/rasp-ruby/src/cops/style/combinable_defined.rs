use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::And],
    autocorrect: true,
    make: |_| Box::new(CombinableDefined),
    ..CopDef::new("Style/CombinableDefined")
};

struct CombinableDefined;

const OPERATORS: [&str; 2] = ["&&", "and"];

fn is_in_and(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| parent.is(Kind::And))
}

fn removal_range(call: Node<'_>) -> Option<Range<'_>> {
    let term = std::iter::successors(Some(call), |node| node.parent()).find(|n| is_in_and(*n))?;
    let range = term.range();
    let src = range.src;
    let range = if term.parent()?.last_child().node() == Some(term) {
        let begin = (0..=range.begin_pos()).rev().find(|&pos| {
            let text = src.slice(pos, (pos + 3).min(src.len()));
            OPERATORS.iter().any(|operator| text.starts_with(operator))
        })?;
        range.with_begin(begin.saturating_sub(1))
    } else {
        let end = (range.end_pos() + 1..=src.len()).find(|&end| {
            let text = src.slice(end.saturating_sub(3), end);
            OPERATORS.iter().any(|operator| text.ends_with(operator))
        })?;
        range.with_end(end)
    };
    Some(with_surrounding_space(range, Space::RIGHT.no_newlines()))
}

impl<'a> Cop<'a> for CombinableDefined {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let terms: Vec<_> = node
            .descendants()
            .filter(|n| is_in_and(*n) && !n.is(Kind::And))
            .collect();
        if !terms.iter().all(|term| term.is(Kind::Defined)) {
            return;
        }
        let calls: Vec<_> = terms
            .iter()
            .filter_map(|term| term.first_argument())
            .filter(|subject| subject.is(Kind::Const) || subject.is_call())
            .collect();
        let namespaces: Vec<_> = calls.iter().filter_map(|call| call.node(0)).collect();
        if let Some(call) = calls.iter().find(|call| namespaces.contains(call)) {
            cx.add(
                node,
                "Combine nested `defined?` calls.",
                |fix| match removal_range(*call) {
                    Some(range) => fix.remove(range),
                    None => cx.abort(),
                },
            );
        }
    }
}
