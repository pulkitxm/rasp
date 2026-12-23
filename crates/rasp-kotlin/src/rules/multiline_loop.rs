use super::multiline_if_else::{join_next_code, wrap_in_block};
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{BLOCK, BODY, DO_KEYWORD, KindSet, RPAR};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct MultilineLoopRule {
    indent: String,
}

impl Rule for MultilineLoopRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[BODY])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != BODY {
            return Ok(());
        }
        if let Some(body) = tree.first(node)
            && tree.kind(body) != BLOCK
            && tree
                .parent(node)
                .is_some_and(|parent| tree.text_contains(parent, '\n'))
            && emitter.emit(tree.start(body), "Missing { ... }")
        {
            wrap_in_block(tree, node, &self.indent, &[RPAR, DO_KEYWORD]);
            join_next_code(tree, node);
        }
        Ok(())
    }
}
