use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    BLOCK_COMMENT, CONSTRUCTOR_CALLEE, EOL_COMMENT, FUNCTION_TYPE, IDENTIFIER, KDOC_START, KindSet,
    LPAR, PRIMARY_CONSTRUCTOR, RPAR, SUPER_KEYWORD, SUPER_TYPE_CALL_ENTRY, VALUE_ARGUMENT_LIST,
    VALUE_PARAMETER_LIST,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingAroundParensRule;

fn is_only_newline_after_lpar(tree: &Tree, node: Node) -> bool {
    let Some(space) = tree
        .prev(node)
        .filter(|space| tree.is_white_space_with_newline(*space))
    else {
        return false;
    };
    !tree.is_kind(tree.prev(space), LPAR)
        && !tree
            .siblings_before(space)
            .take_while(|sibling| tree.kind(*sibling) != LPAR)
            .any(|sibling| tree.kind(sibling) == EOL_COMMENT || tree.text_contains(sibling, '\n'))
}

fn is_only_newline_before_rpar(tree: &Tree, node: Node) -> bool {
    tree.next(node).is_some_and(|space| {
        tree.is_white_space_with_newline(space)
            && !tree
                .siblings(space)
                .take_while(|sibling| tree.kind(*sibling) != RPAR)
                .any(|sibling| tree.is_white_space_with_newline(sibling))
    })
}

fn is_unexpected_before_list(tree: &Tree, node: Node, space: Node) -> bool {
    let Some(list) = tree
        .parent(node)
        .filter(|parent| tree.is_any_kind(*parent, &[VALUE_PARAMETER_LIST, VALUE_ARGUMENT_LIST]))
    else {
        return false;
    };
    let owner = tree.parent(list);
    let before = tree.prev_leaf(space);
    (tree.is_kind(before, IDENTIFIER) && !tree.is_kind(owner, FUNCTION_TYPE))
        || tree.is_kind(before, SUPER_KEYWORD)
        || tree.is_kind(
            before.and_then(|leaf| tree.parent(leaf)),
            PRIMARY_CONSTRUCTOR,
        )
        || (tree.is_kind(owner, SUPER_TYPE_CALL_ENTRY)
            && tree.is_kind(tree.prev(space), CONSTRUCTOR_CALLEE))
}

fn unexpected_before(tree: &Tree, node: Node) -> Option<Node> {
    let space = tree
        .prev_leaf(node)
        .filter(|leaf| tree.is_white_space(*leaf))?;
    let unexpected = if tree.text_contains(space, '\n') {
        is_only_newline_after_lpar(tree, node)
    } else if tree.kind(node) == LPAR {
        is_unexpected_before_list(tree, node, space)
    } else {
        !tree.is_kind(tree.prev(space), LPAR)
    };
    unexpected.then_some(space)
}

fn unexpected_after(tree: &Tree, node: Node) -> Option<Node> {
    if tree.kind(node) != LPAR {
        return None;
    }
    let next = tree.next_leaf(node)?;
    if is_only_newline_before_rpar(tree, node) {
        return Some(next);
    }
    let following = tree.next_leaf(next);
    let unexpected = !tree.is_any_kind(following, &[EOL_COMMENT, BLOCK_COMMENT, KDOC_START])
        && (tree.is_white_space_without_newline(next)
            || (tree.is_white_space(next) && tree.is_kind(following, RPAR)));
    unexpected.then_some(next)
}

impl Rule for SpacingAroundParensRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[LPAR, RPAR])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_any_kind(node, &[LPAR, RPAR]) {
            return Ok(());
        }
        let before = unexpected_before(tree, node);
        let after = unexpected_after(tree, node);
        let (offset, position) = match (before, after) {
            (Some(_), Some(_)) => (tree.start(node), "around"),
            (Some(space), None) => (tree.start(space), "before"),
            (None, Some(_)) => (tree.start(node) + 1, "after"),
            (None, None) => return Ok(()),
        };
        let message = format!("Unexpected spacing {position} '{}'", tree.leaf_text(node));
        if emitter.emit(offset, message) {
            for space in [before, after].into_iter().flatten() {
                tree.remove(space);
            }
        }
        Ok(())
    }
}
