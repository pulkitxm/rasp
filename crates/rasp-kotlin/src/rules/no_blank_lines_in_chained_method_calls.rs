use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{DOT_QUALIFIED_EXPRESSION, KindSet, WHITE_SPACE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoBlankLinesInChainedMethodCallsRule;

impl Rule for NoBlankLinesInChainedMethodCallsRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != WHITE_SPACE
            || !tree.is_kind(tree.parent(node), DOT_QUALIFIED_EXPRESSION)
        {
            return Ok(());
        }
        let Some(rest) = tree.leaf_text(node).split("\n\n").nth(1) else {
            return Ok(());
        };
        let text = format!("\n{rest}");
        if emitter.emit(tree.start(node) + 1, "Needless blank line(s)") {
            tree.replace_text_with(node, &text);
        }
        Ok(())
    }
}
