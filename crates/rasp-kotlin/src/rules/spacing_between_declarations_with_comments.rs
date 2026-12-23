use super::spacing_between_declarations_with_annotations::is_declaration;
use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow};
use crate::kind::{COMMENTS, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingBetweenDeclarationsWithCommentsRule;

fn commented_declaration(tree: &Tree, node: Node) -> Option<Node> {
    if !COMMENTS.contains(tree.kind(node))
        || tree
            .siblings_before(node)
            .any(|sibling| !tree.is_empty(sibling))
    {
        return None;
    }
    let declaration = tree
        .parent(node)
        .filter(|parent| is_declaration(tree, *parent))?;
    tree.prev_code_sibling(declaration)
        .filter(|previous| is_declaration(tree, *previous))
        .map(|_| declaration)
}

impl Rule for SpacingBetweenDeclarationsWithCommentsRule {
    fn kinds(&self) -> KindSet {
        COMMENTS
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let Some(declaration) = commented_declaration(tree, node) else {
            return Ok(());
        };
        let Some(previous) = tree.prev(declaration) else {
            return Ok(());
        };
        if tree.is_white_space(previous) && tree.leaf_text(previous).starts_with("\n\n") {
            return Ok(());
        }
        if emitter.emit(
            tree.start(declaration),
            "Declarations and declarations with comments should have an empty space between.",
        ) {
            let indent = tree
                .prev_leaf(declaration)
                .map_or("", |leaf| tree.leaf_text(leaf).trim_matches('\n'));
            let text = format!("\n\n{indent}");
            if !tree.is_leaf_element(previous) {
                return Err(Crash);
            }
            tree.replace_text_with(previous, &text);
        }
        Ok(())
    }
}
