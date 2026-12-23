use super::binary_expression_wrapping::{Layout, parent_indent};
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    ARROW, CALL_EXPRESSION, FUNCTION_LITERAL, KindSet, LAMBDA_ARGUMENT, LAMBDA_EXPRESSION, LBRACE,
    LPAR, RBRACE, REFERENCE_EXPRESSION, RPAR, VALUE_ARGUMENT_LIST,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct CallExpressionWrappingRule {
    layout: Layout,
}

impl Rule for CallExpressionWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[CALL_EXPRESSION])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.layout = Layout::new(config);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != CALL_EXPRESSION
            || tree.text_contains(node, '\n')
            || tree.is_part_of_string(node)
        {
            return Ok(());
        }
        let arguments = tree
            .find_child(node, REFERENCE_EXPRESSION)
            .and_then(|reference| {
                tree.siblings(reference)
                    .find(|sibling| tree.kind(*sibling) == VALUE_ARGUMENT_LIST)
            });
        if let Some(arguments) = arguments {
            self.wrap_arguments(tree, arguments, emitter)?;
        }
        if let Some(lambda) = tree.find_child(node, LAMBDA_ARGUMENT) {
            self.wrap_lambda(tree, lambda, emitter)?;
        }
        Ok(())
    }
}

impl CallExpressionWrappingRule {
    fn exceeds(&self, tree: &Tree, node: Node, stop: Node) -> Flow<bool> {
        self.layout
            .exceeds_until(tree, node, Some(tree.last_child_leaf_or_self(stop)))
    }

    fn wrap_arguments(&self, tree: &mut Tree, list: Node, emitter: &mut Emitter) -> Flow {
        if !self.exceeds(tree, list, list)? {
            return Ok(());
        }
        if let Some(lpar) = tree.find_child(list, LPAR)
            && !tree.is_white_space_with_newline(tree.next(lpar))
            && emitter.emit(tree.start(lpar), "Expected new line after '('")
        {
            let indent = self.layout.child_indent(tree, list);
            tree.upsert_white_space_after(lpar, &indent);
        }
        if let Some(rpar) = tree.find_child(list, RPAR)
            && !tree.is_white_space_with_newline(tree.prev(rpar))
            && emitter.emit(tree.start(rpar), "Expected new line before ')'")
        {
            let indent = parent_indent(tree, rpar)?;
            tree.upsert_white_space_before(rpar, &indent);
        }
        Ok(())
    }

    fn wrap_lambda(&self, tree: &mut Tree, argument: Node, emitter: &mut Emitter) -> Flow {
        if !self.exceeds(tree, argument, argument)? {
            return Ok(());
        }
        let Some(literal) = tree
            .find_child(argument, LAMBDA_EXPRESSION)
            .and_then(|lambda| tree.find_child(lambda, FUNCTION_LITERAL))
        else {
            return Ok(());
        };
        let arrow = match tree.find_child(literal, ARROW) {
            Some(arrow) if !self.exceeds(tree, argument, arrow)? => Some(arrow),
            _ => None,
        };
        let (opening, distance, message) = match arrow {
            Some(arrow) => (Some(arrow), 1, "Expected new line after '->'"),
            None => (
                tree.find_child(literal, LBRACE),
                0,
                "Expected new line after '{'",
            ),
        };
        if let Some(opening) = opening
            && !tree.is_white_space_with_newline(tree.next(opening))
            && emitter.emit(tree.start(opening) + distance, message)
        {
            let indent = self.layout.child_indent(tree, literal);
            tree.upsert_white_space_after(opening, &indent);
        }
        if let Some(rbrace) = tree.find_child(literal, RBRACE)
            && !tree.is_white_space_with_newline(tree.prev_leaf(rbrace))
            && emitter.emit(tree.start(rbrace), "Expected new line before '}'")
        {
            let indent = parent_indent(tree, rbrace)?;
            tree.upsert_white_space_before(rbrace, &indent);
        }
        Ok(())
    }
}
