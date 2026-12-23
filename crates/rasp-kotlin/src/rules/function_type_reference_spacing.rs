use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{FUN, KindSet, NULLABLE_TYPE, TYPE_REFERENCE, VALUE_PARAMETER_LIST};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct FunctionTypeReferenceSpacingRule;

fn receiver_type(tree: &Tree, function: Node) -> Option<Node> {
    tree.find_child_in(function, &[TYPE_REFERENCE, VALUE_PARAMETER_LIST])
        .filter(|child| tree.kind(*child) == TYPE_REFERENCE)
}

fn remove_spaces_before_parameters(tree: &mut Tree, start: Option<Node>, emitter: &mut Emitter) {
    let mut current = start;
    while let Some(node) = current.filter(|node| tree.kind(*node) != VALUE_PARAMETER_LIST) {
        current = tree.next(node);
        if tree.is_white_space(node)
            && !tree.is_empty(node)
            && emitter.emit(tree.start(node), "Unexpected whitespace")
        {
            tree.remove(node);
        }
    }
}

impl Rule for FunctionTypeReferenceSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != FUN {
            return Ok(());
        }
        let Some(receiver) = receiver_type(tree, node) else {
            return Ok(());
        };
        let inner = tree.first(receiver).or_crash()?;
        if tree.kind(inner) == NULLABLE_TYPE {
            let first = tree.first(inner);
            remove_spaces_before_parameters(tree, first, emitter);
        }
        remove_spaces_before_parameters(tree, Some(receiver), emitter);
        Ok(())
    }
}
