use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{COLON, FUN, KindSet, LBRACE, TYPE_REFERENCE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoUnitReturnRule;

fn is_followed_by_block(tree: &Tree, reference: Node) -> bool {
    tree.next_code_sibling(reference)
        .and_then(|next| tree.first(next))
        .is_some_and(|first| tree.kind(first) == LBRACE)
}

fn remove_return_type(tree: &mut Tree, function: Node, reference: Node) {
    if let Some(colon) = tree.find_child(function, COLON) {
        if let Some(space) = tree.next_leaf(reference)
            && tree.is_white_space(space)
            && tree.next_leaf(space) != Some(reference)
        {
            tree.remove(space);
        }
        tree.remove(colon);
    }
    if let Some(space) = tree.prev_leaf(reference)
        && tree.is_white_space(space)
        && !tree.is_kind(tree.prev_leaf(space), COLON)
    {
        tree.remove(space);
    }
    tree.remove(reference);
}

impl Rule for NoUnitReturnRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[TYPE_REFERENCE])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == TYPE_REFERENCE
            && let Some(function) = tree.parent(node)
            && tree.kind(function) == FUN
            && tree.text(node) == "Unit"
            && is_followed_by_block(tree, node)
            && emitter.emit(tree.start(node), "Unnecessary 'Unit' return type")
        {
            remove_return_type(tree, function, node);
        }
        Ok(())
    }
}
