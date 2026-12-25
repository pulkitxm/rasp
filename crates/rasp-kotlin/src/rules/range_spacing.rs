use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{KindSet, RANGE, RANGE_UNTIL};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingAroundRangeOperatorRule;

impl Rule for SpacingAroundRangeOperatorRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[RANGE, RANGE_UNTIL])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let operator = match tree.kind(node) {
            RANGE => "..",
            RANGE_UNTIL => "..<",
            _ => return Ok(()),
        };
        let before = tree
            .prev_leaf(node)
            .filter(|leaf| tree.is_white_space(*leaf));
        let after = tree
            .next_leaf(node)
            .filter(|leaf| tree.is_white_space(*leaf));
        let (offset, position) = match (before, after) {
            (Some(_), Some(_)) => (tree.start(node), "around"),
            (Some(space), None) => (tree.start(space), "before"),
            (None, Some(space)) => (tree.start(space), "after"),
            (None, None) => return Ok(()),
        };
        let message = format!("Unexpected spacing {position} '{operator}'");
        if emitter.emit(offset, message) {
            for space in [before, after].into_iter().flatten() {
                tree.remove(space);
            }
        }
        Ok(())
    }
}
