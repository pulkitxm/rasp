use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    BLOCK, COLON, EQ, FUN, Kind, KindSet, LABEL_QUALIFIER, LBRACE, RBRACE, RETURN, RETURN_KEYWORD,
    THROW, TYPE_REFERENCE,
};
use crate::tree::{Node, Tree};

const MESSAGE: &str = "Function body should be replaced with body expression";

#[derive(Default)]
pub struct FunctionExpressionBodyRule {
    disabled: bool,
    careful: bool,
}

fn only_statement(tree: &Tree, block: Node, kind: Kind) -> Option<Node> {
    let mut statements = tree.children(block).filter(|child| {
        !matches!(tree.kind(*child), LBRACE | RBRACE) && !tree.is_white_space(*child)
    });
    let statement = statements
        .next()
        .filter(|statement| tree.kind(*statement) == kind)?;
    statements.next().is_none().then_some(statement)
}

fn returned_node(tree: &Tree, block: Node) -> Option<Node> {
    let statement = only_statement(tree, block, RETURN)?;
    let returns = tree
        .leaves_in_closed_range(block, block)
        .filter(|leaf| tree.kind(*leaf) == RETURN_KEYWORD)
        .count();
    if returns > 1 {
        return None;
    }
    let keyword = tree.find_child(statement, RETURN_KEYWORD)?;
    tree.siblings(keyword)
        .find(|sibling| !tree.is_white_space(*sibling))
}

fn has_a_type(tree: &Tree, function: Node) -> bool {
    tree.find_child(function, COLON).is_some_and(|colon| {
        let mut after = tree.siblings(colon);
        let declared = after.find(|sibling| tree.kind(*sibling) == TYPE_REFERENCE);
        declared.is_some_and(|declared| !matches!(&*tree.text(declared), "Unit" | "kotlin.Unit"))
    })
}

fn insert_leaf(tree: &mut Tree, block: Node, kind: Kind, text: &str) {
    let leaf = tree.new_leaf(kind, text);
    tree.insert_before(block, leaf);
}

fn insert_space(tree: &mut Tree, block: Node) {
    let space = tree.new_white_space(" ");
    tree.insert_before(block, space);
}

fn replace_return(tree: &mut Tree, block: Node, expression: Node) {
    insert_leaf(tree, block, EQ, "=");
    let space = tree
        .find_child(block, LBRACE)
        .and_then(|brace| tree.next_leaf(brace))
        .filter(|leaf| tree.is_white_space(*leaf))
        .unwrap_or_else(|| tree.new_white_space(" "));
    tree.insert_before(block, space);
    tree.insert_before(block, expression);
    tree.remove(block);
}

fn insert_unit_type(tree: &mut Tree, block: Node) -> Flow {
    insert_leaf(tree, block, COLON, ":");
    insert_space(tree, block);
    let unit = tree
        .create_from_text("fun foo(): Unit {}")
        .and_then(|snippet| tree.find_child(snippet, FUN))
        .and_then(|function| tree.find_child(function, TYPE_REFERENCE))
        .or_crash()?;
    tree.insert_before(block, unit);
    Ok(())
}

fn replace_throw(tree: &mut Tree, function: Node, block: Node, expression: Node) -> Flow {
    if let Some(space) = tree
        .prev(block)
        .filter(|previous| tree.is_white_space(*previous))
    {
        tree.remove(space);
    }
    if !tree.has_child(function, TYPE_REFERENCE) {
        insert_unit_type(tree, block)?;
    }
    insert_space(tree, block);
    insert_leaf(tree, block, EQ, "=");
    insert_space(tree, block);
    tree.insert_before(block, expression);
    tree.remove(block);
    Ok(())
}

impl Rule for FunctionExpressionBodyRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[BLOCK])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.disabled = config.indent_config().disabled;
        self.careful = config.careful;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if self.disabled {
            emitter.stop();
            return Ok(());
        }
        if tree.kind(node) != BLOCK {
            return Ok(());
        }
        let Some(function) = tree.parent(node).filter(|parent| tree.kind(*parent) == FUN) else {
            return Ok(());
        };
        if let Some(expression) = returned_node(tree, node) {
            let held = self.careful
                && (tree.kind(expression) == LABEL_QUALIFIER || !has_a_type(tree, function));
            if emitter.emit_unless(held, tree.start(node), MESSAGE) {
                replace_return(tree, node, expression);
            }
        } else if let Some(expression) = only_statement(tree, node, THROW)
            && emitter.emit(tree.start(node), MESSAGE)
        {
            replace_throw(tree, function, node, expression)?;
        }
        Ok(())
    }
}
