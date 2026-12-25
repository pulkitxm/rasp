use super::no_blank_line_before_rbrace::lines;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{CLASS, IDENTIFIER, KindSet, PRIMARY_CONSTRUCTOR, WHITE_SPACE};
use crate::tree::{Node, Tree, utf16_len};

#[derive(Default)]
pub struct NoConsecutiveBlankLinesRule;

fn is_before_primary_constructor(tree: &Tree, space: Node) -> bool {
    tree.is_kind(tree.next(space), PRIMARY_CONSTRUCTOR)
        && tree.prev_code_leaf(space).is_some_and(|previous| {
            tree.kind(previous) == IDENTIFIER && tree.is_kind(tree.parent(previous), CLASS)
        })
}

impl Rule for NoConsecutiveBlankLinesRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != WHITE_SPACE || tree.prev(node).is_none() {
            return Ok(());
        }
        let lines = lines(tree, node);
        let [first, second, .., last] = lines[..] else {
            return Ok(());
        };
        let at_constructor = is_before_primary_constructor(tree, node);
        let single = at_constructor || tree.next_leaf(node).is_none();
        if lines.len() == 3 && !single {
            return Ok(());
        }
        let offset = tree.start(node)
            + utf16_len(first)
            + utf16_len(second)
            + if at_constructor { 1 } else { 2 };
        let text = format!("{first}{}{last}", if single { "\n" } else { "\n\n" });
        if emitter.emit(offset, "Needless blank line(s)") {
            tree.replace_text_with(node, &text);
        }
        Ok(())
    }
}
