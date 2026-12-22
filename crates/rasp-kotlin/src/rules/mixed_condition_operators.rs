use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{ANDAND, BINARY_EXPRESSION, Kind, OPERATION_REFERENCE, OROR};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct MixedConditionOperatorsRule;

fn logical_operator(tree: &Tree, expression: Node) -> Option<Kind> {
    tree.find_child(expression, OPERATION_REFERENCE)
        .and_then(|reference| tree.first(reference))
        .map(|operator| tree.kind(operator))
        .filter(|kind| matches!(*kind, ANDAND | OROR))
}

fn is_mixed(tree: &Tree, expression: Node) -> bool {
    let Some(operator) = logical_operator(tree, expression) else {
        return false;
    };
    tree.parents(expression)
        .take_while(|parent| tree.kind(*parent) == BINARY_EXPRESSION)
        .any(|parent| logical_operator(tree, parent).is_some_and(|other| other != operator))
}

impl Rule for MixedConditionOperatorsRule {
    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != BINARY_EXPRESSION {
            return Ok(());
        }
        if let Some(reference) = tree.find_child(node, OPERATION_REFERENCE) {
            tree.first(reference).or_crash()?;
        }
        if !is_mixed(tree, node) {
            return Ok(());
        }
        let root = tree.parents(node).find(|parent| {
            tree.kind(*parent) == BINARY_EXPRESSION
                && !tree.is_kind(tree.parent(*parent), BINARY_EXPRESSION)
        });
        if let Some(root) = root {
            emitter.report(
                tree.start(root),
                "A condition with mixed usage of '&&' and '||' is hard to read. Use parenthesis to clarify the (sub)condition.",
            );
        }
        Ok(())
    }
}
