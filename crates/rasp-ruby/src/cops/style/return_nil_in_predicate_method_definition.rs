use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |cx| {
        Box::new(ReturnNilInPredicateMethodDefinition(AllowedPatterns::new(
            cx,
        )))
    },
    ..CopDef::new("Style/ReturnNilInPredicateMethodDefinition")
};

struct ReturnNilInPredicateMethodDefinition(AllowedPatterns);

fn is_returning_nil(node: Node<'_>) -> bool {
    match node.child_count() {
        0 => true,
        1 => node.node(0).is_some_and(|value| value.is(Kind::Nil)),
        _ => false,
    }
}

fn is_operand(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        (parent.kind().is_operator_keyword() && parent.is_logical_operator())
            || (parent.is(Kind::If) && parent.is_ternary())
    })
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>, replacement: &str) {
    let message = "Return `false` instead of `nil` in predicate methods.";
    cx.add(node, message, |fix| fix.replace(node, replacement));
}

fn check_implicit_values<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let last = if node.is(Kind::Begin) {
        node.last_child().node()
    } else {
        Some(node)
    };
    match last.map(|last| (last, last.kind())) {
        Some((last, Kind::If)) => {
            for branch in [last.if_branch(), last.else_branch()].into_iter().flatten() {
                check_implicit_values(cx, branch);
            }
        }
        Some((last, Kind::Nil)) => check(cx, last, "false"),
        _ => {}
    }
}

impl<'a> Cop<'a> for ReturnNilInPredicateMethodDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = node.method_name();
        if !node.is_predicate_method()
            || is_allowed_method(cx.config, name)
            || self.0.matches(cx, name)
        {
            return;
        }
        let Some(body) = node.body() else {
            return;
        };
        for returned in body.descendants_of(&[Kind::Return]) {
            if is_returning_nil(returned) {
                let replacement = if is_operand(returned) {
                    "(return false)"
                } else {
                    "return false"
                };
                check(cx, returned, replacement);
            }
        }
        check_implicit_values(cx, body);
    }
}
