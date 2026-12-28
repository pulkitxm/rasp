use super::context_receiver_wrapping::{ContextKind, ContextWrapping, parent_of_function_type};
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    CONTEXT_PARAMETER_LIST, CONTEXT_RECEIVER, FUN, KindSet, TYPE_ARGUMENT_LIST, VALUE_PARAMETER,
    VALUE_PARAMETER_LIST,
};
use crate::tree::{Node, Tree};

const PARAMETER: ContextKind = ContextKind {
    element: VALUE_PARAMETER,
    after_list: "Expected a newline after the context parameter",
    before_element: "Newline expected before context parameter as max line length is violated",
    before_type: "Newline expected before context parameter type projection as max line length is violated",
};

#[derive(Default)]
pub struct ContextParameterListWrappingRule {
    wrapping: Option<ContextWrapping>,
}

fn is_type_of_function_parameter(tree: &Tree, list: Node) -> bool {
    parent_of_function_type(tree, list)
        .filter(|parent| tree.kind(*parent) == VALUE_PARAMETER)
        .and_then(|parameter| tree.parent(parameter))
        .filter(|parent| tree.kind(*parent) == VALUE_PARAMETER_LIST)
        .is_some_and(|parameters| tree.is_kind(tree.parent(parameters), FUN))
}

impl Rule for ContextParameterListWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[CONTEXT_PARAMETER_LIST, TYPE_ARGUMENT_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.wrapping = Some(ContextWrapping::new(config));
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let kind = tree.kind(node);
        if !matches!(kind, CONTEXT_PARAMETER_LIST | TYPE_ARGUMENT_LIST)
            || !tree.is_part_of(node, CONTEXT_PARAMETER_LIST)
            || tree.has_child(node, CONTEXT_RECEIVER)
        {
            return Ok(());
        }
        let wrapping = self.wrapping.as_ref().or_crash()?;
        if kind == TYPE_ARGUMENT_LIST {
            wrapping.wrap_type_arguments(tree, node, &PARAMETER, emitter);
            return Ok(());
        }
        if !is_type_of_function_parameter(tree, node) {
            ContextWrapping::break_after_list(tree, node, &PARAMETER, emitter)?;
        }
        wrapping.wrap_list(tree, node, &PARAMETER, emitter);
        Ok(())
    }
}
