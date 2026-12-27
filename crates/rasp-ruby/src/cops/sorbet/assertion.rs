use super::lost_comments::keeps_comments;
use super::rbs_comment::{annotation_after, is_blank};
use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::reparse::is_correction_parsable;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::is_space;
use crate::util::spaces;

const ARGUMENT_LISTS: &[Kind] = &[
    Kind::Send,
    Kind::Csend,
    Kind::Super,
    Kind::Yield,
    Kind::Array,
    Kind::Pair,
];

pub(super) fn is_assigned(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        let value = parent.last_child().node();
        parent.is_assignment() && value.is_some_and(|value| value.same(node))
    })
}

pub(super) fn is_correcting(cx: &Cx<'_>) -> bool {
    cx.config.truthy("AutocorrectToRBS")
}

fn ends_its_statement(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let line = cx.src.line_range(node.last_line());
    let rest = cx.src.slice(node.end_pos(), line.end_pos());
    let rest = rest.trim_start_matches(is_blank);
    rest.is_empty() || rest.starts_with(['#', '\r', '\n'])
}

fn starts_its_line(statement: Node<'_>) -> bool {
    let line = statement.range().source_line();
    line.chars().take_while(|c| is_space(*c)).count() == statement.column()
}

pub(super) fn is_statement_correctable<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    statement: Node<'a>,
) -> bool {
    is_correcting(cx)
        && ends_its_statement(cx, node)
        && annotation_after(cx, node).is_none()
        && starts_its_line(statement)
}

pub(super) fn assignment_or_self(node: Node<'_>) -> Node<'_> {
    node.parent().filter(|_| is_assigned(node)).unwrap_or(node)
}

fn is_operand(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        let receiver = parent.receiver();
        receiver.is_some_and(|receiver| receiver.same(node))
            || parent.is_any(&[Kind::And, Kind::Or, Kind::Rescue, Kind::If]) && !is_branch(node)
    })
}

fn is_right_of_operator(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        let is_operator =
            parent.is_call() && parent.is_operator_method() && !parent.is_method_in(&["[]", "[]="]);
        is_operator || parent.is_any(&[Kind::Irange, Kind::Erange])
    })
}

fn is_branch(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        let condition = parent.condition();
        parent.is(Kind::If)
            && !parent.is_ternary()
            && condition.is_some_and(|condition| !condition.same(node))
    })
}

fn is_separable(node: Node<'_>, value: Node<'_>) -> bool {
    let is_open_hash = value.is(Kind::Hash) && value.loc_begin().is_none();
    let call = value.send_node().unwrap_or(value);
    let is_named = !call.is_operator_method() && !call.is_assignment_method();
    let is_command =
        is_named && call.is_dispatch() && call.has_arguments() && !call.is_parenthesized();
    let is_in_list = node
        .parent()
        .is_some_and(|parent| parent.is_any(ARGUMENT_LISTS));
    let is_open_block = value.is_any_block() && value.is_keywords();
    !is_open_hash
        && !value.is_any(&[Kind::Splat, Kind::BlockPass])
        && !is_operand(node)
        && !is_right_of_operator(node)
        && !(is_in_list && (is_command || is_open_block))
}

fn try_fix<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, change: impl Fn(&mut Corrector<'a>)) {
    if is_correction_parsable(cx, |corrector| change(corrector)) {
        change(fix);
    }
}

pub(super) fn replace_statement<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    value: Node<'a>,
    annotation: &str,
) {
    if is_separable(node, value) && keeps_comments(cx, node, value) {
        try_fix(cx, fix, |fix| {
            fix.replace(node, format!("{} #: {annotation}", value.source()));
        });
    }
}

pub(super) fn replace_assertion<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    value: Node<'a>,
    annotation: &str,
) {
    if is_statement_correctable(cx, node, assignment_or_self(node)) {
        replace_statement(cx, fix, node, value, annotation);
    } else if let Some(list) = argument_list(cx, node, value)
        && is_separable(node, value)
    {
        try_fix(cx, fix, |fix| {
            list.replace(cx, fix, node, value, annotation)
        });
    }
}

struct ArgumentList<'a> {
    call: Node<'a>,
    items: Vec<Node<'a>>,
    index: usize,
}

fn open_hash<'a>(entry: Node<'a>) -> Option<Node<'a>> {
    let is_open = |hash: &Node<'a>| hash.is(Kind::Hash) && hash.loc_begin().is_none();
    entry.parent().filter(is_open)
}

fn call_and_target<'a>(node: Node<'a>, value: Node<'a>) -> Option<(Node<'a>, Node<'a>)> {
    let parent = node.parent()?;
    let is_argument = |call: Node<'a>, argument: Node<'a>| {
        let mut arguments = call.arguments().into_iter();
        call.is_call() && arguments.any(|other| other.same(argument))
    };
    let (call, argument, target) = match parent.kind() {
        Kind::Splat => (parent.parent()?, parent, parent),
        Kind::Kwsplat if !(value.is(Kind::Hash) && value.loc_begin().is_none()) => {
            let hash = open_hash(parent)?;
            (hash.parent()?, hash, parent)
        }
        Kind::Pair if parent.value().is_some_and(|value| value.same(node)) => {
            let hash = open_hash(parent)?;
            (hash.parent()?, hash, parent)
        }
        _ => (parent, node, node),
    };
    is_argument(call, argument).then_some((call, target))
}

fn is_inside_single_line_block(node: Node<'_>) -> bool {
    node.ancestors()
        .any(|scope| scope.is_any(&[Kind::Block, Kind::Numblock]) && scope.is_single_line())
}

fn argument_list<'a>(cx: &Cx<'a>, node: Node<'a>, value: Node<'a>) -> Option<ArgumentList<'a>> {
    if !is_correcting(cx) || node.is_multiline() || is_inside_single_line_block(node) {
        return None;
    }
    let (call, target) = call_and_target(node, value)?;
    let is_same_assertion = |other: &Node<'a>| {
        let is_library = |receiver: Node<'a>| receiver.const_name().as_deref() == Some("T");
        other.is(Kind::Send)
            && other.is_method(node.method_name())
            && other.receiver().is_some_and(is_library)
    };
    if call.is_multiline()
        || call.loc_begin().is_none()
        || call.loc_end().is_none()
        || annotation_after(cx, node).is_some()
        || call.each_node().any(Node::is_heredoc)
        || call.each_node().filter(is_same_assertion).count() != 1
    {
        return None;
    }
    let mut items = Vec::new();
    for argument in call.arguments() {
        if argument.is(Kind::Hash) && argument.loc_begin().is_none() {
            items.extend(argument.child_nodes());
        } else {
            items.push(argument);
        }
    }
    let index = items.iter().position(|item| item.same(target))?;
    Some(ArgumentList { call, items, index })
}

impl<'a> ArgumentList<'a> {
    fn replace(
        &self,
        cx: &Cx<'a>,
        fix: &mut Corrector<'a>,
        node: Node<'a>,
        value: Node<'a>,
        annotation: &str,
    ) {
        let line = self.call.range().source_line();
        let outer = &line[..line.len() - line.trim_start_matches(is_blank).len()];
        let inner = format!("{outer}{}", spaces(cx.indentation_width()));
        let is_splat = self.items[self.index].is_any(&[Kind::Splat, Kind::Kwsplat]);
        let is_last = self.index + 1 == self.items.len();
        let value = value.source();
        let replacement = if is_splat {
            let nested = format!("{inner}{}", spaces(cx.indentation_width()));
            format!("(\n{nested}{value} #: {annotation}\n{inner})")
        } else if is_last {
            format!("{value} #: {annotation}")
        } else {
            format!("{value}, #: {annotation}")
        };
        fix.replace(node, replacement);
        if let Some(begin) = self.call.loc_begin() {
            let gap = cx.range(begin.end_pos(), self.items[0].begin_pos());
            fix.replace(gap, format!("\n{inner}"));
        }
        for (index, pair) in self.items.windows(2).enumerate() {
            let separator = if index == self.index && !is_splat {
                ""
            } else {
                ","
            };
            let gap = cx.range(pair[0].end_pos(), pair[1].begin_pos());
            fix.replace(gap, format!("{separator}\n{inner}"));
        }
        if let (Some(end), Some(last)) = (self.call.loc_end(), self.items.last()) {
            let gap = cx.range(last.end_pos(), end.begin_pos());
            fix.replace(gap, format!("\n{outer}"));
        }
    }
}
