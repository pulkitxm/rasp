use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/SoleNestedConditional",
    ],
    make: |_| Box::new(IfUnlessModifierOfIfUnless),
    ..CopDef::new("Style/IfUnlessModifierOfIfUnless")
};

struct IfUnlessModifierOfIfUnless;

impl<'a> Cop<'a> for IfUnlessModifierOfIfUnless {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(body), Some(condition), Some(keyword)) =
            (node.body(), node.condition(), node.loc_keyword())
        else {
            return;
        };
        if !node.is_modifier_form() || !body.is(Kind::If) {
            return;
        }
        let name = node.keyword();
        let message = format!("Avoid modifier `{name}` after another conditional.");
        cx.add(keyword, message, |fix| {
            fix.wrap(body, format!("{name} {}\n", condition.source()), "\nend");
            fix.remove(body.range().end().join(condition.range().end()));
        });
    }
}
