use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Return],
    autocorrect: true,
    make: |_| Box::new(ReturnNil),
    ..CopDef::new("Style/ReturnNil")
};

struct ReturnNil;

fn is_defining_method(call: Node<'_>) -> bool {
    call.is(Kind::Send)
        && call.child_count() == 3
        && call.is_method_in(&["define_method", "define_singleton_method"])
}

fn is_leaving_iterator(node: Node<'_>) -> bool {
    for ancestor in node.ancestors() {
        if ancestor.is_any_def() {
            return false;
        }
        let Some(call) = ancestor.send_node().filter(|_| ancestor.is(Kind::Block)) else {
            continue;
        };
        if ancestor.is_lambda() || is_defining_method(call) {
            return false;
        }
        if !ancestor.arguments().is_empty() && call.is(Kind::Send) && call.receiver().is_some() {
            return true;
        }
    }
    false
}

fn is_nested(node: Node<'_>) -> bool {
    node.ancestors()
        .any(|ancestor| ancestor.is_any_block() || ancestor.is_any_def())
}

fn is_operand(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        (parent.kind().is_operator_keyword() && parent.is_logical_operator())
            || (parent.is(Kind::If) && parent.is_ternary())
    })
}

impl<'a> Cop<'a> for ReturnNil {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (is_wrong, message, corrected) = if cx.is_style("return") {
            let is_nil = node.child_count() == 1 && node.node(0).is_some_and(|n| n.is(Kind::Nil));
            (is_nil, "Use `return` instead of `return nil`.", "return")
        } else {
            let is_wrong = cx.is_style("return_nil") && node.child_count() == 0 && is_nested(node);
            let corrected = if is_operand(node) {
                "(return nil)"
            } else {
                "return nil"
            };
            (is_wrong, "Use `return nil` instead of `return`.", corrected)
        };
        if is_wrong && !is_leaving_iterator(node) {
            cx.add(node, message, |fix| fix.replace(node, corrected));
        }
    }
}
