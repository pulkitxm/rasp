use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::condition_corrector::{correct_negative_condition, negated_condition};
use crate::cops::shared::safe_assignment::is_empty_condition;
use crate::kind::Kind;

fn is_single_negative(node: Node<'_>) -> bool {
    let is_negation = |n: Node<'_>| n.is(Kind::Send) && n.child_count() == 2 && n.is_method("!");
    is_negation(node) && !node.receiver().is_some_and(is_negation)
}

#[must_use]
pub fn is_accepted_form(cx: &Cx<'_>, node: Node<'_>) -> bool {
    match cx.style() {
        "prefix" => node.is_modifier_form(),
        "postfix" => !node.is_modifier_form(),
        _ => false,
    }
}

pub fn check_negative_conditional<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if node.condition().is_none_or(is_empty_condition) {
        return;
    }
    let Some(condition) = negated_condition(node) else {
        cx.abort();
        return;
    };
    if !is_single_negative(condition) || (node.is(Kind::If) && node.has_else()) {
        return;
    }
    let message = format!(
        "Favor `{}` over `{}` for negative conditions.",
        node.inverse_keyword(),
        node.keyword()
    );
    cx.add(node, message, |fix| {
        correct_negative_condition(cx, fix, node);
    });
}
