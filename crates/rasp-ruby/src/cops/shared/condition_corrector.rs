use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::rewriter::Corrector;

#[must_use]
pub fn negated_condition(node: Node<'_>) -> Option<Node<'_>> {
    let mut condition = node.condition()?;
    while condition.is(Kind::Begin) {
        condition = condition.last_child().node()?;
    }
    Some(condition)
}

pub fn correct_negative_condition<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let Some((condition, keyword)) = negated_condition(node).zip(node.loc_keyword()) else {
        cx.abort();
        return;
    };
    let Some(positive) = condition.node(0) else {
        cx.abort();
        return;
    };
    fix.replace(keyword, node.inverse_keyword());
    fix.replace(condition, positive.source());
}
