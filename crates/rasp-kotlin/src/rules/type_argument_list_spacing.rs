use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    CALL_EXPRESSION, GT, KindSet, LAMBDA_ARGUMENT, LT, SUPER_EXPRESSION, SUPER_TYPE_LIST,
    TYPE_ARGUMENT_LIST, TYPE_REFERENCE,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct TypeArgumentListSpacingRule {
    indent: String,
}

fn no_white_space_expected(tree: &mut Tree, node: Option<Node>, emitter: &mut Emitter) {
    if let Some(space) = node
        && tree.is_white_space(space)
        && !tree.is_empty(space)
        && emitter.emit(tree.start(space), "No whitespace expected at this position")
    {
        tree.remove(space);
    }
}

fn is_followed_by_lambda(tree: &Tree, node: Node) -> bool {
    tree.find_parent(node, CALL_EXPRESSION)
        .is_some_and(|call| tree.has_child(call, LAMBDA_ARGUMENT))
}

fn check_around(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    let before = tree.prev_leaf(node);
    no_white_space_expected(tree, before, emitter);
    if tree.is_part_of(node, TYPE_REFERENCE) || is_followed_by_lambda(tree, node) {
        return;
    }
    let after = tree.last(node).and_then(|last| tree.next_leaf(last));
    no_white_space_expected(tree, after, emitter);
}

fn newline_expected(tree: &mut Tree, node: Option<Node>, indent: &str, emitter: &mut Emitter) {
    if let Some(space) = node
        && tree.is_white_space_without_newline(space)
        && emitter.emit(tree.start(space), "Expected newline")
    {
        tree.replace_text_with(space, indent);
    }
}

impl TypeArgumentListSpacingRule {
    fn check_inside(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) {
        let indent = tree
            .text_contains(node, '\n')
            .then(|| format!("{}{}", tree.indent(node), self.indent));
        let mut check = |tree: &mut Tree, space: Option<Node>| match &indent {
            Some(indent) => newline_expected(tree, space, indent, emitter),
            None => no_white_space_expected(tree, space, emitter),
        };
        let opening = tree.find_child(node, LT);
        let space = opening.and_then(|bracket| tree.next(bracket));
        check(tree, space);
        let closing = tree.find_child(node, GT);
        let space = closing.and_then(|bracket| tree.prev(bracket));
        check(tree, space);
    }
}

impl Rule for TypeArgumentListSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[TYPE_ARGUMENT_LIST, SUPER_TYPE_LIST, SUPER_EXPRESSION])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        match tree.kind(node) {
            TYPE_ARGUMENT_LIST => {
                check_around(tree, node, emitter);
                self.check_inside(tree, node, emitter);
            }
            SUPER_TYPE_LIST | SUPER_EXPRESSION => self.check_inside(tree, node, emitter),
            _ => {}
        }
        Ok(())
    }
}
