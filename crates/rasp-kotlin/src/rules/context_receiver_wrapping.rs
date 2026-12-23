use super::function_signature::{child_indent, indent_length};
use crate::config::{Config, IndentConfig};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    CONTEXT_PARAMETER_LIST, CONTEXT_RECEIVER, FUNCTION_TYPE, GT, Kind, KindSet, PROPERTY, RPAR,
    TYPE_ARGUMENT_LIST, TYPE_PROJECTION, TYPE_REFERENCE, VALUE_PARAMETER, VALUE_PARAMETER_LIST,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct ContextReceiverWrappingRule {
    wrapping: Option<ContextWrapping>,
}

pub(super) struct ContextKind {
    pub(super) element: Kind,
    pub(super) after_list: &'static str,
    pub(super) before_element: &'static str,
    pub(super) before_type: &'static str,
}

const RECEIVER: ContextKind = ContextKind {
    element: CONTEXT_RECEIVER,
    after_list: "Expected a newline after the context receiver",
    before_element: "Newline expected before context receiver as max line length is violated",
    before_type: "Newline expected before context receiver type projection as max line length is violated",
};

pub(super) struct ContextWrapping {
    indent: IndentConfig,
    max_line_length: usize,
}

pub(super) fn parent_of_function_type(tree: &Tree, list: Node) -> Option<Node> {
    tree.parent(list)
        .filter(|parent| tree.kind(*parent) == FUNCTION_TYPE)
        .and_then(|function| tree.parent(function))
        .filter(|parent| tree.kind(*parent) == TYPE_REFERENCE)
        .and_then(|reference| tree.parent(reference))
}

fn is_type_of_parameter_or_property(tree: &Tree, list: Node) -> bool {
    parent_of_function_type(tree, list).is_some_and(|parent| match tree.kind(parent) {
        PROPERTY => true,
        VALUE_PARAMETER => tree.is_kind(tree.parent(parent), VALUE_PARAMETER_LIST),
        _ => false,
    })
}

fn children_of_kind(tree: &Tree, node: Node, kind: Kind) -> Vec<Node> {
    tree.children(node)
        .filter(|child| tree.kind(*child) == kind)
        .collect()
}

impl ContextWrapping {
    pub(super) fn new(config: &Config) -> Self {
        Self {
            indent: config.indent_config(),
            max_line_length: config.max_line_length(),
        }
    }

    fn exceeds_line(&self, tree: &Tree, node: Node, measured: Node) -> bool {
        !tree.text_contains(measured, '\n')
            && indent_length(tree, node) + tree.len(measured) > self.max_line_length
            && tree.has_no_max_line_length_suppression(node)
    }

    pub(super) fn break_after_list(
        tree: &mut Tree,
        list: Node,
        kind: &ContextKind,
        emitter: &mut Emitter,
    ) -> Flow {
        let last = tree.last_child_leaf_or_self(list);
        let next = tree
            .next_leaf_where(last, |leaf| {
                !tree.is_white_space_without_newline(leaf) && !tree.is_part_of_comment(leaf)
            })
            .filter(|leaf| !tree.is_white_space_with_newline(*leaf));
        if let Some(next) = next
            && emitter.emit(tree.start(next), kind.after_list)
        {
            let parent = tree.parent(list).or_crash()?;
            let indent = tree.indent(parent);
            tree.upsert_white_space_before(next, &indent);
        }
        Ok(())
    }

    pub(super) fn wrap_list(
        &self,
        tree: &mut Tree,
        list: Node,
        kind: &ContextKind,
        emitter: &mut Emitter,
    ) {
        if !self.exceeds_line(tree, list, list) {
            return;
        }
        for element in children_of_kind(tree, list, kind.element) {
            if emitter.emit(tree.start(element), kind.before_element)
                && let Some(previous) = tree.prev_leaf(element)
            {
                let indent = child_indent(tree, &self.indent, list);
                tree.upsert_white_space_after(previous, &indent);
            }
        }
        if let Some(closing) = tree.find_child(list, RPAR)
            && emitter.emit(
                tree.start(closing),
                "Newline expected before closing parenthesis as max line length is violated",
            )
        {
            let indent = tree.indent(list);
            tree.upsert_white_space_before(closing, &indent);
        }
    }

    pub(super) fn wrap_type_arguments(
        &self,
        tree: &mut Tree,
        arguments: Node,
        kind: &ContextKind,
        emitter: &mut Emitter,
    ) {
        if !tree
            .parent(arguments)
            .is_some_and(|parent| self.exceeds_line(tree, arguments, parent))
        {
            return;
        }
        for projection in children_of_kind(tree, arguments, TYPE_PROJECTION) {
            if emitter.emit(tree.start(projection), kind.before_type) {
                let indent = child_indent(tree, &self.indent, arguments);
                tree.upsert_white_space_before(projection, &indent);
            }
        }
        if let Some(closing) = tree.find_child(arguments, GT)
            && emitter.emit(
                tree.start(closing),
                "Newline expected before closing angle bracket as max line length is violated",
            )
        {
            let indent = child_indent(tree, &self.indent, arguments);
            tree.upsert_white_space_before(closing, &indent);
        }
    }
}

impl Rule for ContextReceiverWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[CONTEXT_PARAMETER_LIST, TYPE_ARGUMENT_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.wrapping = Some(ContextWrapping::new(config));
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let wrapping = self.wrapping.as_ref().or_crash()?;
        match tree.kind(node) {
            CONTEXT_PARAMETER_LIST if tree.has_child(node, CONTEXT_RECEIVER) => {
                if !is_type_of_parameter_or_property(tree, node) {
                    ContextWrapping::break_after_list(tree, node, &RECEIVER, emitter)?;
                }
                wrapping.wrap_list(tree, node, &RECEIVER, emitter);
            }
            TYPE_ARGUMENT_LIST if tree.is_part_of(node, CONTEXT_RECEIVER) => {
                wrapping.wrap_type_arguments(tree, node, &RECEIVER, emitter);
            }
            _ => {}
        }
        Ok(())
    }
}
