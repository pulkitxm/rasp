use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::is_space;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Pair, Kind::Kwoptarg],
    autocorrect: true,
    make: |_| Box::new(SpaceAfterColon),
    ..CopDef::new("Layout/SpaceAfterColon")
};

struct SpaceAfterColon;

impl<'a> Cop<'a> for SpaceAfterColon {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let colon = if node.is(Kind::Kwoptarg) {
            node.loc_name().map(|name| name.end().resize(1))
        } else if node.is_colon() && !node.is_value_omission() {
            node.loc_operator()
        } else {
            None
        };
        if let Some(colon) = colon
            && !cx.src.char(colon.end_pos()).is_some_and(is_space)
        {
            cx.add(colon, "Space missing after colon.", |fix| {
                fix.insert_after(colon, " ");
            });
        }
    }
}
