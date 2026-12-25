use crate::ast::Node;
use crate::kind::Kind;

#[must_use]
pub fn is_in_pattern(node: Node<'_>) -> bool {
    let mut child = node;
    for ancestor in node.ancestors() {
        let pattern = match ancestor.kind() {
            Kind::InPattern => ancestor.node(0),
            Kind::MatchPattern | Kind::MatchPatternP => ancestor.node(1),
            Kind::ArrayPattern
            | Kind::ArrayPatternWithTail
            | Kind::Begin
            | Kind::ConstPattern
            | Kind::FindPattern
            | Kind::HashPattern
            | Kind::MatchAlt
            | Kind::MatchAs
            | Kind::Pair => {
                child = ancestor;
                continue;
            }
            _ => return false,
        };
        return pattern.is_some_and(|pattern| pattern.same(child));
    }
    false
}
