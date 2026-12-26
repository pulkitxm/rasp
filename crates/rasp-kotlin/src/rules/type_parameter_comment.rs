use super::type_argument_comment::{Place, misplaced_comment};
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{BLOCK_COMMENT, EOL_COMMENT, KindSet, TYPE_PARAMETER, TYPE_PARAMETER_LIST};
use crate::tree::{Node, Tree};

const INSIDE_ELEMENT: &str = "A (block or EOL) comment inside or on same line after a 'type_parameter' is not allowed. It may be placed on a separate line above.";
const INSIDE_LIST: &str =
    "A comment in a 'value_argument_list' is only allowed when placed on a separate line";

#[derive(Default)]
pub struct TypeParameterCommentRule;

impl Rule for TypeParameterCommentRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[EOL_COMMENT, BLOCK_COMMENT])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        match misplaced_comment(tree, node, TYPE_PARAMETER, TYPE_PARAMETER_LIST) {
            Some(Place::Element) => emitter.report(tree.start(node), INSIDE_ELEMENT),
            Some(Place::List) => emitter.report(tree.start(node), INSIDE_LIST),
            None => {}
        }
        Ok(())
    }
}
