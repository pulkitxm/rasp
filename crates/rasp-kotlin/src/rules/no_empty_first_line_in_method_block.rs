use super::no_blank_line_before_rbrace::without_blank_lines;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{CLASS_BODY, FUN, KindSet, LBRACE, WHITE_SPACE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoEmptyFirstLineInMethodBlockRule;

impl Rule for NoEmptyFirstLineInMethodBlockRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != WHITE_SPACE {
            return Ok(());
        }
        if let Some(text) = without_blank_lines(tree, node)
            && tree.is_kind(tree.prev_leaf(node), LBRACE)
            && !tree.is_kind(tree.parent(node), CLASS_BODY)
            && tree.is_part_of(node, FUN)
            && emitter.emit(
                tree.start(node) + 1,
                "First line in a method block should not be empty",
            )
        {
            tree.replace_text_with(node, &text);
        }
        Ok(())
    }
}
