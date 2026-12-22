use crate::ast::Node;
use crate::cop::Cx;
use crate::source::Range;

#[must_use]
pub fn range_with_comments<'a>(cx: &Cx<'a>, node: Node<'a>) -> Range<'a> {
    cx.comments_of(node)
        .iter()
        .fold(node.range(), |range, comment| range.join(comment.range))
}
