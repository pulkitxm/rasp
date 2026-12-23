use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{FUN, IDENTIFIER, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingBetweenFunctionNameAndOpeningParenthesisRule;

impl Rule for SpacingBetweenFunctionNameAndOpeningParenthesisRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != FUN {
            return Ok(());
        }
        if let Some(space) = tree
            .find_child(node, IDENTIFIER)
            .and_then(|name| tree.next(name))
            && tree.is_white_space(space)
            && emitter.emit(tree.start(space), "Unexpected whitespace")
        {
            tree.remove(space);
        }
        Ok(())
    }
}
