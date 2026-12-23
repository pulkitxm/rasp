use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::cops::shared::endless_method_body_help::is_command_call;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;

pub(super) struct Preference<'a> {
    pub(super) method: &'static str,
    pub(super) replaced: Range<'a>,
    pub(super) arguments: String,
    pub(super) message: Option<Node<'a>>,
    pub(super) is_equivalent: bool,
}

impl<'a> Preference<'a> {
    pub(super) fn report(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        self.report_with(node, cx, |fix| fix.replace(self.replaced, &self.arguments))
    }

    pub(super) fn report_with(
        &self,
        node: Node<'a>,
        cx: &Cx<'a>,
        change_arguments: impl FnOnce(&mut Corrector<'a>),
    ) -> Option<()> {
        let call = format!("{}({})", self.method, self.all_arguments());
        self.report_call(node, cx, &call, change_arguments)
    }

    pub(super) fn all_arguments(&self) -> String {
        match self.message {
            Some(message) => format!("{}, {}", self.arguments, message.source()),
            None => self.arguments.clone(),
        }
    }

    pub(super) fn report_call(
        &self,
        node: Node<'a>,
        cx: &Cx<'a>,
        call: &str,
        change_arguments: impl FnOnce(&mut Corrector<'a>),
    ) -> Option<()> {
        let selector = node.loc_selector()?;
        cx.add(node, format!("Prefer using `{call}`."), |fix| {
            if self.is_equivalent
                && is_replaceable(node, self.replaced, &self.arguments)
                && !loses_comment(cx, self.replaced, None)
            {
                fix.replace(selector, self.method);
                change_arguments(fix);
            }
        });
        Some(())
    }
}

pub(super) fn is_replaceable(node: Node<'_>, replaced: Range<'_>, arguments: &str) -> bool {
    node.receiver().is_none_or(|own| own.is(Kind::Self_))
        && (node.is_parenthesized() || is_readable_without_parentheses(arguments))
        && !holds_heredoc_text(node, replaced)
}

fn ends_with_block(text: &str) -> bool {
    let is_part_of_word = |char: char| char.is_alphanumeric() || char == '_';
    text.strip_suffix("end")
        .is_some_and(|rest| !rest.ends_with(is_part_of_word))
}

fn is_readable_without_parentheses(text: &str) -> bool {
    if ends_with_block(text) {
        return false;
    }
    let mut chars = text.chars();
    let (first, second) = (chars.next(), chars.next());
    let is_before_space = second.is_none_or(char::is_whitespace);
    match first {
        Some('{') => false,
        Some('/' | '%') => !is_before_space && second != Some('='),
        Some('+' | '-' | '*' | '&' | ':' | '?') => !is_before_space,
        Some('.') => second != Some('.'),
        _ => true,
    }
}

pub(super) fn holds_heredoc_text(node: Node<'_>, range: Range<'_>) -> bool {
    range.source().contains("<<")
        && node.each_node().any(|child| {
            child
                .loc(LocKey::HeredocEnd)
                .is_some_and(|end| range.contains(end))
        })
}

pub(super) fn is_single_value(argument: Node<'_>) -> bool {
    let end = argument.end_pos();
    !argument.is_any(&[Kind::Splat, Kind::BlockPass])
        && !argument
            .each_node()
            .any(|node| node.end_pos() == end && is_command_call(node))
}

pub(super) fn is_movable(argument: Node<'_>, message: Option<Node<'_>>) -> bool {
    is_single_value(argument) && !(message.is_some() && is_bare_hash(argument))
}

pub(super) fn loses_comment(cx: &Cx<'_>, replaced: Range<'_>, kept: Option<Range<'_>>) -> bool {
    let (first, last) = (replaced.line(), replaced.last_line());
    first < last
        && cx
            .comments_in_lines(first, last - 1)
            .into_iter()
            .any(|comment| !kept.is_some_and(|kept| kept.contains(comment.range)))
}

pub(super) fn are_swappable(first: Node<'_>, second: Node<'_>) -> bool {
    let runs_code = |node: Node<'_>| {
        node.each_node().any(|inner| {
            inner.is_dispatch()
                || inner.is_any(&[Kind::Yield, Kind::Super, Kind::Zsuper, Kind::Xstr])
        })
    };
    !(runs_code(first) && runs_code(second))
}

pub(super) fn is_bare_hash(argument: Node<'_>) -> bool {
    argument.is(Kind::Hash) && !argument.is_braces()
}

pub(super) fn message_argument(node: Node<'_>) -> Option<Node<'_>> {
    let first = node.first_argument()?;
    node.last_argument().filter(|last| *last != first)
}

pub(super) fn receiver_source(call: Node<'_>) -> &str {
    call.receiver().map_or("self", Node::source)
}

pub(super) fn first_two_arguments(node: Node<'_>) -> Option<Range<'_>> {
    match node.arguments()[..] {
        [first, second, ..] => Some(first.range().join(second.range())),
        _ => None,
    }
}
