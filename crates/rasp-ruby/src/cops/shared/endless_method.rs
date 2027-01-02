use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::RubyStr;
use crate::util::spaces;

#[must_use]
pub fn receiver_text<'a>(node: Node<'a>) -> &'a str {
    node.loc_keyword()
        .zip(node.loc_name())
        .filter(|_| node.is(Kind::Defs))
        .map_or("", |(keyword, name)| {
            keyword.end().with_end(name.begin_pos()).source().lstrip()
        })
}

#[must_use]
pub fn ambiguous_operation(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node.parent()?;
    let operands: &[usize] = match parent.kind() {
        Kind::If => &[1, 2],
        Kind::And | Kind::Or => &[0],
        Kind::While | Kind::Until => &[1],
        _ => &[],
    };
    operands
        .iter()
        .any(|&index| parent.node(index).is_some_and(Node::is_any_def))
        .then_some(parent)
}

#[must_use]
pub fn is_ambiguous_enclosing_operation(operation: Node<'_>) -> bool {
    operation.kind().is_operator_keyword() || operation.is_modifier_form()
}

fn has_a_comment_between<'a>(cx: &Cx<'a>, node: Node<'a>, parts: &[Option<Node<'a>>]) -> bool {
    let parts: Vec<_> = parts.iter().flatten().map(|part| part.range()).collect();
    cx.comments_in_lines(node.first_line(), node.last_line())
        .iter()
        .filter(|comment| node.range().contains(comment.range))
        .any(|comment| !parts.iter().any(|part| part.contains(comment.range)))
}

pub fn correct_to_multiline<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let Some(body) = node.body() else {
        cx.abort();
        return;
    };
    let arguments = node.args_node().filter(|_| node.has_arguments());
    if has_a_comment_between(cx, node, &[arguments, Some(body)]) {
        return;
    }
    let arguments = arguments.map_or("", Node::source);
    fix.replace(
        node,
        format!(
            "def {}{}{arguments}\n{}{}\n{}end",
            receiver_text(node),
            node.method_name(),
            cx.indentation(node),
            body.source(),
            spaces(node.column())
        ),
    );
}
