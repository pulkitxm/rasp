use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{KindSet, QUEST};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NullableTypeSpacingRule;

impl Rule for NullableTypeSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[QUEST])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == QUEST
            && let Some(space) = tree.prev_leaf(node)
            && tree.is_white_space(space)
            && emitter.emit(tree.start(space), "Unexpected whitespace")
        {
            tree.remove(space);
        }
        Ok(())
    }
}
