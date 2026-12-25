use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{EQ, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoLineBreakBeforeAssignmentRule;

fn insert_space_before(tree: &mut Tree, anchor: Node) {
    let space = tree.new_white_space(" ");
    tree.insert_before(anchor, space);
}

fn move_assignment(tree: &mut Tree, assignment: Node) -> Flow {
    let anchor = tree
        .siblings_before(assignment)
        .take_while(|sibling| !tree.is_code(*sibling))
        .last()
        .or_crash()?;
    if !tree.is_white_space(tree.prev(anchor)) {
        insert_space_before(tree, anchor);
    }
    let moved = tree.new_leaf(EQ, "=");
    tree.insert_before(anchor, moved);
    if !tree.is_white_space(anchor) {
        insert_space_before(tree, anchor);
    }
    if let Some(space) = tree
        .next(assignment)
        .filter(|next| tree.is_white_space(*next))
    {
        tree.remove(space);
    }
    tree.remove(assignment);
    Ok(())
}

impl Rule for NoLineBreakBeforeAssignmentRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[EQ])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == EQ
            && let Some(space) = tree.prev(node)
            && tree.is_white_space_with_newline(space)
            && emitter.emit(
                tree.start(space),
                "Line break before assignment is not allowed",
            )
        {
            move_assignment(tree, node)?;
        }
        Ok(())
    }
}
