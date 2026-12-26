use std::collections::HashMap;

use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{ANDAND, BINARY_EXPRESSION, Kind, KindSet, OPERATION_REFERENCE, OROR};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct MixedConditionOperatorsRule {
    chains: HashMap<Node, Chain>,
}

#[derive(Clone, Copy)]
struct Chain {
    root: Node,
    and: bool,
    or: bool,
}

fn logical_operator(tree: &Tree, expression: Node) -> Option<Kind> {
    tree.find_child(expression, OPERATION_REFERENCE)
        .and_then(|reference| tree.first(reference))
        .map(|operator| tree.kind(operator))
        .filter(|kind| matches!(*kind, ANDAND | OROR))
}

impl Rule for MixedConditionOperatorsRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[BINARY_EXPRESSION])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != BINARY_EXPRESSION {
            return Ok(());
        }
        if let Some(reference) = tree.find_child(node, OPERATION_REFERENCE) {
            tree.first(reference).or_crash()?;
        }
        let above = tree
            .parent(node)
            .and_then(|parent| self.chains.get(&parent).copied())
            .unwrap_or(Chain {
                root: node,
                and: false,
                or: false,
            });
        let operator = logical_operator(tree, node);
        let (and, or) = (operator == Some(ANDAND), operator == Some(OROR));
        _ = self.chains.insert(
            node,
            Chain {
                root: above.root,
                and: above.and || and,
                or: above.or || or,
            },
        );
        if (and && above.or) || (or && above.and) {
            emitter.report(
                tree.start(above.root),
                "A condition with mixed usage of '&&' and '||' is hard to read. Use parenthesis to clarify the (sub)condition.",
            );
        }
        Ok(())
    }
}
