use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    BLOCK, CATCH_KEYWORD, DO_KEYWORD, ELSE_KEYWORD, FINALLY_KEYWORD, FOR_KEYWORD, GET_KEYWORD,
    IF_KEYWORD, KDOC_NAME, KindSet, PROPERTY_ACCESSOR, RBRACE, SET_KEYWORD, TRY_KEYWORD,
    VALUE_PARAMETER_LIST, WHEN_ENTRY, WHEN_KEYWORD, WHILE_KEYWORD,
};
use crate::tree::{Node, Tree};

const FOLLOWED_BY_SPACE: KindSet = KindSet::new(&[
    CATCH_KEYWORD,
    DO_KEYWORD,
    ELSE_KEYWORD,
    FINALLY_KEYWORD,
    FOR_KEYWORD,
    IF_KEYWORD,
    TRY_KEYWORD,
    WHEN_KEYWORD,
    WHILE_KEYWORD,
]);
const NOT_AFTER_NEWLINE: KindSet = KindSet::new(&[ELSE_KEYWORD, CATCH_KEYWORD, FINALLY_KEYWORD]);
const ACCESSORS: KindSet = KindSet::new(&[GET_KEYWORD, SET_KEYWORD]);

#[derive(Default)]
pub struct SpacingAroundKeywordRule;

fn add_space_after(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    if tree.is_kind(tree.parent(node), KDOC_NAME) || tree.is_white_space(tree.next_leaf(node)) {
        return;
    }
    let message = format!("Missing spacing after '{}'", tree.leaf_text(node));
    if emitter.emit(tree.end(node), message) {
        tree.upsert_white_space_after(node, " ");
    }
}

fn remove_space_after_accessor(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    let has_parameters = tree.parent(node).is_some_and(|parent| {
        tree.kind(parent) == PROPERTY_ACCESSOR && tree.has_child(parent, VALUE_PARAMETER_LIST)
    });
    if !has_parameters {
        return;
    }
    let Some(space) = tree
        .next_leaf(node)
        .filter(|leaf| tree.is_white_space(*leaf))
    else {
        return;
    };
    let message = format!("Unexpected spacing after '{}'", tree.leaf_text(node));
    if emitter.emit(tree.start(node), message) {
        tree.remove(space);
    }
}

fn is_after_block(tree: &Tree, node: Node, space: Node) -> bool {
    let block = tree
        .prev_leaf(space)
        .filter(|leaf| tree.kind(*leaf) == RBRACE)
        .and_then(|brace| tree.parent(brace))
        .filter(|parent| tree.kind(*parent) == BLOCK);
    let Some(block) = block else {
        return false;
    };
    if tree.kind(node) != ELSE_KEYWORD {
        return true;
    }
    let owner = tree.parent(block).and_then(|parent| tree.parent(parent));
    owner == tree.parent(node)
}

fn remove_newline_before(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    let Some(space) = tree
        .prev_leaf(node)
        .filter(|leaf| tree.is_white_space_with_newline(*leaf))
    else {
        return;
    };
    let is_when_else =
        tree.kind(node) == ELSE_KEYWORD && tree.is_kind(tree.parent(node), WHEN_ENTRY);
    if is_when_else || !is_after_block(tree, node, space) {
        return;
    }
    let message = format!("Unexpected newline before '{}'", tree.leaf_text(node));
    if emitter.emit(tree.start(node), message) {
        tree.replace_text_with(space, " ");
    }
}

impl Rule for SpacingAroundKeywordRule {
    fn kinds(&self) -> KindSet {
        FOLLOWED_BY_SPACE.or(ACCESSORS).or(NOT_AFTER_NEWLINE)
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let kind = tree.kind(node);
        if FOLLOWED_BY_SPACE.contains(kind) {
            add_space_after(tree, node, emitter);
        }
        if ACCESSORS.contains(kind) {
            remove_space_after_accessor(tree, node, emitter);
        }
        if NOT_AFTER_NEWLINE.contains(kind) {
            remove_newline_before(tree, node, emitter);
        }
        Ok(())
    }
}
