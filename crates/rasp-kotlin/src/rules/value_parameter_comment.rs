use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{COMMENTS, KDOC, KindSet, VALUE_PARAMETER};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct ValueParameterCommentRule;

impl Rule for ValueParameterCommentRule {
    fn kinds(&self) -> KindSet {
        COMMENTS
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let kind = tree.kind(node);
        if COMMENTS.contains(kind)
            && tree.is_kind(tree.parent(node), VALUE_PARAMETER)
            && (kind != KDOC || tree.prev(node).is_some())
        {
            emitter.report(
                tree.start(node),
                "A comment inside or on same line after a 'value_parameter' is not allowed. It may be placed on a separate line above.",
            );
        }
        Ok(())
    }
}
