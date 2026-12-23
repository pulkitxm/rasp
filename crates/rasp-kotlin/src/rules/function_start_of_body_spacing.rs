use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{BLOCK, EQ, FUN, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct FunctionStartOfBodySpacingRule;

fn fix_space_before_assignment(tree: &mut Tree, assignment: Node, emitter: &mut Emitter) {
    let space = tree
        .prev_leaf(assignment)
        .filter(|leaf| tree.is_white_space(*leaf));
    let fix = match space {
        None => emitter.emit(
            tree.start(assignment),
            "Expected a single white space before assignment of expression body",
        ),
        Some(space) => {
            tree.leaf_text(space) != " " && emitter.emit(tree.start(space), "Unexpected whitespace")
        }
    };
    if fix {
        tree.upsert_white_space_before(assignment, " ");
    }
}

fn fix_space_after_assignment(tree: &mut Tree, assignment: Node, emitter: &mut Emitter) {
    let is_expected = tree.next_leaf(assignment).is_some_and(|leaf| {
        tree.is_white_space(leaf) && (tree.leaf_text(leaf) == " " || tree.text_contains(leaf, '\n'))
    });
    if !is_expected
        && emitter.emit(
            tree.start(assignment),
            "Expected a single white space between assignment and expression body on same line",
        )
    {
        tree.upsert_white_space_after(assignment, " ");
    }
}

fn fix_space_before_block(tree: &mut Tree, block: Node, emitter: &mut Emitter) -> Flow {
    let is_expected = tree
        .prev_leaf(block)
        .is_some_and(|leaf| tree.is_white_space(leaf) && tree.leaf_text(leaf) == " ");
    if !is_expected
        && emitter.emit(
            tree.start(block),
            "Expected a single white space before start of function body",
        )
    {
        let brace = tree.first(block).or_crash()?;
        if let Some(leaf) = tree.prev_leaf(brace) {
            tree.upsert_white_space_after(leaf, " ");
        }
    }
    Ok(())
}

impl Rule for FunctionStartOfBodySpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != FUN {
            return Ok(());
        }
        if let Some(assignment) = tree.find_child(node, EQ) {
            fix_space_before_assignment(tree, assignment, emitter);
            fix_space_after_assignment(tree, assignment, emitter);
        }
        if let Some(block) = tree.find_child(node, BLOCK) {
            fix_space_before_block(tree, block, emitter)?;
        }
        Ok(())
    }
}
