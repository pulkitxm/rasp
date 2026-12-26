use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{KindSet, POSTFIX_EXPRESSION, PREFIX_EXPRESSION};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingAroundUnaryOperatorRule;

impl Rule for SpacingAroundUnaryOperatorRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[PREFIX_EXPRESSION, POSTFIX_EXPRESSION])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_any_kind(node, &[PREFIX_EXPRESSION, POSTFIX_EXPRESSION]) {
            return Ok(());
        }
        let Some(space) = tree
            .children(node)
            .find(|child| tree.is_white_space(*child))
        else {
            return Ok(());
        };
        if tree
            .children(node)
            .any(|child| tree.is_part_of_comment(child))
        {
            return Ok(());
        }
        let text = tree.text(node).replace('\n', "\\n");
        if emitter.emit(tree.start(space), format!("Unexpected spacing in {text}")) {
            tree.remove(space);
        }
        Ok(())
    }
}
