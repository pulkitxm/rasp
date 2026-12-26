use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{CALL_EXPRESSION, KindSet, LAMBDA_ARGUMENT, LPAR, RPAR, VALUE_ARGUMENT_LIST};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct UnnecessaryParenthesesBeforeTrailingLambdaRule;

fn is_unnecessary(tree: &Tree, node: Node) -> bool {
    tree.kind(node) == VALUE_ARGUMENT_LIST
        && tree
            .children(node)
            .all(|child| tree.is_any_kind(child, &[LPAR, RPAR]))
        && tree.is_part_of(node, CALL_EXPRESSION)
        && tree.is_kind(tree.next_code_sibling(node), LAMBDA_ARGUMENT)
        && !tree.is_kind(tree.prev_code_sibling(node), CALL_EXPRESSION)
}

impl Rule for UnnecessaryParenthesesBeforeTrailingLambdaRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[VALUE_ARGUMENT_LIST])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if is_unnecessary(tree, node)
            && emitter.emit(
                tree.start(node),
                "Empty parentheses in function call followed by lambda are unnecessary",
            )
        {
            tree.remove(node);
        }
        Ok(())
    }
}
