use crate::alignment::correct;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{column_offset_between, signed};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Sclass, Kind::Class, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(AccessModifierIndentation),
    ..CopDef::new("Layout/AccessModifierIndentation")
};

struct AccessModifierIndentation;

impl<'a> Cop<'a> for AccessModifierIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let base = if node.is_any_block() {
            node.loc_end()
        } else {
            node.loc_keyword()
        };
        let (Some(base), Some(body)) = (base, node.body().filter(|body| body.is(Kind::Begin)))
        else {
            return;
        };
        let (expected, style) = if cx.is_style("outdent") {
            (0, "Outdent")
        } else {
            (signed(cx.indentation_width()), "Indent")
        };
        for modifier in body.child_nodes().filter(|n| n.is_bare_access_modifier()) {
            let delta = expected - column_offset_between(modifier.range(), base);
            if delta != 0 && modifier.first_line() != node.first_line() {
                let message = format!("{style} access modifiers like `{}`.", modifier.source());
                cx.add(modifier, message, |fix| correct(cx, fix, modifier, delta));
            }
        }
    }
}
