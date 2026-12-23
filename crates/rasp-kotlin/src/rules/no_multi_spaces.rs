use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{KDOC_MARKDOWN_LINK, KDOC_TAG, KindSet, WHITE_SPACE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoMultipleSpacesRule;

fn is_kdoc_tag_alignment(tree: &Tree, node: Node) -> bool {
    tree.is_kind(tree.prev(node), KDOC_MARKDOWN_LINK) && tree.is_kind(tree.parent(node), KDOC_TAG)
}

impl Rule for NoMultipleSpacesRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == WHITE_SPACE
            && tree.len(node) > 1
            && !tree.text_contains(node, '\n')
            && !is_kdoc_tag_alignment(tree, node)
            && emitter.emit(tree.start(node) + 1, "Unnecessary long whitespace")
        {
            tree.replace_text_with(node, " ");
        }
        Ok(())
    }
}
