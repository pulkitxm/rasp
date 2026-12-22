use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::variables::Variable;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(ShadowedArgument),
    ..CopDef::new("Lint/ShadowedArgument")
};

struct ShadowedArgument;

fn uses_variable(node: Node<'_>, name: &str) -> bool {
    node.each_node()
        .any(|n| n.is(Kind::Lvar) && n.sym(0) == Some(name))
}

fn is_conditional(assignment: Node<'_>, scope: Node<'_>) -> bool {
    assignment
        .ancestors()
        .take_while(|node| !node.same(scope))
        .any(|node| node.kind().is_conditional() || node.is_any(&[Kind::Block, Kind::Rescue]))
}

fn shadowing_assignment<'a>(argument: &Variable<'a>, scope: Node<'a>) -> Option<(Node<'a>, bool)> {
    let mut is_location_known = true;
    for assignment in &argument.assignments {
        let node = assignment.meta_assignment().unwrap_or(assignment.node);
        if node.kind().is_shorthand_asgn() || node.is_root() {
            is_location_known = false;
        } else if !uses_variable(node, argument.name) {
            if !is_conditional(node, scope) {
                return Some((assignment.node, is_location_known));
            }
            is_location_known = false;
        }
    }
    None
}

fn reference_position(node: Node<'_>) -> usize {
    node.parent()
        .filter(|parent| parent.is(Kind::Masgn))
        .unwrap_or(node)
        .begin_pos()
}

fn is_used_before<'a>(cx: &Cx<'a>, argument: &Variable<'a>, position: usize) -> bool {
    let ignores_implicit = cx.config.truthy("IgnoreImplicitReferences");
    argument.references.iter().any(|&reference| {
        let is_explicit = !reference.is_any(&[Kind::Zsuper, Kind::Send]);
        if !is_explicit && ignores_implicit {
            return true;
        }
        let is_of_assignment = || {
            argument
                .assignments
                .iter()
                .flat_map(|assignment| &assignment.references)
                .any(|node| node.range() == reference.range())
        };
        reference_position(reference) <= position && !(is_explicit && is_of_assignment())
    })
}

impl<'a> Cop<'a> for ShadowedArgument {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let variables = cx.variables();
        let scopes = variables.left.iter();
        for argument in scopes.flat_map(|&scope| variables.of_scope(scope)) {
            let is_argument =
                variables.is_method_argument(argument) || variables.is_block_argument(argument);
            if !is_argument || argument.is_explicit_block_local() || !argument.is_referenced() {
                continue;
            }
            let scope = variables.scopes[argument.scope].node;
            let Some((node, is_location_known)) = shadowing_assignment(argument, scope) else {
                continue;
            };
            if is_used_before(cx, argument, node.begin_pos()) {
                continue;
            }
            let at = if is_location_known {
                node
            } else {
                argument.declaration
            };
            let name = argument.name;
            cx.offense(
                at,
                format!("Argument `{name}` was shadowed by a local variable before it was used."),
            );
        }
    }
}
