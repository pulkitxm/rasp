use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{COMMENTS, KindSet, VALUE_ARGUMENT};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct ValueArgumentCommentRule;

impl Rule for ValueArgumentCommentRule {
    fn kinds(&self) -> KindSet {
        COMMENTS
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if COMMENTS.contains(tree.kind(node)) && tree.is_kind(tree.parent(node), VALUE_ARGUMENT) {
            emitter.report(
                tree.start(node),
                "A (block or EOL) comment inside or on same line after a 'value_argument' is not allowed. It may be placed on a separate line above.",
            );
        }
        Ok(())
    }
}
