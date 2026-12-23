use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{CLASS_BODY, KindSet, LBRACE, OBJECT_LITERAL, RBRACE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoEmptyClassBodyRule;

fn is_empty_body(tree: &Tree, body: Node) -> bool {
    tree.first(body).is_some_and(|brace| {
        let next = tree.next_leaf_where(brace, |leaf| !tree.is_white_space(leaf));
        tree.kind(brace) == LBRACE && tree.is_kind(next, RBRACE)
    })
}

fn is_companion(tree: &Tree, body: Node) -> bool {
    tree.parent(body)
        .and_then(|parent| tree.first(parent))
        .is_some_and(|first| {
            tree.children(first)
                .any(|child| tree.text(child) == "companion")
        })
}

impl Rule for NoEmptyClassBodyRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[CLASS_BODY])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != CLASS_BODY
            || !is_empty_body(tree, node)
            || tree.is_part_of(node, OBJECT_LITERAL)
            || is_companion(tree, node)
        {
            return Ok(());
        }
        if emitter.emit(tree.start(node), "Unnecessary block ('{}')") {
            if let Some(space) = tree.prev(node).filter(|prev| tree.is_white_space(*prev)) {
                tree.remove(space);
            }
            tree.remove(node);
        }
        Ok(())
    }
}
