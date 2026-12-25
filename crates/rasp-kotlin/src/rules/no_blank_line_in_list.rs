use super::no_blank_line_before_rbrace::without_blank_lines;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    CLASS_BODY, Kind, KindSet, SUPER_TYPE_LIST, TYPE_ARGUMENT_LIST, TYPE_CONSTRAINT_LIST,
    TYPE_PARAMETER_LIST, VALUE_ARGUMENT_LIST, VALUE_PARAMETER_LIST, WHITE_SPACE,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoBlankLineInListRule;

fn list_kind(tree: &Tree, node: Option<Node>) -> Option<Kind> {
    node.map(|node| tree.kind(node)).filter(|kind| {
        matches!(
            *kind,
            SUPER_TYPE_LIST
                | TYPE_ARGUMENT_LIST
                | TYPE_CONSTRAINT_LIST
                | TYPE_PARAMETER_LIST
                | VALUE_ARGUMENT_LIST
                | VALUE_PARAMETER_LIST
        )
    })
}

fn visit_white_space(
    tree: &mut Tree,
    node: Node,
    list: Kind,
    single_space: bool,
    emitter: &mut Emitter,
) {
    let Some(text) = without_blank_lines(tree, node) else {
        return;
    };
    let message = format!(
        "Unexpected blank line(s) in {}",
        list.name().to_lowercase().replace('_', " ")
    );
    if emitter.emit(tree.start(node) + 1, message) {
        tree.replace_text_with(node, if single_space { " " } else { &text });
    }
}

impl Rule for NoBlankLineInListRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != WHITE_SPACE {
            return Ok(());
        }
        if let Some(list) = list_kind(tree, tree.parent(node)) {
            visit_white_space(tree, node, list, false, emitter);
        }
        if let Some(list) = list_kind(tree, tree.next(node)) {
            visit_white_space(tree, node, list, list == TYPE_CONSTRAINT_LIST, emitter);
        }
        if let Some(list) = list_kind(tree, tree.prev(node)) {
            let single_space = tree.is_kind(tree.next(node), CLASS_BODY);
            visit_white_space(tree, node, list, single_space, emitter);
        }
        Ok(())
    }
}
