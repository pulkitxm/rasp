use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::util::signed;

#[must_use]
pub fn find_end_line(node: Node<'_>) -> usize {
    let end_line = |node: Node<'_>| node.loc_end().map(|end| end.line());
    let found = if node.is(Kind::If) && !node.is_modifier_form() {
        if let Some(else_range) = node.loc_else() {
            Some(else_range.line())
        } else if node.is_ternary() {
            node.else_branch().map(Node::first_line)
        } else if node.is_elsif() {
            node.ancestors().find(|n| n.is_if()).and_then(end_line)
        } else {
            node.parent()
                .filter(|parent| node.is_if() && parent.is_parenthesized())
                .and_then(end_line)
        }
    } else if node.is_any_block() {
        end_line(node)
    } else if let Some(next) = node.right_sibling().node().filter(|n| n.expr().is_some()) {
        Some(next.first_line())
    } else {
        node.parent()
            .map(|parent| end_line(parent).unwrap_or_else(|| parent.first_line()))
    };
    found.unwrap_or_else(|| node.last_line())
}

#[must_use]
pub fn contains_comments<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    (node.first_line()..find_end_line(node)).any(|line| cx.is_line_with_comment(line))
}

#[must_use]
pub fn comments_contain_disables<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let first = signed(node.first_line());
    let last = signed(find_end_line(node)) - 1;
    cx.comment_config
        .ranges
        .get(cx.def.name)
        .into_iter()
        .flatten()
        .any(|disabled| {
            first <= last
                && ((disabled.first <= first && last <= disabled.last)
                    || (first <= disabled.first && disabled.last <= last))
        })
}

#[must_use]
pub fn is_allowed_by_comments<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    cx.config.truthy("AllowComments")
        && contains_comments(cx, node)
        && !comments_contain_disables(cx, node)
}
