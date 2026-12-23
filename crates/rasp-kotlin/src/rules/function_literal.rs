use super::binary_expression_wrapping::{Layout, line_length_until, parent_indent};
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ARROW, BLOCK, ELSE, FUNCTION_LITERAL, KindSet, LAMBDA_ARGUMENT, LAMBDA_EXPRESSION, LBRACE,
    RBRACE, THEN, VALUE_PARAMETER, VALUE_PARAMETER_LIST, WHEN_ENTRY,
};
use crate::tree::{Node, Tree};

const LENGTH_AROUND_PARAMETERS: usize = " ".len() + " ->".len();

#[derive(Default)]
pub struct FunctionLiteralRule {
    layout: Layout,
}

impl Rule for FunctionLiteralRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[FUNCTION_LITERAL])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.layout = Layout::new(config);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != FUNCTION_LITERAL || self.layout.disabled {
            return Ok(());
        }
        if let Some(list) = tree.find_child(node, VALUE_PARAMETER_LIST) {
            if tree.has_child(list, VALUE_PARAMETER) {
                self.visit_parameters(tree, node, list, emitter)?;
            } else {
                remove_redundant_arrow(tree, node, emitter)?;
            }
        }
        if let Some(block) = tree.find_child(node, BLOCK) {
            self.visit_block(tree, node, block, emitter)?;
        }
        Ok(())
    }
}

fn remove_redundant_arrow(tree: &mut Tree, literal: Node, emitter: &mut Emitter) -> Flow {
    let Some(arrow) = tree.find_child(literal, ARROW) else {
        return Ok(());
    };
    if !is_branch_of_conditional(tree, arrow)
        || !emitter.emit(
            tree.start(arrow),
            "Arrow is redundant when parameter list is empty",
        )
    {
        return Ok(());
    }
    let lbrace = tree.find_child(literal, LBRACE).or_crash()?;
    let stop = tree.next(arrow);
    let mut current = Some(tree.next(lbrace).or_crash()?);
    while let Some(node) = current.filter(|node| Some(*node) != stop) {
        current = tree.next(node);
        tree.remove(node);
    }
    Ok(())
}

fn is_branch_of_conditional(tree: &Tree, arrow: Node) -> bool {
    tree.find_parent(arrow, LAMBDA_EXPRESSION)
        .and_then(|lambda| tree.parent(lambda))
        .filter(|block| tree.kind(*block) == BLOCK)
        .is_some_and(|block| tree.is_any_kind(tree.parent(block), &[WHEN_ENTRY, THEN, ELSE]))
}

fn is_lambda_argument(tree: &Tree, literal: Node) -> bool {
    tree.parent(literal).is_some_and(|lambda| {
        tree.kind(lambda) == LAMBDA_EXPRESSION && tree.is_kind(tree.parent(lambda), LAMBDA_ARGUMENT)
    })
}

fn single_line_length(tree: &Tree, list: Node) -> usize {
    tree.leaves_in_closed_range(list, list)
        .map(|leaf| {
            if tree.is_white_space(leaf) {
                1
            } else {
                tree.len(leaf)
            }
        })
        .sum()
}

fn join_parameters(tree: &mut Tree, list: Node, emitter: &mut Emitter) {
    let follows_comment = tree
        .siblings_before(list)
        .any(|sibling| tree.is_part_of_comment(sibling));
    let before = tree
        .siblings_before(list)
        .find(|sibling| tree.is_white_space_with_newline(*sibling));
    if let Some(space) = before.filter(|_| !follows_comment)
        && emitter.emit(tree.start(list), "No newline expected before parameter")
    {
        tree.replace_text_with(space, " ");
    }
    let after = tree
        .siblings(list)
        .find(|sibling| tree.is_white_space(*sibling));
    if let Some(space) = after.filter(|space| tree.is_white_space_with_newline(*space))
        && emitter.emit(tree.end(list), "No newline expected after parameter")
    {
        tree.replace_text_with(space, " ");
    }
}

impl FunctionLiteralRule {
    fn visit_parameters(
        &self,
        tree: &mut Tree,
        literal: Node,
        list: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        let multiline = tree.text_contains(list, '\n');
        let parameters = tree
            .children(list)
            .filter(|child| tree.kind(*child) == VALUE_PARAMETER)
            .count();
        if parameters > 1 || self.first_parameter_exceeds(tree, literal, list)? {
            if multiline || self.exceeds_on_opening_line(tree, literal, list)? {
                return self.wrap_parameters(tree, literal, list, emitter);
            }
            join_parameters(tree, list, emitter);
        } else if !multiline {
            join_parameters(tree, list, emitter);
        }
        Ok(())
    }

    fn first_parameter_exceeds(&self, tree: &Tree, literal: Node, list: Node) -> Flow<bool> {
        if !is_lambda_argument(tree, literal) {
            return Ok(false);
        }
        let parameter = tree.find_child(list, VALUE_PARAMETER).or_crash()?;
        let stop = tree.next_leaf_where(tree.last_child_leaf_or_self(parameter), |leaf| {
            !tree.is_white_space_without_newline(leaf) && !tree.is_part_of_comment(leaf)
        });
        self.layout.exceeds_until(tree, list, stop)
    }

    fn exceeds_on_opening_line(&self, tree: &Tree, literal: Node, list: Node) -> Flow<bool> {
        let lbrace = tree.find_child(literal, LBRACE).or_crash()?;
        let length = line_length_until(tree, lbrace, Some(lbrace))?
            + LENGTH_AROUND_PARAMETERS
            + single_line_length(tree, list);
        Ok(self.layout.exceeded_by(length) && tree.has_no_max_line_length_suppression(list))
    }

    fn wrap_parameters(
        &self,
        tree: &mut Tree,
        literal: Node,
        list: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        let parameters: Vec<Node> = tree
            .children(list)
            .filter(|child| tree.kind(*child) == VALUE_PARAMETER)
            .collect();
        for parameter in parameters {
            if tree.is_white_space_without_newline(tree.prev_leaf(parameter))
                && emitter.emit(tree.start(parameter), "Newline expected before parameter")
            {
                let indent = self.layout.child_indent(tree, literal);
                tree.upsert_white_space_before(parameter, &indent);
            }
        }
        if let Some(arrow) = tree.find_child(literal, ARROW) {
            if tree.is_white_space_without_newline(tree.prev_leaf(arrow))
                && emitter.emit(tree.start(arrow), "Newline expected before arrow")
            {
                let indent = self.layout.child_indent(tree, literal);
                tree.upsert_white_space_before(arrow, &indent);
            }
            self.wrap_after_arrow(tree, literal, arrow, emitter);
        }
        if let Some(rbrace) = tree.find_child(literal, RBRACE) {
            wrap_before_closing_brace(tree, rbrace, emitter)?;
        }
        Ok(())
    }

    fn wrap_after_arrow(&self, tree: &mut Tree, literal: Node, arrow: Node, emitter: &mut Emitter) {
        if tree.is_white_space_without_newline(tree.next_leaf(arrow))
            && emitter.emit(tree.end(arrow) - 1, "Newline expected after arrow")
        {
            let indent = self.layout.child_indent(tree, literal);
            tree.upsert_white_space_after(arrow, &indent);
        }
    }

    fn visit_block(
        &self,
        tree: &mut Tree,
        literal: Node,
        block: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        if !tree.text_contains(block, '\n') {
            let rbrace = tree
                .siblings(block)
                .find(|sibling| tree.kind(*sibling) == RBRACE);
            if !self.layout.exceeds_until(tree, block, rbrace)? {
                return Ok(());
            }
        }
        if let Some(previous) = tree.prev_code_sibling(block) {
            if tree.kind(previous) == ARROW {
                self.wrap_after_arrow(tree, literal, previous, emitter);
            } else if tree.kind(previous) == LBRACE {
                self.wrap_after_opening_brace(tree, previous, emitter);
            }
        }
        if let Some(rbrace) = tree
            .next_code_sibling(block)
            .filter(|sibling| tree.kind(*sibling) == RBRACE)
        {
            wrap_before_closing_brace(tree, rbrace, emitter)?;
        }
        Ok(())
    }

    fn wrap_after_opening_brace(&self, tree: &mut Tree, lbrace: Node, emitter: &mut Emitter) {
        if !tree.is_white_space_with_newline(tree.next_leaf(lbrace))
            && emitter.emit(tree.start(lbrace), "Newline expected after opening brace")
        {
            let indent = self.layout.child_indent(tree, lbrace);
            tree.upsert_white_space_after(lbrace, &indent);
        }
    }
}

fn wrap_before_closing_brace(tree: &mut Tree, rbrace: Node, emitter: &mut Emitter) -> Flow {
    if tree.is_white_space_without_newline(tree.prev_leaf(rbrace))
        && emitter.emit(tree.start(rbrace), "Newline expected before closing brace")
    {
        let indent = parent_indent(tree, rbrace)?;
        tree.upsert_white_space_before(rbrace, &indent);
    }
    Ok(())
}
