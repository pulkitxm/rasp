use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANNOTATION_ENTRY, ARROW, BLOCK, CLASS, CLASS_BODY, ENUM_KEYWORD, FUNCTION_LITERAL, KindSet,
    LBRACE, MODIFIER_LIST, RBRACE, VALUE_PARAMETER_LIST, WHEN,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct StatementWrappingRule {
    indent: String,
}

impl Rule for StatementWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[BLOCK, CLASS_BODY, WHEN])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        match tree.kind(node) {
            BLOCK => {
                let literal = tree
                    .parent(node)
                    .filter(|parent| tree.kind(*parent) == FUNCTION_LITERAL);
                self.visit_block(tree, literal.unwrap_or(node), emitter)
            }
            CLASS_BODY | WHEN => self.visit_block(tree, node, emitter),
            _ => Ok(()),
        }
    }
}

impl StatementWrappingRule {
    fn visit_block(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let Some(brace) = tree.find_child(node, LBRACE) else {
            return Ok(());
        };
        if tree.is_kind(tree.next_code_leaf(brace), RBRACE)
            || is_single_statement_lambda(tree, node)
            || is_single_line_enum(tree, tree.parent(node).or_crash()?)?
        {
            return Ok(());
        }
        let has_parameters =
            tree.kind(node) == FUNCTION_LITERAL && tree.has_child(node, VALUE_PARAMETER_LIST);
        let start = if has_parameters {
            tree.find_child(node, ARROW)
        } else {
            Some(brace)
        };
        let Some(start) = start else {
            return Ok(());
        };
        self.wrap_first_statement(tree, node, start, emitter)?;
        wrap_closing_brace(tree, node, emitter)
    }

    fn wrap_first_statement(
        &self,
        tree: &mut Tree,
        node: Node,
        start: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        let Some(next) = tree
            .next_code_leaf(start)
            .filter(|next| tree.no_newline_in_closed_range(start, *next))
        else {
            return Ok(());
        };
        let message = format!("Missing newline after '{}'", tree.leaf_text(start));
        if emitter.emit(tree.start(next), message) {
            let anchor = if tree.kind(node) == WHEN {
                start
            } else {
                tree.parent(start).or_crash()?
            };
            let indent = tree.indent(anchor) + &self.indent;
            tree.upsert_white_space_after(start, &indent);
        }
        Ok(())
    }
}

fn wrap_closing_brace(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    let Some(brace) = tree.find_child(node, RBRACE) else {
        return Ok(());
    };
    let missing = tree
        .prev_code_leaf(brace)
        .is_some_and(|previous| tree.no_newline_in_closed_range(previous, brace));
    if missing && emitter.emit(tree.start(brace), "Missing newline before '}'") {
        let indent = tree.indent(tree.parent(brace).or_crash()?);
        tree.upsert_white_space_before(brace, &indent);
    }
    Ok(())
}

fn is_single_statement_lambda(tree: &Tree, node: Node) -> bool {
    tree.kind(node) == FUNCTION_LITERAL
        && !tree.text_contains(node, '\n')
        && tree.find_child(node, BLOCK).is_some_and(|block| {
            tree.children(block)
                .filter(|child| !tree.is_any_kind(*child, &[VALUE_PARAMETER_LIST, ARROW]))
                .nth(1)
                .is_none()
        })
}

fn is_single_line_enum(tree: &Tree, node: Node) -> Flow<bool> {
    if tree.kind(node) != CLASS || !tree.has_modifier(node, ENUM_KEYWORD) {
        return Ok(false);
    }
    let first = tree
        .find_child(node, MODIFIER_LIST)
        .and_then(|modifiers| {
            tree.children(modifiers)
                .find(|child| tree.kind(*child) != ANNOTATION_ENTRY && !tree.is_white_space(*child))
        })
        .or_crash()?;
    Ok(tree.no_newline_in_closed_range(
        tree.first_child_leaf_or_self(first),
        tree.last_child_leaf_or_self(node),
    ))
}
