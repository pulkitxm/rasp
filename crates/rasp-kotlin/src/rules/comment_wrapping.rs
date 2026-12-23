use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{BLOCK_COMMENT, EOL_COMMENT, KindSet, LBRACE, RBRACE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct CommentWrappingRule;

pub(super) fn space_before_or_self(tree: &Tree, comment: Node) -> Node {
    tree.leaves_before(comment)
        .next()
        .filter(|leaf| tree.is_white_space_without_newline(*leaf))
        .unwrap_or(comment)
}

pub(super) fn space_after_or_self(tree: &Tree, comment: Node) -> Node {
    tree.leaves(comment)
        .next()
        .filter(|leaf| tree.is_white_space_without_newline(*leaf))
        .unwrap_or(comment)
}

pub(super) fn on_same_line(tree: &Tree, leaf: Option<Node>) -> Option<Node> {
    leaf.filter(|leaf| !tree.is_white_space_with_newline(*leaf))
}

pub(super) fn starts_trailing_comment(tree: &Tree, leaf: Option<Node>) -> bool {
    let rest = leaf
        .into_iter()
        .flat_map(|leaf| tree.leaves_including_self(leaf))
        .take_while(|leaf| !tree.is_white_space_with_newline(*leaf));
    let mut has_comment = false;
    for leaf in rest {
        let is_comment = matches!(tree.kind(leaf), BLOCK_COMMENT | EOL_COMMENT);
        if !is_comment && !tree.is_white_space(leaf) {
            return false;
        }
        has_comment |= is_comment;
    }
    has_comment
}

fn enclosed_violation(
    tree: &Tree,
    (before, start): (Node, Node),
    (after, end): (Node, Node),
) -> Option<&'static str> {
    if tree.has_newline_in_closed_range(start, end) {
        Some(
            "A block comment starting on same line as another element and ending on another line before another element is disallowed",
        )
    } else if tree.kind(before) == LBRACE && tree.kind(after) == RBRACE {
        None
    } else {
        Some("A block comment in between other elements on the same line is disallowed")
    }
}

impl Rule for CommentWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[BLOCK_COMMENT])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != BLOCK_COMMENT {
            return Ok(());
        }
        let start = space_before_or_self(tree, node);
        let end = space_after_or_self(tree, node);
        let before = on_same_line(tree, tree.prev_leaf(start));
        let after = on_same_line(tree, tree.next_leaf(end));
        match (before, after) {
            (Some(before), Some(after)) => {
                if let Some(message) = enclosed_violation(tree, (before, start), (after, end)) {
                    emitter.report(tree.start(node), message);
                }
            }
            (Some(_), None) if tree.text_contains(node, '\n') => emitter.report(
                tree.start(node),
                "A block comment after any other element on the same line must be separated by a new line",
            ),
            (None, Some(after))
                if emitter.emit(
                    tree.start(after),
                    "A block comment may not be followed by any other element on that same line",
                ) =>
            {
                let indent = tree.indent(node);
                tree.upsert_white_space_before(after, &indent);
            }
            _ => {}
        }
        Ok(())
    }
}
