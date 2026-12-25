use super::nil_comparison::is_assertion;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Send, Kind::Def],
    methods: &["!=", "nil?", "!"],
    autocorrect: true,
    make: |_| Box::new(NonNilCheck),
    ..CopDef::new("Style/NonNilCheck")
};

struct NonNilCheck;

fn is_nil_check(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.child_count() == 2 && node.is_method("nil?")
}

fn is_not_equal_to_nil(node: Node<'_>) -> bool {
    node.is_method("!=")
        && node.child_count() == 3
        && node.first_argument().is_some_and(|arg| arg.is(Kind::Nil))
}

fn is_negated_nil_check(node: Node<'_>) -> bool {
    node.is_method("!") && node.child_count() == 2 && node.receiver().is_some_and(is_nil_check)
}

fn is_unless_nil_check(node: Node<'_>) -> bool {
    is_nil_check(node)
        && node.parent().is_some_and(|parent| {
            parent.is_unless() && parent.condition().is_some_and(is_nil_check)
        })
}

fn is_operator_expression(node: Node<'_>) -> bool {
    node.kind().is_operator_keyword()
        || (node.is(Kind::Send) && node.is_operator_method())
        || node.is_ternary()
        || node.kind().is_range()
        || node.is_any(&[Kind::Iflipflop, Kind::Eflipflop])
        || node.is_assignment()
}

fn negated_nil_check(receiver: Node<'_>) -> String {
    if is_operator_expression(receiver) {
        format!("!({}).nil?", receiver.source())
    } else {
        format!("!{}.nil?", receiver.source())
    }
}

fn is_removing_heredoc<'a>(cx: &Cx<'a>, node: Node<'a>, receiver: Node<'a>) -> bool {
    let kept = receiver.range();
    node.is_multiline()
        && cx.tokens_within(node).iter().any(|token| {
            let range = token.range(cx.src);
            token.is("tSTRING_END") && (range == kept || !kept.contains(range))
        })
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, replacement: Option<String>) {
    let subject = if node.is_method("!") {
        node.receiver().and_then(Node::receiver)
    } else {
        node.receiver()
    };
    if subject.is_some_and(|subject| is_removing_heredoc(cx, node, subject)) {
        return;
    }
    if node.is_method("nil?")
        && let Some(keyword) = node.parent().and_then(Node::loc_keyword)
    {
        fix.replace(keyword, "if");
    }
    let source = subject.map_or("self", Node::source);
    fix.replace(node, replacement.as_deref().unwrap_or(source));
}

fn ignore_predicate_result<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some(body) = node.body().filter(|_| node.is_predicate_method()) else {
        return;
    };
    let result = if body.is(Kind::Begin) {
        body.last_child().node()
    } else {
        Some(body)
    };
    if let Some(result) = result {
        cx.ignore_node(result);
    }
}

impl<'a> Cop<'a> for NonNilCheck {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_any_def() {
            ignore_predicate_result(cx, node);
            return;
        }
        let is_comparison = is_not_equal_to_nil(node);
        let is_semantic = cx.config.truthy("IncludeSemanticChanges");
        let is_checked = is_comparison
            || (is_semantic && (is_negated_nil_check(node) || is_unless_nil_check(node)));
        if !is_checked || cx.is_ignored_node(node) {
            return;
        }
        let nil_comparison = "Style/NilComparison";
        if !is_semantic
            && cx.all.cop_enabled(nil_comparison)
            && cx.all.for_cop(nil_comparison).str("EnforcedStyle") == Some("comparison")
        {
            return;
        }
        let replacement = node
            .receiver()
            .filter(|_| is_comparison && !is_semantic)
            .map(negated_nil_check);
        let message = replacement.as_ref().map_or_else(
            || "Explicit non-nil checks are usually redundant.".to_owned(),
            |prefer| format!("Prefer `{prefer}` over `{}`.", node.source()),
        );
        cx.add(node, message, |fix| {
            if !(cx.keeps_code() && is_assertion(node)) {
                correct(cx, fix, node, replacement);
            }
        });
    }
}
