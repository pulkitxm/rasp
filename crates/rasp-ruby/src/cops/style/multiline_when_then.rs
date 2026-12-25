use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::When],
    autocorrect: true,
    make: |_| Box::new(MultilineWhenThen),
    ..CopDef::new("Style/MultilineWhenThen")
};

struct MultilineWhenThen;

fn is_then_required(node: Node<'_>) -> bool {
    let conditions = node.conditions();
    let (Some(first), Some(last)) = (conditions.first(), conditions.last()) else {
        return true;
    };
    first.first_line() != last.last_line()
        || last.each_node().any(|range| {
            range.kind().is_range() && range.node(1).is_none() && range.end_pos() == last.end_pos()
        })
        || node
            .body()
            .is_some_and(|body| body.first_line() == node.first_line())
}

impl<'a> Cop<'a> for MultilineWhenThen {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(then) = node.loc_begin()
            && node.is_then()
            && !is_then_required(node)
        {
            cx.add(
                then,
                "Do not use `then` for multiline `when` statement.",
                |fix| {
                    fix.remove(with_surrounding_space(then, Space::LEFT.no_newlines()));
                },
            );
        }
    }
}
