use std::cell::OnceCell;

use rustc_hash::FxHashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::element_line_breaks::heredocs;
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &[
        "Style/CollectionQuerying",
        "Style/FloatDivision",
        "Style/HashTransformKeys",
        "Style/HashTransformValues",
        "Style/MapToHash",
        "Style/MapToSet",
        "Style/NilComparison",
        "Style/RedundantFilterChain",
        "Style/RedundantSort",
    ],
    make: |_| Box::new(SingleLineBlockChain::default()),
    ..CopDef::new("Layout/SingleLineBlockChain")
};

#[derive(Default)]
struct SingleLineBlockChain {
    openings: OnceCell<FxHashMap<usize, usize>>,
}

impl SingleLineBlockChain {
    fn is_after_heredoc(&self, cx: &Cx<'_>, range: Range<'_>) -> bool {
        let openings = self.openings.get_or_init(|| {
            let mut openings = FxHashMap::default();
            for heredoc in cx.heredocs() {
                let end = heredoc.opening.end_pos();
                let first = openings.entry(heredoc.opening.line()).or_insert(end);
                *first = end.min(*first);
            }
            openings
        });
        cx.keeps_code()
            && openings
                .get(&range.line())
                .is_some_and(|end| *end <= range.begin_pos())
    }
}

fn chained_call<'a>(node: Node<'a>, block: Node<'a>) -> Option<Range<'a>> {
    let end_line = block.loc_end()?.line();
    let dot = node.loc_dot()?;
    let selector = node.loc_selector().or(node.loc_begin())?;
    (block.loc_begin()?.line() >= end_line
        && dot.line() <= end_line
        && dot.column() < selector.column())
    .then(|| dot.with_end(selector.end_pos()))
}

impl<'a> Cop<'a> for SingleLineBlockChain {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(block) = node.receiver().filter(|receiver| receiver.is_any_block()) else {
            return;
        };
        let Some(range) = chained_call(node, block) else {
            return;
        };
        if !heredocs(block).any(|heredoc| heredoc.first_line() == range.line()) {
            cx.add(
                range,
                "Put method call on a separate line if chained to a single line block.",
                |fix| {
                    if !self.is_after_heredoc(cx, range) {
                        fix.insert_before(range, "\n");
                    }
                },
            );
        }
    }
}
