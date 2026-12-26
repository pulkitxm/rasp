use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{BLOCK_COMMENT, EOL_COMMENT, Kind, KindSet, TYPE_ARGUMENT_LIST, TYPE_PROJECTION};
use crate::tree::{Node, Tree};

const INSIDE_ELEMENT: &str = "A (block or EOL) comment inside or on same line after a 'type_projection' is not allowed. It may be placed on a separate line above.";
const INSIDE_LIST: &str =
    "A comment in a 'type_argument_list' is only allowed when placed on a separate line";

#[derive(Default)]
pub struct TypeArgumentCommentRule;

pub(super) enum Place {
    Element,
    List,
}

pub(super) fn misplaced_comment(
    tree: &Tree,
    node: Node,
    element: Kind,
    list: Kind,
) -> Option<Place> {
    if !matches!(tree.kind(node), EOL_COMMENT | BLOCK_COMMENT) {
        return None;
    }
    let parent = tree.kind(tree.parent(node)?);
    if parent == element {
        Some(Place::Element)
    } else if parent == list && !tree.is_white_space_with_newline(tree.prev_leaf(node)) {
        Some(Place::List)
    } else {
        None
    }
}

impl Rule for TypeArgumentCommentRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[EOL_COMMENT, BLOCK_COMMENT])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        match misplaced_comment(tree, node, TYPE_PROJECTION, TYPE_ARGUMENT_LIST) {
            Some(Place::Element) => emitter.report(tree.start(node), INSIDE_ELEMENT),
            Some(Place::List) => emitter.report(tree.start(node), INSIDE_LIST),
            None => {}
        }
        Ok(())
    }
}
