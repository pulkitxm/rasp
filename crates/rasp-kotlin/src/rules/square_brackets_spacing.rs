use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    COLLECTION_LITERAL_EXPRESSION, DESTRUCTURING_DECLARATION, KDOC_MARKDOWN_LINK, KindSet,
    LBRACKET, RBRACKET,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingAroundSquareBracketsRule;

fn allows_space_before(tree: &Tree, node: Node) -> bool {
    let parent = tree.parent(node);
    tree.is_kind(parent, KDOC_MARKDOWN_LINK)
        || (tree.kind(node) == LBRACKET
            && tree.is_any_kind(
                parent,
                &[COLLECTION_LITERAL_EXPRESSION, DESTRUCTURING_DECLARATION],
            ))
}

impl Rule for SpacingAroundSquareBracketsRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[LBRACKET, RBRACKET])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_any_kind(node, &[LBRACKET, RBRACKET]) {
            return Ok(());
        }
        let before = tree.prev_leaf(node).filter(|leaf| {
            tree.is_white_space_without_newline(*leaf) && !allows_space_before(tree, node)
        });
        let after = tree.next_leaf(node).filter(|leaf| {
            tree.kind(node) == LBRACKET && tree.is_white_space_without_newline(*leaf)
        });
        let (offset, position) = match (before, after) {
            (Some(_), Some(_)) => (tree.start(node), "around"),
            (Some(space), None) => (tree.start(space), "before"),
            (None, Some(_)) => (tree.start(node) + 1, "after"),
            (None, None) => return Ok(()),
        };
        let message = format!("Unexpected spacing {position} '{}'", tree.leaf_text(node));
        if emitter.emit(offset, message) {
            for space in [before, after].into_iter().flatten() {
                tree.remove(space);
            }
        }
        Ok(())
    }
}
