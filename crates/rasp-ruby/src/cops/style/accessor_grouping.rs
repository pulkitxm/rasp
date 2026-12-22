use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::visibility_help::node_visibility;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::{Space, is_comment_line, spaces, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Sclass, Kind::Class],
    autocorrect: true,
    make: |_| Box::new(AccessorGrouping),
    ..CopDef::new("Style/AccessorGrouping")
};

struct AccessorGrouping;

fn is_attribute_accessor(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.receiver().is_none()
        && node.has_arguments()
        && node.is_method_in(&["attr_reader", "attr_writer", "attr_accessor", "attr"])
}

fn calls_in_body(class: Node<'_>) -> Vec<Node<'_>> {
    match class.body() {
        Some(body) if body.is(Kind::Send) => vec![body],
        Some(body) if !body.is(Kind::Def) => {
            body.child_nodes().filter(|n| n.is(Kind::Send)).collect()
        }
        _ => Vec::new(),
    }
}

fn has_comment_before(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let line = match node.first_line() {
        1 => cx.line_count(),
        line => line - 1,
    };
    is_comment_line(cx.line(line))
}

fn previous_call(node: Node<'_>) -> Option<Node<'_>> {
    let previous = node.left_sibling().node()?;
    if previous.is(Kind::Block) {
        previous.child_nodes().find(|n| n.is(Kind::Send))
    } else {
        Some(previous).filter(|n| n.is(Kind::Send))
    }
}

fn is_groupable(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let Some(previous) = previous_call(node) else {
        return true;
    };
    let has_type = cx
        .comment_at_line(previous.first_line())
        .is_some_and(|comment| comment.text().starts_with("#:"));
    !has_type
        && (is_attribute_accessor(previous)
            || previous.is_access_modifier()
            || node.first_line() > previous.last_line() + 1)
}

fn is_groupable_sibling(cx: &Cx<'_>, node: Node<'_>, sibling: Node<'_>) -> bool {
    is_attribute_accessor(sibling)
        && sibling.method_name() == node.method_name()
        && node_visibility(sibling) == node_visibility(node)
        && is_groupable(cx, sibling)
        && !has_comment_before(cx, sibling)
}

fn groupable_siblings<'a>(cx: &Cx<'a>, node: Node<'a>) -> Vec<Node<'a>> {
    node.parent().map_or_else(Vec::new, |parent| {
        parent
            .child_nodes()
            .filter(|sibling| is_groupable_sibling(cx, node, *sibling))
            .collect()
    })
}

fn is_grouped_later<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let following: Vec<_> = node
        .right_siblings()
        .into_iter()
        .filter_map(Child::node)
        .collect();
    following.iter().any(|n| n.is(Kind::Casgn))
        && following.iter().any(|n| is_groupable_sibling(cx, node, *n))
}

fn grouped(node: Node<'_>, accessors: &[Node<'_>]) -> String {
    let mut names = Vec::new();
    for argument in accessors.iter().flat_map(|accessor| accessor.arguments()) {
        if !names.contains(&argument.source()) {
            names.push(argument.source());
        }
    }
    format!("{} {}", node.method_name(), names.join(", "))
}

fn separated<'a>(cx: &Cx<'a>, node: Node<'a>) -> String {
    let first = node.first_argument();
    let indent = spaces(node.column());
    let mut lines = Vec::new();
    for argument in node.arguments() {
        let comments = cx.comments_of(argument);
        let accessor = format!("{} {}", node.method_name(), argument.source());
        let texts = comments.iter().map(|comment| comment.text().to_owned());
        for line in texts.chain([accessor]) {
            lines.push(if Some(argument) == first {
                line
            } else {
                format!("{indent}{line}")
            });
        }
    }
    lines.join("\n")
}

fn with_trailing_argument_comment<'a>(cx: &Cx<'a>, node: Node<'a>) -> Range<'a> {
    let range = node.range();
    node.arguments()
        .into_iter()
        .filter_map(|argument| cx.comments_of(argument).last().copied())
        .find(|comment| comment.range.begin_pos() >= range.end_pos())
        .map_or(range, |comment| range.join(comment.range))
}

fn group<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, accessors: &[Node<'a>]) {
    let is_leader = accessors
        .first()
        .is_some_and(|first| first.same(node) || is_grouped_later(cx, *first));
    if is_leader && !is_grouped_later(cx, node) {
        fix.replace(node, grouped(node, accessors));
    } else {
        fix.remove(with_surrounding_space(node, Space::LEFT));
    }
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if has_comment_before(cx, node) || !is_groupable(cx, node) {
        return;
    }
    let name = node.method_name();
    if cx.is_style("grouped") {
        let accessors = groupable_siblings(cx, node);
        if accessors.len() > 1 {
            let message = format!("Group together all `{name}` attributes.");
            cx.add(node, message, |fix| group(cx, fix, node, &accessors));
        }
    } else if node.arguments().len() > 1 {
        let message = format!("Use one attribute per `{name}`.");
        cx.add(node, message, |fix| {
            fix.replace(
                with_trailing_argument_comment(cx, node),
                separated(cx, node),
            );
        });
    }
}

impl<'a> Cop<'a> for AccessorGrouping {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for call in calls_in_body(node) {
            if is_attribute_accessor(call) {
                check(cx, call);
            }
        }
    }
}
