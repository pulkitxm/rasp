use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::kind::Kind;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    make: |_| Box::new(NestedParenthesizedCalls),
    ..CopDef::new("Style/NestedParenthesizedCalls")
};

struct NestedParenthesizedCalls;

fn is_allowed_omission(cx: &Cx<'_>, outer: Node<'_>, nested: Node<'_>) -> bool {
    !nested.has_arguments()
        || nested.is_parenthesized()
        || nested.is_setter_method()
        || nested.is_operator_method()
        || (outer.arguments().len() == 1
            && nested.arguments().len() == 1
            && is_allowed_method(cx.config, nested.method_name()))
}

impl<'a> Cop<'a> for NestedParenthesizedCalls {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_parenthesized() {
            return;
        }
        for nested in node.child_nodes().filter(|child| child.is_call()) {
            let Some((first, last)) = nested.first_argument().zip(nested.last_argument()) else {
                continue;
            };
            if is_allowed_omission(cx, node, nested) {
                continue;
            }
            let message = format!(
                "Add parentheses to nested method call `{}`.",
                nested.source()
            );
            cx.add(nested, message, |fix| {
                let space = Space::LEFT.all_whitespace().with_continuations();
                fix.replace(with_surrounding_space(first.range().begin(), space), "(");
                fix.insert_after(last, ")");
            });
        }
    }
}
