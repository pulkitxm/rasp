use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["==", "===", "nil?"],
    autocorrect: true,
    make: |_| Box::new(NilComparison),
    ..CopDef::new("Style/NilComparison")
};

struct NilComparison;

fn is_plain_operator_send(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.is_operator_method() && !node.is_method_in(&["[]", "[]="])
}

fn is_operator_expression(node: Node<'_>) -> bool {
    is_plain_operator_send(node)
        || node.kind().is_operator_keyword()
        || node.is_ternary()
        || node.kind().is_range()
        || node.is_any(&[Kind::Iflipflop, Kind::Eflipflop])
        || node.is_assignment()
}

fn has_comment_before_dot<'a>(cx: &Cx<'a>, node: Node<'a>, receiver: Node<'a>) -> bool {
    node.loc_dot()
        .is_some_and(|dot| cx.contains_comment(receiver.range().end().join(dot)))
}

fn has_heredoc_after<'a>(cx: &Cx<'a>, node: Node<'a>, receiver: Node<'a>) -> bool {
    receiver.last_line() != node.last_line()
        && cx
            .tokens_within(cx.range(receiver.end_pos(), node.end_pos()))
            .iter()
            .any(|token| token.is("tSTRING_END"))
}

fn is_expected(node: Node<'_>, prefers_comparison: bool) -> bool {
    if prefers_comparison {
        node.is_method("nil?") && !node.has_arguments()
    } else {
        node.is_method_in(&["==", "==="])
            && node.child_count() == 3
            && node.first_argument().is_some_and(|arg| arg.is(Kind::Nil))
    }
}

pub(super) fn is_assertion(node: Node<'_>) -> bool {
    node.is_method_in(&["==", "===", "!="])
        && node.receiver().is_some_and(|receiver| {
            receiver.is_method_in(&["should", "should_not", "be"]) && !receiver.has_arguments()
        })
}

fn to_comparison<'a>(fix: &mut Corrector<'a>, node: Node<'a>, receiver: Node<'a>) {
    fix.replace(receiver.range().end().with_end(node.end_pos()), " == nil");
    let needs_parentheses = node.parent().is_some_and(|parent| {
        is_operator_expression(parent)
            || (parent.is_call() && parent.receiver().is_some_and(|r| r.same(node)))
    });
    if needs_parentheses {
        fix.wrap(node, "(", ")");
    }
}

fn to_predicate<'a>(fix: &mut Corrector<'a>, node: Node<'a>, receiver: Node<'a>) {
    if is_operator_expression(receiver) {
        fix.replace(node, format!("({}).nil?", receiver.source()));
    } else {
        fix.replace(receiver.range().end().with_end(node.end_pos()), ".nil?");
    }
}

impl<'a> Cop<'a> for NilComparison {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((receiver, selector)) = node.receiver().zip(node.loc_selector()) else {
            return;
        };
        let prefers_comparison = cx.is_style("comparison");
        if !is_expected(node, prefers_comparison)
            || (prefers_comparison && has_comment_before_dot(cx, node, receiver))
        {
            return;
        }
        let message = if prefers_comparison {
            "Prefer the use of the `==` comparison."
        } else {
            "Prefer the use of the `nil?` predicate."
        };
        cx.add(selector, message, |fix| {
            if has_heredoc_after(cx, node, receiver) || (cx.keeps_code() && is_assertion(node)) {
                return;
            }
            if prefers_comparison {
                to_comparison(fix, node, receiver);
            } else {
                to_predicate(fix, node, receiver);
            }
        });
    }
}
