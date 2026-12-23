use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    CLASS, CLASS_BODY, CONSTRUCTOR_KEYWORD, EQ, FUN, GT, Kind, KindSet, LT, PRIMARY_CONSTRUCTOR,
    PROPERTY, TYPE_PARAMETER_LIST, TYPEALIAS,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct TypeParameterListSpacingRule {
    indent: String,
}

fn remove_space(tree: &mut Tree, node: Option<Node>, emitter: &mut Emitter) {
    if let Some(space) = node
        && tree.is_white_space(space)
        && !tree.is_empty(space)
        && emitter.emit(tree.start(space), "No whitespace expected")
    {
        tree.remove(space);
    }
}

fn single_space_expected(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    if tree.is_white_space(node) && tree.leaf_text(node) == " " {
        return;
    }
    if tree.is_white_space_with_newline(node) {
        if emitter.emit(
            tree.start(node),
            "Expected a single space instead of newline",
        ) {
            tree.replace_text_with(node, " ");
        }
    } else if emitter.emit(tree.start(node), "Expected a single space") {
        tree.upsert_white_space_before(node, " ");
    }
}

fn space_before(tree: &Tree, node: Node, kind: Kind) -> Option<(Node, Node)> {
    let space = tree
        .next(node)
        .filter(|space| tree.is_white_space(*space))?;
    tree.next_code_sibling(space)
        .filter(|sibling| tree.kind(*sibling) == kind)
        .map(|sibling| (space, sibling))
}

fn check_before_constructor(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    let Some((space, constructor)) = space_before(tree, node, PRIMARY_CONSTRUCTOR) else {
        return;
    };
    if !tree.has_child(constructor, CONSTRUCTOR_KEYWORD) {
        remove_space(tree, Some(space), emitter);
    } else if !tree.is_white_space_with_newline(space) {
        single_space_expected(tree, space, emitter);
    }
}

fn check_name_and_next(tree: &mut Tree, node: Node, next: Kind, emitter: &mut Emitter) {
    let before = tree.prev(node);
    remove_space(tree, before, emitter);
    if next == CLASS_BODY {
        check_before_constructor(tree, node, emitter);
    }
    if let Some((space, _)) = space_before(tree, node, next) {
        single_space_expected(tree, space, emitter);
    }
}

fn check_function_or_property(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    if let Some(leaf) = tree.prev_leaf(node) {
        let target = if tree.is_white_space(leaf) {
            leaf
        } else {
            tree.first(node).or_crash()?
        };
        single_space_expected(tree, target, emitter);
    }
    let last = tree.last(node).or_crash()?;
    if let Some(leaf) = tree.next_leaf(last) {
        single_space_expected(tree, leaf, emitter);
    }
    Ok(())
}

impl TypeParameterListSpacingRule {
    fn check_inner_space(
        &self,
        tree: &mut Tree,
        node: Node,
        space: Option<Node>,
        emitter: &mut Emitter,
    ) {
        if !tree.text_contains(node, '\n') {
            remove_space(tree, space, emitter);
            return;
        }
        if let Some(space) = space
            && tree.is_white_space_without_newline(space)
            && emitter.emit(tree.start(space), "Expected a newline")
        {
            let indent = format!("{}{}", tree.indent(node), self.indent);
            tree.replace_text_with(space, &indent);
        }
    }
}

impl Rule for TypeParameterListSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[TYPE_PARAMETER_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != TYPE_PARAMETER_LIST {
            return Ok(());
        }
        match tree.parent(node).map(|parent| tree.kind(parent)) {
            Some(CLASS) => check_name_and_next(tree, node, CLASS_BODY, emitter),
            Some(TYPEALIAS) => check_name_and_next(tree, node, EQ, emitter),
            Some(FUN | PROPERTY) => check_function_or_property(tree, node, emitter)?,
            _ => {}
        }
        let opening = tree.find_child(node, LT);
        let space = opening.and_then(|bracket| tree.next(bracket));
        self.check_inner_space(tree, node, space, emitter);
        let closing = tree.find_child(node, GT);
        let space = closing.and_then(|bracket| tree.prev(bracket));
        self.check_inner_space(tree, node, space, emitter);
        Ok(())
    }
}
