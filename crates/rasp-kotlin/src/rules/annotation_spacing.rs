use std::collections::HashSet;

use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{ANNOTATION, ANNOTATION_ENTRY, KDOC, KindSet, MODIFIER_LIST};
use crate::rules::ktlint_suppression::remove_space_before_comment;
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct AnnotationSpacingRule {
    careful: bool,
}

impl Rule for AnnotationSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[MODIFIER_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != MODIFIER_LIST {
            return Ok(());
        }
        let annotations: Vec<Node> = tree
            .children(node)
            .filter(|child| tree.kind(*child) == ANNOTATION_ENTRY)
            .collect();
        let Some(last) = annotations.last().copied() else {
            return Ok(());
        };
        remove_blank_lines(tree, node, &annotations, last, emitter);
        move_comments(tree, node, self.careful, emitter)
    }
}

fn has_multiple_newlines(tree: &Tree, space: Node) -> bool {
    tree.leaf_text(space).matches('\n').count() > 1
}

fn remove_blank_lines(
    tree: &mut Tree,
    modifiers: Node,
    annotations: &[Node],
    last: Node,
    emitter: &mut Emitter,
) {
    let spaces: Vec<Node> = annotations
        .iter()
        .chain([&modifiers])
        .filter_map(|node| tree.next(*node))
        .filter(|next| tree.is_white_space(*next))
        .take(annotations.len())
        .filter(|space| has_multiple_newlines(tree, *space))
        .collect();
    for space in spaces {
        if emitter.emit(
            tree.start(space) + 1,
            "No blank line(s) expected between annotation and annotated construct",
        ) {
            remove_inner_blank_lines(tree, modifiers, last);
            let following = tree
                .siblings(modifiers)
                .find(|sibling| tree.is_white_space_with_newline(*sibling));
            if let Some(following) = following {
                keep_first_newline(tree, following);
            }
        }
    }
}

fn keep_first_newline(tree: &mut Tree, space: Node) {
    let text = tree.leaf_text(space);
    let Some((before, after)) = text.split_once('\n') else {
        return;
    };
    let text = format!("{before}\n{}", after.replace('\n', ""));
    tree.replace_text_with(space, &text);
}

fn remove_inner_blank_lines(tree: &mut Tree, modifiers: Node, last: Node) {
    let mut leaf = tree.next_leaf(modifiers);
    while let Some(current) = leaf {
        if tree.text(last).ends_with(&*tree.text(current)) {
            return;
        }
        leaf = tree.next_leaf(current);
        if tree.is_white_space(current) && has_multiple_newlines(tree, current) {
            keep_first_newline(tree, current);
        }
    }
}

fn is_comment_on_own_line(tree: &Tree, node: Node) -> bool {
    tree.is_part_of_comment(node)
        && tree
            .leaves_before(node)
            .take_while(|leaf| tree.is_white_space(*leaf))
            .any(|leaf| tree.has_line_break(leaf))
}

fn comments_before_annotations(tree: &Tree, modifiers: Node) -> HashSet<Node> {
    let children: Vec<Node> = tree.children(modifiers).collect();
    let before_last = children
        .iter()
        .rposition(|child| matches!(tree.kind(*child), ANNOTATION | ANNOTATION_ENTRY))
        .unwrap_or_default();
    children
        .into_iter()
        .take(before_last)
        .filter(|child| tree.kind(*child) != KDOC)
        .collect()
}

fn move_comments(tree: &mut Tree, modifiers: Node, careful: bool, emitter: &mut Emitter) -> Flow {
    let following = tree
        .siblings(modifiers)
        .take_while(|sibling| !tree.is_code(*sibling));
    let comments: Vec<Node> = tree
        .children(modifiers)
        .chain(following)
        .filter(|node| is_comment_on_own_line(tree, *node))
        .collect();
    let before_annotations = comments_before_annotations(tree, modifiers);
    for comment in comments {
        let fix = emitter.emit_unless(
            careful && before_annotations.contains(&comment),
            tree.start(comment),
            "No comment(s) expected between annotation and the annotated construct",
        );
        if fix {
            if !(careful && remove_space_before_comment(tree, comment)) {
                let space = tree
                    .siblings_before(comment)
                    .find(|sibling| tree.is_white_space(*sibling));
                if let Some(space) = space {
                    tree.remove(space);
                }
            }
            tree.remove(comment);
            let parent = tree.parent(modifiers).or_crash()?;
            tree.add_child(parent, comment, Some(modifiers));
            let newline = tree.new_white_space("\n");
            tree.add_child(parent, newline, Some(modifiers));
        }
    }
    Ok(())
}
