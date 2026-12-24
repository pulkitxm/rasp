use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{FUNCTION_TYPE, KindSet, MODIFIER_LIST};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct FunctionTypeModifierSpacingRule;

impl Rule for FunctionTypeModifierSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[MODIFIER_LIST])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != MODIFIER_LIST {
            return Ok(());
        }
        let Some(function_type) = tree
            .next_code_sibling(node)
            .filter(|sibling| tree.kind(*sibling) == FUNCTION_TYPE)
        else {
            return Ok(());
        };
        let has_single_space = tree
            .prev(function_type)
            .is_some_and(|space| tree.is_white_space(space) && tree.leaf_text(space) == " ");
        if !has_single_space
            && emitter.emit(
                tree.start(function_type),
                "Expected a single space between the modifier list and the function type",
            )
        {
            tree.upsert_white_space_before(function_type, " ");
        }
        Ok(())
    }
}
