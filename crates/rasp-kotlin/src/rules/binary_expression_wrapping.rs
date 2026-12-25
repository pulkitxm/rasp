use crate::config::{Config, IndentConfig};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    BINARY_EXPRESSION, CALL_EXPRESSION, CONDITION, ELVIS, EQ, FUN, FUNCTION_LITERAL, KindSet,
    LAMBDA_ARGUMENT, LAMBDA_EXPRESSION, LBRACE, LONG_STRING_TEMPLATE_ENTRY, OPERATION_REFERENCE,
    PROPERTY, RBRACE, VALUE_ARGUMENT,
};
use crate::lines::Until;
use crate::tree::{Node, Tree};

#[derive(Default)]
pub(super) struct Layout {
    indent: String,
    pub(super) disabled: bool,
    max_line_length: usize,
}

impl Layout {
    pub(super) fn new(config: &Config) -> Self {
        let IndentConfig {
            indent, disabled, ..
        } = config.indent_config();
        Self {
            indent,
            disabled,
            max_line_length: config.max_line_length(),
        }
    }

    pub(super) fn child_indent(&self, tree: &Tree, node: Node) -> String {
        let mut indent = tree.indent(node);
        indent.push_str(&self.indent);
        indent
    }

    pub(super) fn sibling_indent(&self, tree: &Tree, node: Node) -> Flow<String> {
        Ok(self.child_indent(tree, tree.parent(node).or_crash()?))
    }

    pub(super) const fn exceeded_by(&self, length: usize) -> bool {
        length > self.max_line_length
    }

    pub(super) fn exceeds_until(&self, tree: &Tree, node: Node, stop: Option<Node>) -> Flow<bool> {
        Ok(
            tree.exceeds_line(node, Until::Leaf(stop), false, self.max_line_length)?
                && tree.has_no_max_line_length_suppression(node),
        )
    }

    fn exceeds_through(&self, tree: &Tree, node: Node) -> Flow<bool> {
        self.exceeds_until(tree, node, Some(tree.last_child_leaf_or_self(node)))
    }

    fn on_exceeding_line(&self, tree: &Tree, node: Node) -> Flow<bool> {
        Ok(
            tree.exceeds_line(node, Until::LineEnd, false, self.max_line_length)?
                && tree.has_no_max_line_length_suppression(node),
        )
    }
}

pub(super) fn parent_indent(tree: &Tree, node: Node) -> Flow<String> {
    Ok(tree.indent(tree.parent(node).or_crash()?))
}

pub(super) fn line_length_until(tree: &Tree, node: Node, stop: Option<Node>) -> Flow<usize> {
    let leaves = tree
        .drop_trailing_eol_comment(tree.leaves_on_line(node))
        .take_while(|leaf| tree.prev_leaf(*leaf) != stop);
    tree.line_length(leaves)
}

pub(super) fn function_literal_of_lambda_argument(tree: &Tree, call: Node) -> Option<Node> {
    let argument = tree.find_child(call, LAMBDA_ARGUMENT)?;
    let lambda = tree.find_child(argument, LAMBDA_EXPRESSION)?;
    tree.find_child(lambda, FUNCTION_LITERAL)
}

#[derive(Default)]
pub struct BinaryExpressionWrappingRule {
    layout: Layout,
}

impl Rule for BinaryExpressionWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[BINARY_EXPRESSION])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.layout = Layout::new(config);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != BINARY_EXPRESSION {
            return Ok(());
        }
        self.wrap_after_assignment(tree, node, emitter)?;
        self.wrap_value_argument(tree, node, emitter)?;
        self.wrap_left_hand_side_call(tree, node, emitter)?;
        let last = tree.last(node).or_crash()?;
        if self.layout.exceeds_through(tree, last)? || self.is_in_exceeding_condition(tree, node)? {
            self.wrap_at_operation_reference(tree, node, emitter);
        }
        Ok(())
    }
}

impl BinaryExpressionWrappingRule {
    fn wrap_after_assignment(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let parent = tree.parent(node).or_crash()?;
        if !tree.is_any_kind(parent, &[PROPERTY, FUN]) {
            return Ok(());
        }
        let Some(equals) = tree
            .siblings_before(node)
            .find(|sibling| tree.kind(*sibling) == EQ)
        else {
            return Ok(());
        };
        if tree.no_newline_in_closed_range(equals, tree.first_child_leaf_or_self(node))
            && self.layout.on_exceeding_line(tree, node)?
            && emitter.emit(
                tree.start(node),
                "Line is exceeding max line length. Break line between assignment and expression",
            )
        {
            let indent = self.layout.child_indent(tree, node);
            tree.upsert_white_space_before(node, &indent);
        }
        Ok(())
    }

    fn wrap_value_argument(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.is_kind(tree.parent(node), VALUE_ARGUMENT)
            && !tree.is_white_space_with_newline(tree.prev_leaf(node))
            && self.layout.exceeds_through(tree, node)?
            && emitter.emit(
                tree.start(node),
                "Line is exceeding max line length. Break line before expression",
            )
        {
            let indent = self.layout.child_indent(tree, node);
            tree.upsert_white_space_before(node, &indent);
        }
        Ok(())
    }

    fn wrap_left_hand_side_call(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let Some(call) = tree
            .children(node)
            .find(|child| !tree.is_leaf(*child) || !tree.is_code(*child))
            .filter(|child| tree.kind(*child) == CALL_EXPRESSION)
        else {
            return Ok(());
        };
        if !self.layout.exceeds_through(tree, call)? {
            return Ok(());
        }
        let Some(literal) = function_literal_of_lambda_argument(tree, call) else {
            return Ok(());
        };
        if let Some(lbrace) = tree.find_child(literal, LBRACE)
            && emitter.emit(tree.start(lbrace) + 1, "Newline expected after '{'")
        {
            let indent = self.layout.child_indent(tree, literal);
            tree.upsert_white_space_after(lbrace, &indent);
        }
        if let Some(rbrace) = tree.find_child(literal, RBRACE)
            && emitter.emit(tree.start(rbrace), "Newline expected before '}'")
        {
            let indent = self.layout.sibling_indent(tree, node)?;
            tree.upsert_white_space_before(rbrace, &indent);
        }
        Ok(())
    }

    fn is_in_exceeding_condition(&self, tree: &Tree, node: Node) -> Flow<bool> {
        let Some(condition) = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == CONDITION)
        else {
            return Ok(false);
        };
        tree.next_leaf_where(tree.last_child_leaf_or_self(condition), |leaf| {
            tree.is_white_space_with_newline(leaf)
        })
        .and_then(|leaf| tree.prev_leaf(leaf))
        .map_or(Ok(false), |leaf| self.layout.exceeds_through(tree, leaf))
    }

    fn wrap_at_operation_reference(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) {
        let Some(operation) = tree.find_child(node, OPERATION_REFERENCE) else {
            return;
        };
        let next = tree.next(operation);
        if tree.is_white_space_with_newline(next)
            || tree
                .find_parent(operation, LONG_STRING_TEMPLATE_ENTRY)
                .is_some()
        {
            return;
        }
        if tree.is_kind(tree.first(operation), ELVIS) {
            let space = tree.prev_leaf_where(operation, |leaf| tree.is_white_space(leaf));
            if tree.is_white_space_without_newline(space)
                && emitter.emit(
                    tree.start(operation),
                    "Line is exceeding max line length. Break line before '?:'",
                )
            {
                let indent = self.layout.child_indent(tree, operation);
                tree.upsert_white_space_before(operation, &indent);
            }
        } else if let Some(next) = next {
            let message = format!(
                "Line is exceeding max line length. Break line after '{}' in binary expression",
                tree.text(operation)
            );
            if emitter.emit(tree.start(next), message) {
                let indent = self.layout.child_indent(tree, operation);
                tree.upsert_white_space_before(next, &indent);
            }
        }
    }
}
