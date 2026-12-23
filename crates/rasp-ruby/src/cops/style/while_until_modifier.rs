use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::local_names::can_reorder;
use crate::cops::shared::statement_modifier::{is_single_line_as_modifier, to_modifier_form};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::While, Kind::Until],
    autocorrect: true,
    make: |_| Box::new(WhileUntilModifier),
    ..CopDef::new("Style/WhileUntilModifier")
};

struct WhileUntilModifier;

impl<'a> Cop<'a> for WhileUntilModifier {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_statement = |body: Node<'a>| body.kind().is_conditional() || body.is(Kind::Kwbegin);
        if node.body().is_some_and(is_statement) || !is_single_line_as_modifier(cx, node) {
            return;
        }
        let keyword = node.keyword();
        if let Some(range) = node.loc_keyword() {
            let message =
                format!("Favor modifier `{keyword}` usage when having a single-line body.");
            cx.add(range, message, |fix| {
                if !cx.keeps_code() || can_reorder(node, node.condition(), node.body()) {
                    fix.replace(node, to_modifier_form(cx, node));
                }
            });
        }
    }
}
