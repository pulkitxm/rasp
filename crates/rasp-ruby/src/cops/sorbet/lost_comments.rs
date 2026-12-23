use crate::ast::Node;
use crate::cop::Cx;
use crate::rewriter::Ranged;

pub(super) fn has_comment_inside<'a>(cx: &Cx<'a>, at: impl Ranged<'a>) -> bool {
    let range = at.as_range();
    let places = range.begin_pos()..range.end_pos();
    let comments = cx.comments_in_lines(range.line(), range.last_line());
    let mut begins = comments.iter().map(|comment| comment.range.begin_pos());
    begins.any(|begin| places.contains(&begin))
}

pub(super) fn keeps_comments<'a>(cx: &Cx<'a>, whole: Node<'a>, kept: Node<'a>) -> bool {
    !has_comment_inside(cx, cx.range(whole.begin_pos(), kept.begin_pos()))
        && !has_comment_inside(cx, cx.range(kept.end_pos(), whole.end_pos()))
}
