use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::KindSet;
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoBlankLineAtStartOfFileRule;

fn remove_white_space(tree: &mut Tree, leaf: Node, emitter: &mut Emitter) -> bool {
    if tree.is_white_space(leaf) {
        if emitter.emit(tree.start(leaf), "Unexpected whitespace at start of file") {
            tree.remove(leaf);
        }
        return true;
    }
    tree.is_empty(leaf)
}

impl Rule for NoBlankLineAtStartOfFileRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_root(node) {
            return Ok(());
        }
        emitter.stop();
        let first = tree.first_child_leaf_or_self(node);
        let mut next = tree.leaves(first).next();
        if !remove_white_space(tree, first, emitter) {
            return Ok(());
        }
        while let Some(leaf) = next {
            if !remove_white_space(tree, leaf, emitter) {
                break;
            }
            next = tree.leaves(leaf).next();
        }
        Ok(())
    }
}
