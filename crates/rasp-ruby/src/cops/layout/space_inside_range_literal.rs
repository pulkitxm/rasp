use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Erange, Kind::Irange],
    autocorrect: true,
    make: |_| Box::new(SpaceInsideRangeLiteral),
    ..CopDef::new("Layout/SpaceInsideRangeLiteral")
};

struct SpaceInsideRangeLiteral;

impl<'a> Cop<'a> for SpaceInsideRangeLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(operator) = node.loc_operator() else {
            return;
        };
        let before = node
            .node(0)
            .map(|begin| cx.range(begin.end_pos(), operator.begin_pos()));
        let after = node
            .node(1)
            .map(|end| cx.range(operator.end_pos(), end.begin_pos()));
        let is_space = |space: &Range<'a>| !space.is_empty() && space.source().is_blank();
        let (before, after) = (before.filter(is_space), after.filter(is_space));
        if before.is_none() && after.is_none_or(|space| space.source().starts_with('\n')) {
            return;
        }
        cx.add(node, "Space inside range literal.", |fix| {
            for space in [before, after].into_iter().flatten() {
                fix.remove(space);
            }
        });
    }
}
