use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{BLOCK_COMMENT, KindSet};
use crate::tree::{Node, Tree, utf16_len};

const LINE_TERMINATORS: [char; 4] = ['\r', '\u{85}', '\u{2028}', '\u{2029}'];

#[derive(Default)]
pub struct BlockCommentInitialStarAlignmentRule;

impl Rule for BlockCommentInitialStarAlignmentRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[BLOCK_COMMENT])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != BLOCK_COMMENT || !tree.text_contains(node, '\n') {
            return Ok(());
        }
        let expected = tree.indent_without_newline(node) + " *";
        let mut offset = tree.start(node);
        let mut lines = Vec::new();
        let mut fix = false;
        for line in tree.leaf_text(node).split('\n') {
            match split_initial_star(line) {
                Some((prefix, content)) if prefix != expected => {
                    fix |= emitter.emit(
                        offset + prefix.len(),
                        "Initial star should align with start of block comment",
                    );
                    lines.push(format!("{expected}{content}"));
                }
                _ => lines.push(line.to_owned()),
            }
            offset += utf16_len(line) + 1;
        }
        if fix {
            tree.replace_text_with(node, &lines.join("\n"));
        }
        Ok(())
    }
}

fn split_initial_star(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start_matches([' ', '\t']);
    let blank = line.len() - rest.len();
    if blank == 0 || !rest.starts_with('*') {
        return None;
    }
    let (prefix, content) = line.split_at(blank + 1);
    let content = content.strip_suffix(LINE_TERMINATORS).unwrap_or(content);
    (!content.contains(LINE_TERMINATORS)).then_some((prefix, content))
}
