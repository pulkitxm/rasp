use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{CALLABLE_REFERENCE_EXPRESSION, CLASS_LITERAL_EXPRESSION, COLONCOLON, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingAroundDoubleColonRule;

#[derive(Clone, Copy)]
enum Removal {
    Entire,
    LastCharacter,
}

fn removal_before(tree: &Tree, node: Node, space: Node) -> Option<Removal> {
    if tree.is_part_of(node, CLASS_LITERAL_EXPRESSION) {
        return Some(Removal::Entire);
    }
    if !tree.is_part_of(node, CALLABLE_REFERENCE_EXPRESSION)
        || !tree.is_white_space_without_newline(space)
    {
        return None;
    }
    if tree.prev(node).is_some() {
        return Some(Removal::Entire);
    }
    (tree.len(space) > 1).then_some(Removal::LastCharacter)
}

fn remove_space(tree: &mut Tree, space: Node, removal: Removal) {
    match removal {
        Removal::Entire => tree.remove(space),
        Removal::LastCharacter => {
            let mut text = tree.leaf_text(space).to_owned();
            text.pop();
            tree.replace_text_with(space, &text);
        }
    }
}

impl Rule for SpacingAroundDoubleColonRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[COLONCOLON])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != COLONCOLON {
            return Ok(());
        }
        let before = tree
            .prev_leaf(node)
            .filter(|leaf| tree.is_white_space(*leaf))
            .and_then(|space| Some((space, removal_before(tree, node, space)?)));
        let after = tree
            .next_leaf(node)
            .filter(|leaf| tree.is_white_space(*leaf));
        let (offset, message) = match (before, after) {
            (Some(_), Some(_)) => (tree.start(node), "Unexpected spacing around '::'"),
            (Some((space, _)), None) => (tree.start(space), "Unexpected spacing before '::'"),
            (None, Some(space)) => (tree.start(space), "Unexpected spacing after '::'"),
            (None, None) => return Ok(()),
        };
        if emitter.emit(offset, message) {
            if let Some((space, removal)) = before {
                remove_space(tree, space, removal);
            }
            if let Some(space) = after {
                tree.remove(space);
            }
        }
        Ok(())
    }
}
