use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(ShadowingOuterLocalVariable),
    ..CopDef::new("Lint/ShadowingOuterLocalVariable")
};

struct ShadowingOuterLocalVariable;

fn is_ractor_block(node: Node<'_>) -> bool {
    node.is(Kind::Block)
        && node.send_node().is_some_and(|send| {
            send.is(Kind::Send)
                && send.is_method("new")
                && send
                    .receiver()
                    .is_some_and(|receiver| receiver.is_global_const("Ractor"))
        })
}

fn is_in_other_pattern_branch(scope: Node<'_>, outer: Node<'_>) -> bool {
    let inner = scope.ancestor_of(&[Kind::InPattern]);
    let outer = outer.ancestor_of(&[Kind::InPattern]);
    inner
        .zip(outer)
        .is_some_and(|(inner, outer)| inner != outer && inner.parent() == outer.parent())
}

fn enclosing_conditional(node: Node<'_>) -> Option<Node<'_>> {
    node.ancestors().find(|n| n.kind().is_conditional())
}

fn is_in_other_branch(scope: Node<'_>, outer: Node<'_>) -> bool {
    if is_in_other_pattern_branch(scope, outer) {
        return true;
    }
    let Some(node) = scope.parent().and_then(|parent| {
        if parent.is(Kind::When) {
            parent.parent()
        } else {
            Some(parent)
        }
    }) else {
        return false;
    };
    if !node.kind().is_conditional() && enclosing_conditional(node).is_none() {
        return false;
    }
    enclosing_conditional(outer).is_some_and(|conditional| {
        node == conditional || (conditional.is(Kind::If) && conditional.else_branch() == Some(node))
    })
}

impl<'a> Cop<'a> for ShadowingOuterLocalVariable {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let variables = cx.variables();
        for variable in &variables.all {
            let Some(outer) = variable.shadowed.map(|index| &variables.all[index]) else {
                continue;
            };
            let scope = variables.scopes[variable.scope].node;
            if variable.should_be_unused()
                || is_ractor_block(scope)
                || scope.ancestors().any(|node| node == outer.declaration)
                || is_in_other_branch(scope, outer.declaration)
            {
                continue;
            }
            let name = variable.name;
            cx.offense(
                variable.declaration,
                format!("Shadowing outer local variable - `{name}`."),
            );
        }
    }
}
