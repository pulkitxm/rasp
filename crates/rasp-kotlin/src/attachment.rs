use std::collections::HashMap;

use crate::budget::Budget;
use crate::kind::{
    BLOCK, CLASS_BODY, COLLECTION_LITERAL_EXPRESSION, COMMA, FILE, FUNCTION_LITERAL, IMPORT_LIST,
    INDICES, SCRIPT, SEMICOLON, SUPER_TYPE_LIST, TYPE_ARGUMENT_LIST, TYPE_PARAMETER_LIST,
    VALUE_ARGUMENT_LIST, VALUE_PARAMETER_LIST, WHEN, WHEN_ENTRY,
};
use crate::tree::{Node, Tree};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    ItemBefore,
    ItemAfter,
}

pub type Sides = HashMap<Node, Option<Side>>;

fn is_separator(tree: &Tree, node: Node) -> bool {
    matches!(tree.kind(node), COMMA | SEMICOLON)
}

fn is_item(tree: &Tree, node: Node, parent: Node) -> bool {
    match tree.kind(parent) {
        FILE => tree.kind(node) != IMPORT_LIST,
        FUNCTION_LITERAL => tree.kind(node) == BLOCK,
        WHEN => tree.kind(node) == WHEN_ENTRY,
        BLOCK
        | CLASS_BODY
        | COLLECTION_LITERAL_EXPRESSION
        | INDICES
        | SCRIPT
        | SUPER_TYPE_LIST
        | TYPE_ARGUMENT_LIST
        | TYPE_PARAMETER_LIST
        | VALUE_ARGUMENT_LIST
        | VALUE_PARAMETER_LIST => !tree.is_leaf_element(node),
        _ => false,
    }
}

fn ends_item(tree: &Tree, leaf: Node, budget: &mut Budget) -> bool {
    let mut node = leaf;
    while let Some(parent) = tree.parent(node) {
        if budget.step(|| 0).is_err() {
            return false;
        }
        let is_last = tree
            .siblings(node)
            .all(|next| !tree.is_code(next) || tree.is_empty(next) || is_separator(tree, next));
        if !is_last {
            return is_item(tree, node, parent);
        }
        node = parent;
    }
    true
}

pub fn find_sides(tree: &Tree, comment: Node, sides: &mut Sides, budget: &mut Budget) {
    let mut previous = tree.prev_code_leaf(comment);
    while let Some(leaf) = previous.filter(|leaf| is_separator(tree, *leaf)) {
        previous = tree.prev_code_leaf(leaf);
    }
    let mut comments: Vec<(Node, Option<Side>)> = Vec::new();
    let mut on_line = 0;
    let mut has_newline = false;
    let mut has_separator = false;
    let mut is_separator_apart = false;
    let mut is_at_end = true;
    let first = tree.first_child_leaf_or_self(tree.root());
    let leaves = tree.leaves_including_self(previous.unwrap_or(first));
    for leaf in leaves.skip(usize::from(previous.is_some())) {
        if budget.step(|| 0).is_err() {
            return;
        }
        if tree.is_part_of_comment(leaf) {
            comments.push((
                leaf,
                if has_newline {
                    Some(Side::ItemAfter)
                } else {
                    (!is_separator_apart).then_some(Side::ItemBefore)
                },
            ));
        } else if is_separator(tree, leaf) {
            for (_, side) in &mut comments {
                *side = side.filter(|side| *side == Side::ItemBefore);
            }
            on_line = comments.len();
            is_separator_apart = has_newline;
            has_newline = false;
            has_separator = true;
        } else if tree.is_white_space(leaf) {
            has_newline |= tree.text_contains(leaf, '\n');
        } else if !tree.is_empty(leaf) {
            is_at_end = false;
            break;
        }
    }
    if has_separator && !has_newline && !is_at_end {
        for (_, side) in comments.iter_mut().skip(on_line) {
            *side = Some(Side::ItemAfter);
        }
    }
    let is_between_items = previous.is_some_and(|leaf| ends_item(tree, leaf, budget));
    sides.extend(
        comments
            .into_iter()
            .map(|(comment, side)| (comment, side.filter(|_| is_between_items))),
    );
}
