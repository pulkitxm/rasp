use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    FUN_KEYWORD, KindSet, TYPE_ARGUMENT_LIST, TYPE_PARAMETER_LIST, VAL_KEYWORD, VAR_KEYWORD,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SpacingAroundAngleBracketsRule;

fn remove_space_before_opening(tree: &mut Tree, bracket: Node, emitter: &mut Emitter) {
    let Some(space) = tree
        .prev_leaf(bracket)
        .filter(|leaf| tree.is_white_space(*leaf))
    else {
        return;
    };
    let before = tree.prev_leaf(space);
    if !tree.is_any_kind(before, &[VAL_KEYWORD, VAR_KEYWORD, FUN_KEYWORD])
        && emitter.emit(tree.start(space), "Unexpected spacing before '<'")
    {
        tree.remove(space);
    }
}

fn check_inner_space(tree: &mut Tree, space: Option<Node>, position: &str, emitter: &mut Emitter) {
    let Some(space) = space.filter(|leaf| tree.is_white_space(*leaf)) else {
        return;
    };
    let text = tree.leaf_text(space);
    let Some((before, indent)) = text.rsplit_once('\n') else {
        let message = format!("Unexpected spacing {position}");
        if emitter.emit(tree.start(space), message) {
            tree.remove(space);
        }
        return;
    };
    if !before.is_empty() {
        let single = format!("\n{indent}");
        let message = format!("Single newline expected {position}");
        if emitter.emit(tree.start(space), message) {
            tree.replace_text_with(space, &single);
        }
    }
}

impl Rule for SpacingAroundAngleBracketsRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[TYPE_PARAMETER_LIST, TYPE_ARGUMENT_LIST])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_any_kind(node, &[TYPE_PARAMETER_LIST, TYPE_ARGUMENT_LIST]) {
            return Ok(());
        }
        if let Some(bracket) = tree.first(node) {
            remove_space_before_opening(tree, bracket, emitter);
            let space = tree.next_leaf(bracket);
            check_inner_space(tree, space, "after '<'", emitter);
        }
        if let Some(bracket) = tree.last(node) {
            let space = tree.prev_leaf(bracket);
            check_inner_space(tree, space, "before '>'", emitter);
        }
        Ok(())
    }
}
