use crate::ast::Node;
use crate::cop::Cx;
use crate::source::is_space;

#[must_use]
pub fn is_preceded_by<'a>(node: Node<'a>, column: usize, text: &str) -> bool {
    let range = node.range();
    let start = range.src.line_start(range.line());
    let end = (start + column).min(range.src.line_end(range.line()));
    range
        .src
        .slice(start, end)
        .trim_end_matches(is_space)
        .ends_with(text)
}

#[must_use]
pub fn is_final_element_ignored(cx: &Cx<'_>) -> bool {
    cx.config.truthy("AllowMultilineFinalElement")
}

pub fn check_children<'a>(cx: &Cx<'a>, node: Node<'a>, children: &[Node<'a>], message: &str) {
    let last_line = if is_final_element_ignored(cx) {
        Node::first_line
    } else {
        Node::last_line
    };
    let Some(&first) = children.iter().min_by_key(|child| child.first_line()) else {
        return;
    };
    let line = node.first_line();
    if first.first_line() == line
        && children.iter().map(|&child| last_line(child)).max() != Some(line)
    {
        cx.add(first, message, |fix| fix.insert_before(first, "\n"));
    }
}

pub fn check_method<'a>(cx: &Cx<'a>, node: Node<'a>, children: &[Node<'a>], message: &str) {
    if children
        .first()
        .is_some_and(|first| is_preceded_by(node, first.column(), "("))
    {
        check_children(cx, node, children, message);
    }
}
