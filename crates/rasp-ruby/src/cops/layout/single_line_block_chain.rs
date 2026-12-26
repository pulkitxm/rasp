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
    make: |_| Box::new(SingleLineBlockChain),
    ..CopDef::new("Layout/SingleLineBlockChain")
};

struct SingleLineBlockChain;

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
        let is_after_heredoc = || {
            cx.keeps_code()
                && cx.heredocs().iter().any(|heredoc| {
                    heredoc.opening.line() == range.line()
                        && heredoc.opening.end_pos() <= range.begin_pos()
                })
        };
        if !heredocs(block).any(|heredoc| heredoc.first_line() == range.line()) {
            cx.add(
                range,
                "Put method call on a separate line if chained to a single line block.",
                |fix| {
                    if !is_after_heredoc() {
                        fix.insert_before(range, "\n");
                    }
                },
            );
        }
    }
}
