use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{KindSet, THEN};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct ThenSpacingRule;

impl Rule for ThenSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[THEN])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != THEN {
            return Ok(());
        }
        if !tree.is_white_space(tree.prev(node))
            && emitter.emit(
                tree.start(node),
                "Expected a whitespace before 'then' block",
            )
            && let Some(leaf) = tree.prev_leaf(node)
        {
            tree.upsert_white_space_after(leaf, " ");
        }
        if let Some(next) = tree.next(node)
            && !tree.is_white_space(next)
        {
            let last = tree.last_child_leaf_or_self(node);
            if emitter.emit(tree.end(last), "Expected a whitespace after 'then' block") {
                tree.upsert_white_space_after(last, " ");
            }
        }
        Ok(())
    }
}
