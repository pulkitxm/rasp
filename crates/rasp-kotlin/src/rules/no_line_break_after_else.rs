use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{ELSE_KEYWORD, IF_KEYWORD, KindSet, LBRACE, WHITE_SPACE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoLineBreakAfterElseRule;

impl Rule for NoLineBreakAfterElseRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.is_white_space_with_newline(node)
            && tree.is_kind(tree.prev_leaf(node), ELSE_KEYWORD)
            && tree.is_any_kind(tree.next_leaf(node), &[IF_KEYWORD, LBRACE])
            && emitter.emit(tree.start(node) + 1, "Unexpected line break after 'else'")
        {
            tree.replace_text_with(node, " ");
        }
        Ok(())
    }
}
