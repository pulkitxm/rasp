use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{COLON, FUN, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct FunctionReturnTypeSpacingRule {
    max_line_length: usize,
}

fn length_until_newline(tree: &Tree, leaves: impl Iterator<Item = Node>) -> usize {
    leaves
        .take_while(|leaf| !tree.is_white_space_with_newline(*leaf))
        .map(|leaf| tree.len(leaf))
        .sum()
}

fn remove_space_before_colon(tree: &mut Tree, colon: Node, emitter: &mut Emitter) {
    if let Some(space) = tree.prev_leaf(colon)
        && tree.is_white_space(space)
        && emitter.emit(tree.start(space), "Unexpected whitespace")
    {
        tree.remove(space);
    }
}

impl FunctionReturnTypeSpacingRule {
    fn fix_space_after_colon(&self, tree: &mut Tree, colon: Node, emitter: &mut Emitter) {
        let space = tree
            .next_leaf(colon)
            .filter(|leaf| tree.is_white_space(*leaf));
        if space.is_some_and(|space| tree.leaf_text(space) == " ") {
            return;
        }
        let before = length_until_newline(tree, tree.leaves_before(colon));
        let after = space.map_or(0, |space| length_until_newline(tree, tree.leaves(space)));
        if before + tree.len(colon) + 1 + after <= self.max_line_length
            && emitter.emit(
                tree.start(colon),
                "Single space expected between colon and return type",
            )
        {
            tree.upsert_white_space_after(colon, " ");
        }
    }
}

impl Rule for FunctionReturnTypeSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.max_line_length = config.max_line_length();
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == FUN
            && let Some(colon) = tree.find_child(node, COLON)
        {
            remove_space_before_colon(tree, colon, emitter);
            self.fix_space_after_colon(tree, colon, emitter);
        }
        Ok(())
    }
}
