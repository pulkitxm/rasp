use super::comment_wrapping::{on_same_line, space_after_or_self, space_before_or_self};
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{BLOCK_COMMENT, EOL_COMMENT, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoSingleLineBlockCommentRule;

pub(super) fn is_blank(character: char) -> bool {
    matches!(character, '\u{1c}'..='\u{1f}') || (character.is_whitespace() && character != '\u{85}')
}

fn end_of_line_comment(comment: &str) -> String {
    let content = comment
        .strip_prefix("/*")
        .and_then(|comment| comment.strip_suffix("*/"))
        .unwrap_or(comment);
    format!("// {}", content.trim_matches(is_blank))
}

impl Rule for NoSingleLineBlockCommentRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[BLOCK_COMMENT])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != BLOCK_COMMENT || tree.text_contains(node, '\n') {
            return Ok(());
        }
        let end = space_after_or_self(tree, node);
        if on_same_line(tree, tree.next_leaf(end)).is_some()
            || !emitter.emit(
                tree.start(node),
                "Replace the block comment with an EOL comment",
            )
        {
            return Ok(());
        }
        let start = space_before_or_self(tree, node);
        if on_same_line(tree, tree.prev_leaf(start)).is_some() {
            tree.upsert_white_space_before(node, " ");
        }
        let text = end_of_line_comment(tree.leaf_text(node));
        let comment = tree.new_leaf(EOL_COMMENT, &text);
        tree.replace(node, comment);
        Ok(())
    }
}
