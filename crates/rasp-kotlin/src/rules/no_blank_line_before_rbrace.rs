use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{KindSet, RBRACE, WHITE_SPACE};
use crate::tree::{Node, Tree, utf16_len};

#[derive(Default)]
pub struct NoBlankLineBeforeRbraceRule;

pub(super) fn lines(tree: &Tree, space: Node) -> Vec<&str> {
    tree.leaf_text(space).split('\n').collect()
}

pub(super) fn without_blank_lines(tree: &Tree, space: Node) -> Option<String> {
    match lines(tree, space)[..] {
        [first, _, .., last] => Some(format!("{first}\n{last}")),
        _ => None,
    }
}

impl Rule for NoBlankLineBeforeRbraceRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != WHITE_SPACE {
            return Ok(());
        }
        if let [first, second, .., last] = lines(tree, node)[..]
            && tree.is_kind(tree.next_leaf(node), RBRACE)
        {
            let offset = tree.start(node) + utf16_len(first) + utf16_len(second) + 1;
            let text = format!("{first}\n{last}");
            if emitter.emit(offset, "Unexpected blank line(s) before '}'") {
                tree.replace_text_with(node, &text);
            }
        }
        Ok(())
    }
}
