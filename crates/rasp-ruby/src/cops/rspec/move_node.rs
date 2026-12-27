use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::rspec::final_end::final_end;
use crate::cops::rspec::place::ends_statement_line;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::by_whole_lines;

fn first_comment_line<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<usize> {
    cx.comments_of(node).first().map(|comment| comment.line())
}

#[must_use]
pub fn range_with_comment<'a>(cx: &Cx<'a>, node: Node<'a>) -> Range<'a> {
    let line = first_comment_line(cx, node).unwrap_or_else(|| node.first_line());
    let end = by_whole_lines(final_end(node), false).end_pos();
    cx.range(cx.src.line_start(line), end)
}

fn is_movable<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let starts_after_code =
        first_comment_line(cx, node).is_some_and(|line| !cx.is_comment_only_line(line));
    node.range().begins_its_line()
        && ends_statement_line(node)
        && (!starts_after_code || first_comment_line(cx, node) == Some(node.last_line()))
}

fn remove_lines<'a>(fix: &mut Corrector<'a>, range: Range<'a>) {
    fix.remove(by_whole_lines(range, true));
}

pub fn move_before<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, target: Node<'a>) {
    if !is_movable(cx, node) || !target.range().begins_its_line() {
        return;
    }
    let range = range_with_comment(cx, node);
    let position = cx.src.line_range(target.first_line());
    fix.insert_before(position, format!("{}\n", range.source()));
    remove_lines(fix, range);
}

pub fn move_after<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, target: Node<'a>) {
    if !is_movable(cx, node) || !ends_statement_line(target) {
        return;
    }
    let range = range_with_comment(cx, node);
    let position = by_whole_lines(final_end(target), false);
    fix.insert_after(position, format!("\n{}", range.source()));
    remove_lines(fix, range);
}
