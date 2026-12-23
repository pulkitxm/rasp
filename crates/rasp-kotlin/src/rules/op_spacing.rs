use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    ANDAND, ARROW, DIV, DIVEQ, ELVIS, EQ, EQEQ, EQEQEQ, EXCLEQ, EXCLEQEQEQ, GT, GTEQ, IDENTIFIER,
    IMPORT_DIRECTIVE, KindSet, LT, LTEQ, MINUS, MINUSEQ, MUL, MULTEQ, OPERATION_REFERENCE, OROR,
    PERC, PERCEQ, PLUS, PLUSEQ, PREFIX_EXPRESSION,
};
use crate::tree::{Node, Tree};

const OPERATORS: KindSet = KindSet::new(&[
    ANDAND, ARROW, DIV, DIVEQ, ELVIS, EQ, EQEQ, EQEQEQ, EXCLEQ, EXCLEQEQEQ, GT, GTEQ, LT, LTEQ,
    MINUS, MINUSEQ, MUL, MULTEQ, OROR, PERC, PERCEQ, PLUS, PLUSEQ,
]);

#[derive(Default)]
pub struct SpacingAroundOperatorsRule;

fn is_operation(tree: &Tree, node: Node) -> bool {
    tree.is_kind(tree.parent(node), OPERATION_REFERENCE)
}

fn is_operator(tree: &Tree, node: Node) -> bool {
    let kind = tree.kind(node);
    match kind {
        LT | GT | MUL | IDENTIFIER => is_operation(tree, node),
        _ => OPERATORS.contains(kind),
    }
}

fn is_unary(tree: &Tree, node: Node) -> bool {
    tree.parent(node)
        .filter(|operation| tree.kind(*operation) == OPERATION_REFERENCE)
        .is_some_and(|operation| tree.is_kind(tree.parent(operation), PREFIX_EXPRESSION))
}

impl Rule for SpacingAroundOperatorsRule {
    fn kinds(&self) -> KindSet {
        OPERATORS.or(KindSet::new(&[IDENTIFIER]))
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !is_operator(tree, node) || is_unary(tree, node) {
            return Ok(());
        }
        let before = tree.is_white_space(tree.prev_leaf(node));
        let after = tree.is_white_space(tree.next_leaf(node));
        if before && after || (!is_operation(tree, node) && tree.is_part_of(node, IMPORT_DIRECTIVE))
        {
            return Ok(());
        }
        let (offset, position) = match (before, after) {
            (false, false) => (tree.start(node), "around"),
            (false, true) => (tree.start(node), "before"),
            (true, _) => (tree.end(node), "after"),
        };
        let message = format!("Missing spacing {position} '{}'", tree.leaf_text(node));
        if emitter.emit(offset, message) {
            if !before {
                tree.upsert_white_space_before(node, " ");
            }
            if !after {
                tree.upsert_white_space_after(node, " ");
            }
        }
        Ok(())
    }
}
