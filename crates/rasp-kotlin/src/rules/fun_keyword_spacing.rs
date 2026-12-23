use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{FUN_KEYWORD, IDENTIFIER, KindSet, WHITE_SPACE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct FunKeywordSpacingRule;

impl Rule for FunKeywordSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[FUN_KEYWORD])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != FUN_KEYWORD {
            return Ok(());
        }
        let Some(leaf) = tree.next_leaf(node) else {
            return Ok(());
        };
        let kind = tree.kind(leaf);
        if kind == WHITE_SPACE
            && tree.leaf_text(leaf) != " "
            && emitter.emit(
                tree.start(leaf),
                "Single space expected after the fun keyword",
            )
        {
            tree.replace_text_with(leaf, " ");
        }
        if kind == IDENTIFIER
            && emitter.emit(
                tree.start(leaf),
                "Space expected between the fun keyword and backtick",
            )
        {
            let space = tree.new_white_space(" ");
            tree.insert_before(leaf, space);
        }
        Ok(())
    }
}
