use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["raise", "fail"],
    autocorrect: true,
    make: |_| Box::new(RedundantException),
    ..CopDef::new("Style/RedundantException")
};

struct RedundantException;

fn is_runtime_error(node: Node<'_>) -> bool {
    node.is_global_const("RuntimeError")
}

fn has_comment_or_heredoc(cx: &Cx<'_>, range: Range<'_>) -> bool {
    range.line() != range.last_line()
        && cx
            .tokens_within(cx.range(range.begin_pos(), range.end_pos()))
            .iter()
            .any(|token| {
                (token.is_comment() || token.is("tSTRING_END"))
                    && range.contains(token.range(cx.src))
            })
}

fn is_parenthesizing_required(message: Node<'_>) -> bool {
    if message.is_call() {
        !message.is_method("[]")
            && (message.is_operator_method()
                || (message.has_arguments() && !message.is_parenthesized()))
    } else {
        !(message.is_basic_literal()
            || message.kind().is_variable()
            || message.is_any(&[Kind::Const, Kind::Self_, Kind::Begin, Kind::Array]))
    }
}

fn message_source(message: Node<'_>) -> String {
    let source = message.source();
    if message.is_any_str() {
        source.to_owned()
    } else if is_parenthesizing_required(message) {
        format!("({source}).to_s")
    } else {
        format!("{source}.to_s")
    }
}

fn check_exploded<'a>(cx: &Cx<'a>, node: Node<'a>, exception: Node<'a>, message: Node<'a>) {
    let text = "Redundant `RuntimeError` argument can be removed.";
    cx.add(node, text, |fix| {
        let prefix = exception.range().join(message.range().begin());
        if !has_comment_or_heredoc(cx, prefix) {
            fix.remove(prefix);
            fix.replace(message, message_source(message));
        }
    });
}

fn check_compact<'a>(cx: &Cx<'a>, node: Node<'a>, new_call: Node<'a>, message: Node<'a>) {
    let text = "Redundant `RuntimeError.new` call can be replaced with just the message.";
    cx.add(node, text, |fix| {
        let (call, argument) = (new_call.range(), message.range());
        if !has_comment_or_heredoc(cx, call.with_end(argument.begin_pos()))
            && !has_comment_or_heredoc(cx, call.with_begin(argument.end_pos()))
        {
            fix.replace(new_call, message_source(message));
        }
    });
}

impl<'a> Cop<'a> for RedundantException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_some() {
            return;
        }
        match *node.arguments() {
            [exception, message] if is_runtime_error(exception) && !message.is(Kind::Nil) => {
                check_exploded(cx, node, exception, message);
            }
            [new_call]
                if new_call.is(Kind::Send)
                    && new_call.is_method("new")
                    && new_call.receiver().is_some_and(is_runtime_error) =>
            {
                if let [message] = *new_call.arguments()
                    && !message.is(Kind::Nil)
                {
                    check_compact(cx, node, new_call, message);
                }
            }
            _ => {}
        }
    }
}
