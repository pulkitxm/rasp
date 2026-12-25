use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingAroundDotRule;

impl Rule for SpacingAroundDotRule {
    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_leaf_element(node) || tree.leaf_text(node) != "." || !tree.is_code(node) {
            return Ok(());
        }
        if let Some(space) = tree.prev_leaf(node)
            && tree.is_white_space_without_newline(space)
            && emitter.emit(tree.start(space), "Unexpected spacing before '.'")
        {
            tree.remove(space);
        }
        if let Some(space) = tree.next_leaf(node)
            && tree.is_white_space(space)
            && emitter.emit(tree.start(space), "Unexpected spacing after '.'")
        {
            tree.remove(space);
        }
        Ok(())
    }
}
