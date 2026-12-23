use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{ANNOTATION, ANNOTATION_ENTRY, CONTEXT_PARAMETER_LIST, Kind, MODIFIER_LIST};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct ModifierListSpacingRule;

fn is_or_ends_with(tree: &Tree, node: Node, kinds: &[Kind]) -> bool {
    tree.is_any_kind(node, kinds)
        || (tree.kind(node) == MODIFIER_LIST && tree.is_any_kind(tree.last(node), kinds))
}

fn is_part_of_comment(tree: &Tree, leaf: Option<Node>) -> bool {
    leaf.is_some_and(|leaf| tree.is_part_of_comment(leaf))
}

fn expected_after(tree: &Tree, node: Node, text: &str) -> Option<(&'static str, String)> {
    if is_or_ends_with(tree, node, &[ANNOTATION, ANNOTATION_ENTRY]) {
        if text.contains("\n\n") {
            let indent = text.rsplit_once('\n').map_or(text, |(_, last)| last);
            return Some((
                "Single newline expected after annotation",
                format!("\n{indent}"),
            ));
        }
        return (!text.contains('\n') && text != " ").then(|| {
            (
                "Single whitespace or newline expected after annotation",
                " ".to_owned(),
            )
        });
    }
    if is_or_ends_with(tree, node, &[CONTEXT_PARAMETER_LIST]) {
        return (!text.contains('\n')).then(|| {
            (
                "Single newline expected after context receiver list",
                tree.indent(tree.parent(node).unwrap_or(node)),
            )
        });
    }
    (text != " ").then(|| ("Single whitespace expected after modifier", " ".to_owned()))
}

fn check_space_after(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    if tree.is_white_space(node) {
        return;
    }
    let Some(space) = tree.siblings(node).find(|sibling| {
        tree.is_white_space(*sibling) && !is_part_of_comment(tree, tree.next_leaf(*sibling))
    }) else {
        return;
    };
    let text = tree.leaf_text(space);
    if text.contains('\n') && is_part_of_comment(tree, tree.prev_leaf(space)) {
        return;
    }
    let Some((message, replacement)) = expected_after(tree, node, text) else {
        return;
    };
    if emitter.emit(tree.start(space), message) {
        tree.replace_text_with(space, &replacement);
    }
}

impl Rule for ModifierListSpacingRule {
    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let Some(parent) = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == MODIFIER_LIST)
        else {
            return Ok(());
        };
        let target = if tree.next(node).is_none() {
            parent
        } else {
            node
        };
        check_space_after(tree, target, emitter);
        Ok(())
    }
}
