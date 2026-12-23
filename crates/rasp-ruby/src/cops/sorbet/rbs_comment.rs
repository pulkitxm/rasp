use super::signature::outermost_call;
use crate::ast::Node;
use crate::cop::Cx;
use crate::file::Comment;
use crate::kind::Kind;

crate::regexes! {
    ANNOTATION = r"\A#\s*@";
}

fn comments_above<'a>(cx: &Cx<'a>, node: Node<'a>) -> Vec<Comment<'a>> {
    let line = node.first_line();
    let mut comments = cx.comments_of(node);
    comments.retain(|comment| comment.line() < line);
    comments.sort_by_key(|comment| comment.line());
    let mut expected = line;
    let mut first = comments.len();
    while first > 0 && comments[first - 1].line() + 1 == expected {
        first -= 1;
        expected = comments[first].line();
    }
    comments.split_off(first)
}

pub(super) fn annotations_before<'a>(cx: &Cx<'a>, node: Node<'a>) -> Vec<Comment<'a>> {
    let mut comments = comments_above(cx, outermost_call(node));
    comments.retain(|comment| ANNOTATION.is_match(comment.text()));
    comments
}

pub(super) fn signatures_before<'a>(cx: &Cx<'a>, node: Node<'a>) -> Vec<Vec<Comment<'a>>> {
    let mut signatures: Vec<Vec<Comment<'a>>> = Vec::new();
    for comment in comments_above(cx, outermost_call(node)) {
        if comment.text().starts_with("#:") {
            signatures.push(vec![comment]);
        } else if let Some(signature) = signatures.last_mut()
            && comment.text().starts_with("#|")
        {
            signature.push(comment);
        }
    }
    signatures
}

pub(super) fn annotation_after<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<(Comment<'a>, &'a str)> {
    let end = node.end_pos();
    let line = node.last_line();
    let comments = cx.comments_in_lines(line, line);
    let comment = comments.into_iter().find(|comment| {
        let begin = comment.range.begin_pos();
        begin >= end && cx.src.slice(end, begin).chars().all(is_blank)
    })?;
    let annotation = comment.text().strip_prefix("#:")?.trim();
    (!annotation.is_empty()).then_some((comment, annotation))
}

pub(crate) fn is_absurd<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    cx.all.has_extension("rubocop-sorbet")
        && annotation_after(cx, node).is_some_and(|(_, annotation)| annotation == "absurd")
}

pub(super) const fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

pub(super) fn is_attribute(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.receiver().is_none()
        && node.is_method_in(&["attr_reader", "attr_writer", "attr_accessor"])
}
