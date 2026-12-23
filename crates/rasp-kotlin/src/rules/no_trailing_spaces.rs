use super::string_template_indent::is_space;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    BLOCK_COMMENT, EOL_COMMENT, KDOC_END, KDOC_LEADING_ASTERISK, KDOC_TEXT, KindSet,
    SHEBANG_COMMENT, WHITE_SPACE,
};
use crate::tree::{Node, Tree, utf16_len};

const MESSAGE: &str = "Trailing space(s)";

#[derive(Default)]
pub struct NoTrailingSpacesRule;

impl Rule for NoTrailingSpacesRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[
            WHITE_SPACE,
            KDOC_TEXT,
            EOL_COMMENT,
            BLOCK_COMMENT,
            SHEBANG_COMMENT,
        ])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        match tree.kind(node) {
            WHITE_SPACE if !tree.leaf_text(node).contains(' ') => {}
            WHITE_SPACE if tree.is_part_of_comment(node) => {
                visit_kdoc_white_space(tree, node, emitter);
            }
            KDOC_TEXT => visit_kdoc_text(tree, node, emitter),
            WHITE_SPACE | EOL_COMMENT | BLOCK_COMMENT | SHEBANG_COMMENT => {
                visit_lines(tree, node, emitter);
            }
            _ => {}
        }
        Ok(())
    }
}

fn visit_kdoc_white_space(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    let text = tree.leaf_text(node);
    let Some((before, _)) = text.split_once(" \n") else {
        return;
    };
    let offset = tree.start(node) + utf16_len(before.trim_end_matches(' '));
    let mut lines: Vec<&str> = text.split('\n').collect();
    let last = lines.pop().unwrap_or_default();
    let mut fixed = String::with_capacity(text.len());
    for line in lines {
        fixed.push_str(line.trim_end_matches(' '));
        fixed.push('\n');
    }
    fixed.push_str(last);
    if emitter.emit(offset, MESSAGE) {
        tree.replace_text_with(node, &fixed);
    }
}

fn visit_kdoc_text(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    let text = tree.leaf_text(node);
    if !text.ends_with(' ') || !ends_kdoc_line(tree, node) {
        return;
    }
    let trimmed = text.trim_end_matches(is_space).to_owned();
    if emitter.emit(tree.start(node) + utf16_len(&trimmed), MESSAGE) {
        tree.replace_text_with(node, &trimmed);
    }
}

fn ends_kdoc_line(tree: &Tree, node: Node) -> bool {
    let Some(next) = tree.next_leaf(node) else {
        return false;
    };
    tree.is_any_kind(tree.next_leaf(next), &[KDOC_LEADING_ASTERISK, KDOC_END])
        && tree.text(next).starts_with('\n')
}

fn visit_lines(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    let keep_last = tree.kind(node) != EOL_COMMENT && tree.next_leaf(node).is_some();
    let mut offset = tree.start(node);
    let mut lines = Vec::new();
    let mut fix = false;
    let mut source = tree.leaf_text(node).split('\n').peekable();
    while let Some(line) = source.next() {
        let kept = keep_last && source.peek().is_none();
        if kept || !line.ends_with(' ') {
            lines.push(line);
        } else {
            let trimmed = line.trim_end_matches(is_space);
            fix |= emitter.emit(offset + utf16_len(trimmed), MESSAGE);
            lines.push(trimmed);
        }
        offset += utf16_len(line) + 1;
    }
    if fix {
        let text = lines.join("\n");
        tree.replace_text_with(node, &text);
    }
}
