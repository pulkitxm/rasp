use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAroundArguments),
    ..CopDef::new("Layout/EmptyLinesAroundArguments")
};

struct EmptyLinesAroundArguments;

impl<'a> Cop<'a> for EmptyLinesAroundArguments {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_receiver_apart = node.receiver().is_some_and(|receiver| {
            Some(receiver.last_line()) != node.loc_selector().map(|s| s.line())
        });
        if node.is_single_line() || !node.has_arguments() || is_receiver_apart {
            return;
        }
        let starts = node.arguments().into_iter().map(|arg| arg.range().begin());
        for start in starts.chain(node.loc_end().map(|end| end.begin())) {
            let space = with_surrounding_space(start, Space::LEFT.all_whitespace());
            if space.last_line() - space.line() > 1 {
                let range = cx.src.line_range(space.last_line() - 1).adjust(0, 1);
                cx.add(range, "Empty line detected around arguments.", |fix| {
                    fix.remove(range);
                });
            }
        }
    }
}
