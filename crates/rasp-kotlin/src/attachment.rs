use std::collections::HashMap;

use crate::budget::Budget;
use crate::kind::{
    BLOCK, BLOCK_COMMENT, CLASS_BODY, COLLECTION_LITERAL_EXPRESSION, COMMA, EOL_COMMENT, FILE,
    FUNCTION_LITERAL, IMPORT_LIST, INDICES, KDOC, LBRACE, SCRIPT, SEMICOLON, SHEBANG_COMMENT,
    SUPER_TYPE_CALL_ENTRY, SUPER_TYPE_LIST, TYPE_ARGUMENT_LIST, TYPE_PARAMETER_LIST,
    VALUE_ARGUMENT_LIST, VALUE_PARAMETER_LIST, WHEN, WHEN_ENTRY,
};
use crate::rules::ktlint_suppression::is_plain_directive;
use crate::tree::{Node, Tree};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    ItemBefore,
    ItemAfter,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Own,
    Shared,
}

#[derive(Clone, Copy, Default)]
pub struct Place {
    side: Option<Side>,
    line: Option<Line>,
    pub neighbour: Option<Node>,
    is_before_brace: bool,
    is_behind_brace: bool,
    pub is_before_blank_line: bool,
}

impl Place {
    pub fn is_kept(self, other: Self) -> bool {
        let is_in_body = |place: Self| place.is_behind_brace && place.line == Some(Line::Own);
        let is_before_body = |place: Self| place.is_before_brace && !place.is_behind_brace;
        let enters_body = is_before_body(self) && is_in_body(other);
        let leaves_body = is_in_body(self) && is_before_body(other);
        !enters_body
            && !leaves_body
            && match (self.side, self.line, other.side, other.line) {
                (Some(side), _, Some(other), _) => side == other,
                (Some(Side::ItemBefore), _, None, Some(line)) => line == Line::Shared,
                (Some(Side::ItemAfter), _, None, Some(line)) => line == Line::Own,
                (None, Some(line), Some(side), _) => {
                    (line == Line::Own) == (side == Side::ItemAfter)
                }
                _ => true,
            }
    }

    pub fn is_on_own_line(self) -> bool {
        self.line == Some(Line::Own)
    }

    pub fn is_parted(self, other: Self) -> bool {
        self.side == Some(Side::ItemAfter) && other.side == Some(Side::ItemBefore)
    }
}

pub type Places = HashMap<Node, Place>;

fn is_separator(tree: &Tree, node: Node) -> bool {
    matches!(tree.kind(node), COMMA | SEMICOLON)
}

fn is_item(tree: &Tree, node: Node, parent: Node) -> bool {
    match tree.kind(parent) {
        FUNCTION_LITERAL => tree.kind(node) == BLOCK,
        WHEN => tree.kind(node) == WHEN_ENTRY,
        BLOCK
        | CLASS_BODY
        | COLLECTION_LITERAL_EXPRESSION
        | FILE
        | IMPORT_LIST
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

pub fn comment_content(text: &str) -> &str {
    text.strip_prefix("//").unwrap_or_else(|| {
        let text = text.strip_prefix("/*").unwrap_or(text);
        text.strip_suffix("*/").unwrap_or(text)
    })
}

pub fn is_beside_comment(tree: &Tree, list: Node) -> bool {
    holds_comment(tree, list) || is_before_comment_in_line(tree, list)
}

pub fn is_around_comment(tree: &Tree, list: Node) -> bool {
    let is_followed = tree.next_code_sibling(list).map_or_else(
        || is_before_comment_in_line(tree, list) && !is_before_documentation(tree, list),
        |next| {
            is_before_comment(tree, list, |_| true)
                || tree
                    .find_child(next, LBRACE)
                    .is_some_and(|brace| is_before_comment_in_line(tree, brace))
        },
    );
    is_followed || holds_comment(tree, list) || is_behind_comment(tree, list)
}

fn holds_comment(tree: &Tree, list: Node) -> bool {
    tree.children(list).any(|child| is_comment(tree, child))
}

fn is_before_documentation(tree: &Tree, list: Node) -> bool {
    tree.leaves(tree.last_child_leaf_or_self(list))
        .find(|leaf| !tree.is_white_space(*leaf))
        .and_then(|leaf| tree.find_parent(leaf, KDOC))
        .is_some_and(|documentation| tree.prev(documentation).is_none())
}

pub fn has_late_super_type_call(tree: &Tree, class: Node) -> bool {
    tree.find_child(class, SUPER_TYPE_LIST).is_some_and(|list| {
        tree.has_child(list, SUPER_TYPE_CALL_ENTRY)
            && !tree.is_kind(tree.first(list), SUPER_TYPE_CALL_ENTRY)
    })
}

fn is_behind_comment(tree: &Tree, node: Node) -> bool {
    comment_before(tree, node).is_some()
}

pub fn is_below_comment(tree: &Tree, node: Node) -> bool {
    comment_before(tree, node).is_some_and(|comment| starts_line(tree, comment))
}

fn comment_before(tree: &Tree, node: Node) -> Option<Node> {
    tree.leaves_before(tree.first_child_leaf_or_self(node))
        .find(|leaf| !tree.is_white_space(*leaf))
        .filter(|leaf| is_comment(tree, *leaf))
}

pub fn is_import_near_comment(tree: &Tree, node: Node) -> bool {
    is_beside_comment(tree, node) || is_behind_own_comment(tree, node)
}

fn is_behind_own_comment(tree: &Tree, node: Node) -> bool {
    let mut has_newline = false;
    for leaf in tree.leaves_before(tree.first_child_leaf_or_self(node)) {
        if !tree.is_white_space(leaf) {
            return is_comment(tree, leaf) && (!has_newline || starts_line(tree, leaf));
        }
        if is_blank_line(tree, leaf) {
            return false;
        }
        has_newline |= tree.has_line_break(leaf);
    }
    false
}

fn starts_line(tree: &Tree, comment: Node) -> bool {
    tree.leaves_before(comment)
        .find(|leaf| !tree.is_part_of_comment(*leaf) && !is_space_in_line(tree, *leaf))
        .is_none_or(|leaf| tree.is_white_space(leaf))
}

fn is_space_in_line(tree: &Tree, leaf: Node) -> bool {
    tree.is_white_space(leaf) && !tree.has_line_break(leaf)
}

pub fn is_blank_line(tree: &Tree, node: Node) -> bool {
    tree.is_white_space(node) && tree.leaf_text(node).matches('\n').count() > 1
}

fn is_comment(tree: &Tree, node: Node) -> bool {
    match tree.kind(node) {
        EOL_COMMENT | BLOCK_COMMENT => !is_plain_directive(comment_content(&tree.text(node))),
        SHEBANG_COMMENT => false,
        _ => tree.is_part_of_comment(node),
    }
}

fn is_before_comment_in_line(tree: &Tree, node: Node) -> bool {
    is_before_comment(tree, node, |space| !tree.has_line_break(space))
}

fn is_before_comment(tree: &Tree, list: Node, skips: impl Fn(Node) -> bool) -> bool {
    tree.leaves(tree.last_child_leaf_or_self(list))
        .find(|leaf| !(tree.is_white_space(*leaf) && skips(*leaf)))
        .is_some_and(|leaf| is_comment(tree, leaf))
}

struct Found {
    comment: Node,
    side: Option<Side>,
    line: Option<Line>,
}

pub fn find_places(tree: &Tree, comment: Node, places: &mut Places, budget: &mut Budget) {
    let mut previous = tree.prev_code_leaf(comment);
    while let Some(leaf) = previous.filter(|leaf| is_separator(tree, *leaf)) {
        previous = tree.prev_code_leaf(leaf);
    }
    let mut comments: Vec<Found> = Vec::new();
    let mut on_line = 0;
    let mut has_newline = previous.is_none();
    let mut has_separator = false;
    let mut is_separator_apart = false;
    let mut next = None;
    let mut before_blank_line = 0;
    let first = tree.first_child_leaf_or_self(tree.root());
    let leaves = tree.leaves_including_self(previous.unwrap_or(first));
    for leaf in leaves.skip(usize::from(previous.is_some())) {
        if budget.step(|| 0).is_err() {
            return;
        }
        if tree.is_part_of_comment(leaf) {
            let (side, line) = if has_newline {
                (Side::ItemAfter, Line::Own)
            } else {
                (Side::ItemBefore, Line::Shared)
            };
            let is_clear = has_newline || !is_separator_apart;
            comments.push(Found {
                comment: leaf,
                side: is_clear.then_some(side),
                line: is_clear.then_some(line),
            });
        } else if is_separator(tree, leaf) {
            for found in &mut comments {
                found.side = found.side.filter(|side| *side == Side::ItemBefore);
                found.line = found.line.filter(|line| *line == Line::Shared);
            }
            on_line = comments.len();
            is_separator_apart = has_newline;
            has_newline = false;
            has_separator = true;
        } else if tree.is_white_space(leaf) {
            has_newline |= tree.has_line_break(leaf);
            if is_blank_line(tree, leaf) {
                before_blank_line = comments.len();
            }
        } else if !tree.is_empty(leaf) {
            next = Some(leaf);
            break;
        }
    }
    if has_separator && !has_newline && next.is_some() {
        for found in comments.iter_mut().skip(on_line) {
            found.side = Some(Side::ItemAfter);
        }
    }
    let is_between_items = previous.is_some_and(|leaf| ends_item(tree, leaf, budget));
    let is_brace = |leaf: Option<Node>| tree.is_kind(leaf, LBRACE);
    places.extend(comments.into_iter().enumerate().map(|(index, found)| {
        let is_after = found.side.map_or_else(
            || found.line == Some(Line::Own),
            |side| side == Side::ItemAfter,
        );
        let place = Place {
            side: found.side.filter(|_| is_between_items),
            line: found.line,
            neighbour: if is_after { next } else { previous },
            is_before_brace: is_brace(next),
            is_behind_brace: is_brace(previous),
            is_before_blank_line: index < before_blank_line,
        };
        (found.comment, place)
    }));
}
