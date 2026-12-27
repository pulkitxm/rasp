use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANNOTATION, ANNOTATION_ENTRY, BLOCK, CLASS, COLON, EQ, FUN, KindSet, OBJECT_DECLARATION,
    PROPERTY, SECONDARY_CONSTRUCTOR, TYPE_CONSTRAINT, TYPE_PARAMETER_LIST,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingAroundColonRule;

fn requires_space_before(tree: &Tree, colon: Node) -> bool {
    let Some(parent) = tree.parent(colon) else {
        return false;
    };
    tree.is_any_kind(
        parent,
        &[
            CLASS,
            OBJECT_DECLARATION,
            SECONDARY_CONSTRUCTOR,
            TYPE_CONSTRAINT,
        ],
    ) || tree.is_kind(tree.parent(parent), TYPE_PARAMETER_LIST)
}

fn forbids_space_after(tree: &Tree, colon: Node) -> bool {
    tree.is_any_kind(tree.parent(colon), &[ANNOTATION, ANNOTATION_ENTRY])
}

fn previous_non_code_siblings(tree: &Tree, colon: Node) -> Vec<Node> {
    let mut siblings: Vec<Node> = tree
        .siblings_before(colon)
        .take_while(|sibling| !tree.is_code(*sibling))
        .collect();
    siblings.reverse();
    siblings
}

fn move_non_code_before(tree: &mut Tree, colon: Node, parent: Node, anchor: Option<Node>) {
    for sibling in previous_non_code_siblings(tree, colon) {
        tree.add_child(parent, sibling, anchor);
    }
    if let Some(anchor) = anchor.filter(|anchor| tree.is_white_space(*anchor)) {
        tree.remove(anchor);
    }
}

fn move_into_block(tree: &mut Tree, colon: Node, block: Node) -> Flow {
    let anchor = tree.first(block).and_then(|brace| tree.next(brace));
    let mut siblings = previous_non_code_siblings(tree, colon);
    let first = siblings.first().copied().or_crash()?;
    if tree.is_white_space(first) {
        tree.remove(first);
    }
    let last = siblings.last().copied().or_crash()?;
    if tree.is_white_space_with_newline(last) {
        tree.remove(last);
        siblings.pop();
    }
    for sibling in siblings {
        tree.add_child(block, sibling, anchor);
    }
    Ok(())
}

fn move_newline_in_declaration(tree: &mut Tree, colon: Node, parent: Node) -> Flow {
    let assignment = tree
        .siblings(colon)
        .find(|sibling| tree.kind(*sibling) == EQ);
    if let Some(anchor) = assignment.and_then(|assignment| tree.next(assignment)) {
        move_non_code_before(tree, colon, parent, Some(anchor));
    }
    let block = tree
        .siblings(colon)
        .find(|sibling| tree.kind(*sibling) == BLOCK);
    block.map_or(Ok(()), |block| move_into_block(tree, colon, block))
}

fn remove_newline_before(tree: &mut Tree, colon: Node, emitter: &mut Emitter) -> Flow {
    let Some(space) = tree
        .prev_leaf(colon)
        .filter(|leaf| tree.is_white_space_with_newline(*leaf))
    else {
        return Ok(());
    };
    if !emitter.emit(tree.start(space), "Unexpected newline before ':'") {
        return Ok(());
    }
    let parent = tree.parent(colon).or_crash()?;
    if tree.is_any_kind(parent, &[PROPERTY, FUN]) {
        return move_newline_in_declaration(tree, colon, parent);
    }
    if tree
        .prev_leaf(space)
        .is_some_and(|leaf| tree.is_part_of_comment(leaf))
    {
        let anchor = tree.next(colon);
        move_non_code_before(tree, colon, parent, anchor);
        return Ok(());
    }
    let text = tree.leaf_text(space).to_owned();
    if requires_space_before(tree, colon) {
        tree.replace_text_with(space, " ");
    } else {
        tree.remove(space);
    }
    tree.upsert_white_space_after(colon, &text);
    Ok(())
}

fn remove_unexpected_spacing(tree: &mut Tree, colon: Node, emitter: &mut Emitter) {
    if let Some(space) = tree.prev(colon)
        && tree.is_white_space_without_newline(space)
        && !requires_space_before(tree, colon)
        && emitter.emit(tree.start(colon), "Unexpected spacing before ':'")
    {
        tree.remove(space);
    }
    if let Some(space) = tree.next(colon)
        && tree.is_white_space_without_newline(space)
        && forbids_space_after(tree, colon)
        && emitter.emit(tree.start(colon), "Unexpected spacing after ':'")
    {
        tree.remove(space);
    }
}

fn add_missing_spacing(tree: &mut Tree, colon: Node, emitter: &mut Emitter) {
    let missing_before =
        !tree.is_white_space(tree.prev(colon)) && requires_space_before(tree, colon);
    let missing_after = !tree.is_white_space(tree.next(colon)) && !forbids_space_after(tree, colon);
    let start = tree.start(colon);
    let fix = match (missing_before, missing_after) {
        (true, true) => emitter.emit(start, "Missing spacing around ':'"),
        (true, false) => emitter.emit(start, "Missing spacing before ':'"),
        (false, true) => emitter.emit(start + 1, "Missing spacing after ':'"),
        (false, false) => false,
    };
    if fix && missing_before {
        tree.upsert_white_space_before(colon, " ");
    }
    if fix && missing_after {
        tree.upsert_white_space_after(colon, " ");
    }
}

impl Rule for SpacingAroundColonRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[COLON])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == COLON {
            remove_newline_before(tree, node, emitter)?;
            remove_unexpected_spacing(tree, node, emitter);
            add_missing_spacing(tree, node, emitter);
        }
        Ok(())
    }
}
