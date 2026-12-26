use super::binary_expression_wrapping::Layout;
use super::comment_wrapping::starts_trailing_comment;
use crate::config::{CodeStyle, Config};
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    ARRAY_ACCESS_EXPRESSION, ARROW, BINARY_EXPRESSION, BINARY_WITH_TYPE, BLOCK, CALL_EXPRESSION,
    COMMA, DOT_QUALIFIED_EXPRESSION, ELVIS, EQ, FUN, FUNCTION_LITERAL, IF, IS_EXPRESSION, KindSet,
    LAMBDA_EXPRESSION, MUL, OBJECT_LITERAL, OPERATION_REFERENCE, POSTFIX_EXPRESSION,
    PREFIX_EXPRESSION, REFERENCE_EXPRESSION, REGULAR_STRING_PART, RPAR, SAFE_ACCESS_EXPRESSION,
    TRY, VALUE_ARGUMENT, VALUE_ARGUMENT_LIST, VALUE_PARAMETER_LIST, WHEN,
};
use crate::tree::{Node, Tree};

const CHAINABLE_EXPRESSIONS: KindSet = KindSet::new(&[
    ARRAY_ACCESS_EXPRESSION,
    BINARY_WITH_TYPE,
    CALL_EXPRESSION,
    DOT_QUALIFIED_EXPRESSION,
    IF,
    IS_EXPRESSION,
    OBJECT_LITERAL,
    PREFIX_EXPRESSION,
    POSTFIX_EXPRESSION,
    REFERENCE_EXPRESSION,
    SAFE_ACCESS_EXPRESSION,
    TRY,
    WHEN,
]);

#[derive(Default)]
pub struct MultilineExpressionWrappingRule {
    layout: Layout,
    keeps_function_body: bool,
    careful: bool,
}

fn keeps_function_body(config: &Config) -> bool {
    config
        .property("ktlint_function_signature_body_expression_wrapping")
        .map_or(config.code_style != CodeStyle::KtlintOfficial, |value| {
            !matches!(value.trim().to_uppercase().as_str(), "MULTILINE" | "ALWAYS")
        })
}

fn requires_check(tree: &Tree, node: Node) -> bool {
    let parent = tree.parent(node);
    if tree.kind(node) == BINARY_EXPRESSION {
        return !tree.is_kind(parent, BINARY_EXPRESSION);
    }
    CHAINABLE_EXPRESSIONS.contains(tree.kind(node))
        && !parent.is_some_and(|parent| CHAINABLE_EXPRESSIONS.contains(tree.kind(parent)))
        && !(tree.is_kind(parent, VALUE_ARGUMENT) && tree.is_kind(tree.prev_code_leaf(node), MUL))
}

fn contains_newline(tree: &Tree, node: Node) -> bool {
    let last = tree.last_child_leaf_or_self(node);
    tree.leaves_including_self(tree.first_child_leaf_or_self(node))
        .take_while(|leaf| *leaf != last)
        .any(|leaf| {
            tree.is_white_space_with_newline(leaf)
                || (tree.kind(leaf) == REGULAR_STRING_PART
                    && tree.leaf_text(leaf).starts_with('\n'))
        })
}

fn is_first_statement_of_lambda(tree: &Tree, node: Node) -> bool {
    let Some(block) = tree
        .parent(node)
        .filter(|parent| tree.kind(*parent) == BLOCK && tree.first(*parent) == Some(node))
    else {
        return false;
    };
    tree.parent(block).is_some_and(|literal| {
        tree.kind(literal) == FUNCTION_LITERAL
            && tree.is_kind(tree.parent(literal), LAMBDA_EXPRESSION)
    })
}

fn next_leaf_on_same_line(tree: &Tree, node: Node) -> Option<Node> {
    tree.next_leaf_where(tree.last_child_leaf_or_self(node), |leaf| {
        !tree.is_white_space_without_newline(leaf) && !tree.is_part_of_comment(leaf)
    })
    .filter(|leaf| !tree.is_white_space_with_newline(*leaf))
}

impl MultilineExpressionWrappingRule {
    fn is_assigned_value(&self, tree: &Tree, node: Node) -> bool {
        let Some(operator) = tree.prev_code_sibling(node) else {
            return false;
        };
        let in_function = tree.is_kind(tree.parent(operator), FUN);
        match tree.kind(operator) {
            EQ => {}
            OPERATION_REFERENCE if !tree.is_kind(tree.first(operator), ELVIS) => {}
            _ => return false,
        }
        if !in_function {
            return true;
        }
        let follows_multiline_signature = tree
            .prev_code_leaf(operator)
            .filter(|leaf| tree.kind(*leaf) == RPAR)
            .is_some_and(|leaf| tree.is_white_space_with_newline(tree.prev_leaf(leaf)));
        !self.keeps_function_body && !follows_multiline_signature
    }

    fn needs_wrapping(&self, tree: &Tree, node: Node) -> bool {
        self.is_assigned_value(tree, node)
            || is_first_statement_of_lambda(tree, node)
            || tree.is_kind(tree.parent(node), VALUE_ARGUMENT)
            || tree.is_kind(tree.prev_code_leaf(node), ARROW)
    }

    fn wrap(&self, tree: &mut Tree, node: Node) -> Flow {
        let indent = self.layout.sibling_indent(tree, node)?;
        tree.upsert_white_space_before(node, &indent);
        let Some(leaf) = next_leaf_on_same_line(tree, node) else {
            return Ok(());
        };
        let parent = tree.parent(leaf);
        if tree.is_kind(parent, OPERATION_REFERENCE) {
            return Ok(());
        }
        let keeps_comma = tree.kind(leaf) == COMMA
            && tree.is_any_kind(parent, &[VALUE_ARGUMENT_LIST, VALUE_PARAMETER_LIST]);
        let target = if keeps_comma {
            tree.next_leaf(leaf)
        } else {
            Some(leaf)
        };
        if self.careful && starts_trailing_comment(tree, target) {
            return Ok(());
        }
        if let Some(target) = target {
            let indent = self.layout.sibling_indent(tree, node)?;
            tree.upsert_white_space_before(target, &indent);
        }
        Ok(())
    }
}

impl Rule for MultilineExpressionWrappingRule {
    fn kinds(&self) -> KindSet {
        CHAINABLE_EXPRESSIONS.or(KindSet::new(&[BINARY_EXPRESSION]))
    }

    fn before_first_node(&mut self, config: &Config) {
        self.layout = Layout::new(config);
        self.careful = config.careful;
        self.keeps_function_body = keeps_function_body(config);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !requires_check(tree, node)
            || !self.needs_wrapping(tree, node)
            || !contains_newline(tree, node)
        {
            return Ok(());
        }
        let previous = tree.prev_leaf_where(node, |leaf| !tree.is_part_of_comment(leaf));
        if previous.is_some()
            && !tree.is_white_space_with_newline(previous)
            && emitter.emit(
                tree.start(node),
                "A multiline expression should start on a new line",
            )
        {
            self.wrap(tree, node)?;
        }
        Ok(())
    }
}
