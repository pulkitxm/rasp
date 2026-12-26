use super::binary_expression_wrapping::Layout;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    ANDAND, BINARY_EXPRESSION, DIV, EOL_COMMENT, Kind, KindSet, MINUS, MUL, OPERATION_REFERENCE,
    OROR, PLUS,
};
use crate::tree::{Node, Tree};

const WRAPPABLE_OPERATORS: &[Kind] = &[ANDAND, OROR, PLUS, MINUS, MUL, DIV];

#[derive(Default)]
pub struct ExpressionOperandWrappingRule {
    layout: Layout,
}

fn wrappable_operation(tree: &Tree, node: Node) -> Option<Node> {
    if tree.kind(node) != BINARY_EXPRESSION {
        return None;
    }
    tree.find_child(node, OPERATION_REFERENCE)
        .filter(|operation| tree.is_any_kind(tree.first(*operation), WRAPPABLE_OPERATORS))
}

fn has_inner_newline(tree: &Tree, operand: Option<Node>) -> bool {
    operand.is_some_and(|operand| {
        tree.descendants(operand)
            .any(|node| tree.is_white_space_with_newline(node))
    })
}

fn is_multiline(tree: &Tree, node: Node) -> bool {
    let mut operands = tree.children(node).filter(|child| tree.is_code(*child));
    let left = operands.next();
    let right = operands.last().or(left);
    has_inner_newline(tree, left)
        || has_inner_newline(tree, right)
        || tree
            .parents(node)
            .take_while(|parent| wrappable_operation(tree, *parent).is_some())
            .any(|parent| {
                tree.children(parent)
                    .any(|child| tree.is_white_space_with_newline(child))
            })
}

impl Rule for ExpressionOperandWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[BINARY_EXPRESSION])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.layout = Layout::new(config);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let Some(operation) = wrappable_operation(tree, node) else {
            return Ok(());
        };
        let space = tree
            .next(operation)
            .filter(|next| tree.is_white_space(*next));
        if tree.is_white_space_with_newline(space)
            || tree.is_kind(space.and_then(|space| tree.next(space)), EOL_COMMENT)
            || !is_multiline(tree, node)
        {
            return Ok(());
        }
        let offset = tree.end(operation) + space.map_or(0, |space| tree.len(space));
        if emitter.emit(
            offset,
            "Newline expected before operand in multiline expression",
        ) {
            let indent = self.layout.sibling_indent(tree, node)?;
            tree.upsert_white_space_after(operation, &indent);
        }
        Ok(())
    }
}
