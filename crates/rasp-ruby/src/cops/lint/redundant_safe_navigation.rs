use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::nil_methods::NIL_METHODS;
use crate::cops::shared::nil_receiver_checker::is_never_nil;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Or],
    autocorrect: true,
    make: |_| Box::new(RedundantSafeNavigation),
    ..CopDef::new("Lint/RedundantSafeNavigation")
};

struct RedundantSafeNavigation;

const MSG: &str = "Redundant safe navigation detected, use `.` instead.";
const MSG_LITERAL: &str = "Redundant safe navigation with default literal detected.";
const MSG_NON_NIL: &str = "Redundant safe navigation on non-nil receiver (detected by analyzing \
                           previous code/method invocations).";

crate::regexes! {
    SNAKE_CASE = r"\A[[:digit:][:upper:]_]+\z";
}

crate::patterns! {
    CONVERSION_WITH_DEFAULT = r#"
      {
        (or $(csend _ :to_h) (hash))
        (or (any_block $(csend _ :to_h) ...) (hash))
        (or $(csend _ :to_a) (array))
        (or $(csend _ :to_i) (int 0))
        (or $(csend _ :to_f) (float 0.0))
        (or $(csend _ :to_s) (str empty?))
      }"#;
}

fn is_existing_instance(receiver: Node<'_>) -> bool {
    (receiver.is(Kind::Const) && !SNAKE_CASE.is_match(receiver.short_name()))
        || receiver.is(Kind::Self_)
        || (receiver.is_literal() && !receiver.is(Kind::Nil))
}

fn is_conversion(receiver: Node<'_>) -> bool {
    let call = receiver.send_node().unwrap_or(receiver);
    call.is(Kind::Send) && call.is_method_in(&["to_s", "to_i", "to_f", "to_a", "to_h"])
}

fn is_checked(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    let kind = parent.kind();
    is_allowed_method(cx.config, node.method_name())
        && (((kind.is_conditional() || kind.is_post_condition_loop())
            && parent.condition() == Some(node))
            || kind.is_operator_keyword()
            || (parent.is(Kind::Send) && parent.is_negation_method()))
}

fn responds_to_nil_method(node: Node<'_>) -> bool {
    node.is_method("respond_to?")
        && node.child_count() == 3
        && node.node(2).is_some_and(|argument| {
            argument.is(Kind::Sym)
                && argument
                    .sym(0)
                    .is_some_and(|name| NIL_METHODS.contains(&name))
        })
}

fn check_call<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let (Some(dot), Some(receiver)) = (node.loc_dot(), node.receiver()) else {
        return;
    };
    if cx.config.truthy("InferNonNilReceiver")
        && is_never_nil(receiver, &cx.config.strings("AdditionalNilMethods"))
    {
        cx.add(dot, MSG_NON_NIL, |fix| fix.replace(dot, "."));
        return;
    }
    let is_redundant = is_existing_instance(receiver)
        || is_conversion(receiver)
        || (is_checked(cx, node) && !responds_to_nil_method(node));
    if is_redundant {
        cx.add(dot, MSG, |fix| fix.replace(dot, "."));
    }
}

fn check_default<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some(call) = CONVERSION_WITH_DEFAULT
        .captures(node)
        .and_then(|found| found.first()?.node())
    else {
        return;
    };
    let (Some(dot), Some(left)) = (call.loc_dot(), node.lhs()) else {
        return;
    };
    cx.add(dot.join(node.range().end()), MSG_LITERAL, |fix| {
        fix.replace(dot, ".");
        fix.remove(left.range().end().join(node.range().end()));
    });
}

impl<'a> Cop<'a> for RedundantSafeNavigation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Or) {
            check_default(cx, node);
        } else {
            check_call(cx, node);
        }
    }
}
