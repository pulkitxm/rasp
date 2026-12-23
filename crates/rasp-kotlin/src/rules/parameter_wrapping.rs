use super::function_signature::{child_indent, indent_length};
use crate::config::{Config, IndentConfig, MAX_LINE_LENGTH_OFF};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    CALL_EXPRESSION, COLON, COMMA, EQ, IDENTIFIER, Kind, KindSet, REGULAR_STRING_PART,
    TYPE_REFERENCE, VALUE_PARAMETER, WHITE_SPACE,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct ParameterWrappingRule {
    wrapping: Option<DeclarationWrapping>,
}

pub(super) struct DeclarationWrapping {
    indent: IndentConfig,
    max_line_length: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Declaration {
    Parameter,
    Property,
}

fn first_node_on_line_of_identifier(tree: &Tree, declaration: Node) -> Node {
    let first = tree.first_child_leaf_or_self(declaration);
    tree.find_child(declaration, IDENTIFIER)
        .and_then(|identifier| {
            tree.leaves_before_including_self(identifier).find(|leaf| {
                *leaf == first || tree.is_white_space_with_newline(tree.prev_leaf(*leaf))
            })
        })
        .unwrap_or(declaration)
}

impl Declaration {
    fn is_newline(self, tree: &Tree, leaf: Node) -> bool {
        let kind = tree.kind(leaf);
        (kind == WHITE_SPACE || (self == Self::Property && kind == REGULAR_STRING_PART))
            && tree.text_contains(leaf, '\n')
    }

    fn length_until(self, tree: &Tree, from: Node, child: Node) -> usize {
        let last = tree.last_child_leaf_or_self(child);
        let stop = if self == Self::Parameter {
            tree.next_code_leaf(last)
                .filter(|leaf| tree.kind(*leaf) == COMMA)
                .unwrap_or(last)
        } else {
            last
        };
        tree.leaves_including_self(from)
            .take_while(|leaf| !self.is_newline(tree, *leaf) && tree.prev_leaf(*leaf) != Some(stop))
            .map(|leaf| tree.len(leaf))
            .sum()
    }
}

impl DeclarationWrapping {
    pub(super) fn new(config: &Config) -> Self {
        Self {
            indent: config.indent_config(),
            max_line_length: config.max_line_length(),
        }
    }

    pub(super) fn visit(
        &self,
        tree: &mut Tree,
        node: Node,
        declaration: Declaration,
        children: &[Kind],
        emitter: &mut Emitter,
    ) -> Flow {
        if self.max_line_length == MAX_LINE_LENGTH_OFF {
            return Ok(());
        }
        let from = first_node_on_line_of_identifier(tree, node);
        let too_long = children
            .iter()
            .filter_map(|kind| tree.find_child(node, *kind))
            .find(|child| {
                indent_length(tree, node) + declaration.length_until(tree, from, *child)
                    > self.max_line_length
                    && tree.has_no_max_line_length_suppression(*child)
            });
        if let Some(child) = too_long {
            self.wrap(tree, child, declaration, emitter);
        }
        Ok(())
    }

    fn wrap(&self, tree: &mut Tree, child: Node, declaration: Declaration, emitter: &mut Emitter) {
        let start = tree.start(child);
        if matches!(tree.kind(child), COLON | EQ) {
            let message = format!("Missing newline after '{}'", tree.text(child));
            if emitter.emit(start + 1, message) {
                let indent = child_indent(tree, &self.indent, child);
                tree.upsert_white_space_after(child, &indent);
            }
            return;
        }
        let message = format!("Missing newline before '{}'", tree.text(child));
        if emitter.emit(start.saturating_sub(1), message) {
            let indent = match declaration {
                Declaration::Parameter => tree.indent(child),
                Declaration::Property => child_indent(tree, &self.indent, child),
            };
            tree.upsert_white_space_before(child, &indent);
        }
    }
}

impl Rule for ParameterWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[VALUE_PARAMETER])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.wrapping = Some(DeclarationWrapping::new(config));
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != VALUE_PARAMETER {
            return Ok(());
        }
        self.wrapping.as_ref().or_crash()?.visit(
            tree,
            node,
            Declaration::Parameter,
            &[COLON, TYPE_REFERENCE, EQ, CALL_EXPRESSION],
            emitter,
        )
    }
}
