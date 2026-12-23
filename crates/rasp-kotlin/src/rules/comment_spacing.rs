use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{EOL_COMMENT, KindSet};
use crate::tree::{Node, Tree};

const ALLOWED_PREFIXES: &[&str] = &[
    "// ",
    "//noinspection",
    "//region",
    "//endregion",
    "//language=",
];

#[derive(Default)]
pub struct CommentSpacingRule;

fn is_missing_space(text: &str) -> bool {
    text.len() != 2
        && !ALLOWED_PREFIXES
            .iter()
            .any(|prefix| text.starts_with(prefix))
}

impl Rule for CommentSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[EOL_COMMENT])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != EOL_COMMENT {
            return Ok(());
        }
        if let Some(leaf) = tree.prev_leaf(node)
            && !tree.is_white_space(leaf)
            && emitter.emit(tree.start(node), "Missing space before //")
        {
            tree.upsert_white_space_before(node, " ");
        }
        if is_missing_space(tree.leaf_text(node))
            && emitter.emit(tree.start(node), "Missing space after //")
        {
            let text = tree.leaf_text(node);
            let text = format!("// {}", text.strip_prefix("//").unwrap_or(text));
            tree.replace_text_with(node, &text);
        }
        Ok(())
    }
}
