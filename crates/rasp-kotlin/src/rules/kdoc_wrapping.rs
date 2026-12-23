use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{KDOC, KDOC_END, KDOC_START, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct KdocWrappingRule;

impl Rule for KdocWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[KDOC])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != KDOC {
            return Ok(());
        }
        let previous = tree
            .find_child(node, KDOC_START)
            .and_then(|start| tree.prev_leaf(start));
        if previous.is_some_and(|leaf| !tree.is_white_space_with_newline(leaf)) {
            emitter.report(
                tree.start(node),
                "A KDoc comment after any other element on the same line must be separated by a new line",
            );
        }
        let next = tree
            .find_child(node, KDOC_END)
            .and_then(|end| tree.next_leaf(end));
        if let Some(next) = next.filter(|leaf| !tree.is_white_space_with_newline(*leaf))
            && emitter.emit(
                tree.start(next),
                "A KDoc comment may not be followed by any other element on that same line",
            )
        {
            let indent = tree.indent(node);
            tree.upsert_white_space_after(node, &indent);
        }
        Ok(())
    }
}
