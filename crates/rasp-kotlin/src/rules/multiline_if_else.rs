use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    BINARY_EXPRESSION, BLOCK, DOT_QUALIFIED_EXPRESSION, ELSE, ELSE_KEYWORD, IF, Kind, KindSet,
    LBRACE, RBRACE, RPAR, THEN,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct MultiLineIfElseRule {
    indent: String,
}

fn append_leaf(tree: &mut Tree, block: Node, kind: Kind, text: &str) {
    let leaf = tree.new_leaf(kind, text);
    tree.append(block, leaf);
}

fn append_space(tree: &mut Tree, block: Node, text: &str) {
    let space = tree.new_white_space(text);
    tree.append(block, space);
}

fn leaves_back_to(tree: &Tree, node: Node, openings: &[Kind]) -> Vec<Node> {
    let mut leaves: Vec<Node> = tree
        .leaves_before(node)
        .take_while(|leaf| !openings.contains(&tree.kind(*leaf)))
        .collect();
    leaves.reverse();
    leaves
}

fn trailing_comments(tree: &Tree, node: Node) -> Vec<Node> {
    let mut leaves: Vec<Node> = tree
        .leaves(node)
        .take_while(|leaf| {
            tree.is_white_space_without_newline(*leaf) || tree.is_part_of_comment(*leaf)
        })
        .collect();
    while leaves
        .last()
        .is_some_and(|leaf| tree.is_white_space_without_newline(*leaf))
    {
        leaves.pop();
    }
    leaves
}

pub(super) fn wrap_in_block(tree: &mut Tree, node: Node, indent: &str, openings: &[Kind]) {
    let before = leaves_back_to(tree, node, openings);
    let after = trailing_comments(tree, node);
    let spaces = before
        .iter()
        .take_while(|leaf| tree.is_white_space(**leaf))
        .count();
    if spaces > 0
        && let Some(space) = before.first()
    {
        tree.replace_text_with(*space, " ");
    }
    let block = tree.new_composite(BLOCK);
    let body = tree.first(node);
    match body {
        Some(body) => tree.replace(body, block),
        None => tree.append(node, block),
    }
    append_leaf(tree, block, LBRACE, "{");
    if body.is_some() {
        let space = format!("{}{indent}", tree.indent(node));
        append_space(tree, block, &space);
    }
    for leaf in before.into_iter().skip(spaces).chain(body).chain(after) {
        tree.append(block, leaf);
    }
    if body.is_some() {
        let space = tree.indent(node);
        append_space(tree, block, &space);
    }
    append_leaf(tree, block, RBRACE, "}");
}

pub(super) fn join_next_code(tree: &mut Tree, node: Node) {
    let next = tree
        .siblings(node)
        .find(|sibling| !tree.is_part_of_comment(*sibling));
    if let Some(next) = next {
        tree.upsert_white_space_before(next, " ");
    }
}

pub(super) fn wrap_branch(tree: &mut Tree, branch: Node, indent: &str) {
    wrap_in_block(tree, branch, indent, &[RPAR, ELSE_KEYWORD]);
    if tree.kind(branch) == THEN {
        join_next_code(tree, branch);
    }
}

fn is_followed_by_expression(tree: &Tree, branch: Node, body: Node) -> bool {
    tree.kind(branch) == ELSE
        && matches!(
            tree.kind(body),
            BINARY_EXPRESSION | DOT_QUALIFIED_EXPRESSION
        )
        && tree.is_kind(tree.first(body), IF)
}

fn is_simple(tree: &Tree, branch: Node, body: Option<Node>) -> Flow<bool> {
    let previous = tree.prev(branch).or_crash()?;
    if tree.text_contains(previous, '\n') {
        return Ok(false);
    }
    if body.is_none_or(|body| tree.kind(body) == IF) {
        return Ok(true);
    }
    Ok(tree.parent(branch).is_some_and(|parent| {
        !tree.text_contains(parent, '\n') && !tree.is_kind(tree.parent(parent), ELSE)
    }))
}

fn needs_block(tree: &Tree, branch: Node) -> Flow<bool> {
    let body = tree.first(branch);
    if body.is_some_and(|body| {
        tree.kind(body) == BLOCK || is_followed_by_expression(tree, branch, body)
    }) {
        return Ok(false);
    }
    Ok(!is_simple(tree, branch, body)?)
}

impl Rule for MultiLineIfElseRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[THEN, ELSE])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !matches!(tree.kind(node), THEN | ELSE) || !needs_block(tree, node)? {
            return Ok(());
        }
        let body = tree.first(node).or_crash()?;
        if emitter.emit(tree.start(body), "Missing { ... }") {
            wrap_branch(tree, node, &self.indent);
        }
        Ok(())
    }
}
