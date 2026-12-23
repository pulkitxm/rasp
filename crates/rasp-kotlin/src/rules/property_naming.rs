use super::class_naming::{is_camel_case, is_keyword, is_pascal_case, is_upper_snake_case};
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    CLASS_BODY, COMPANION_BLOCK, CONST_KEYWORD, FILE, GET_KEYWORD, IDENTIFIER, KindSet,
    OBJECT_DECLARATION, OVERRIDE_KEYWORD, PROPERTY, PROPERTY_ACCESSOR, VAL_KEYWORD,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct PropertyNamingRule {
    pascal_case_constants: bool,
}

fn has_custom_getter(tree: &Tree, property: Node) -> bool {
    tree.find_child(property, PROPERTY_ACCESSOR)
        .is_some_and(|accessor| tree.has_child(accessor, GET_KEYWORD))
}

fn is_top_level_value(tree: &Tree, property: Node) -> bool {
    tree.is_kind(tree.parent(property), FILE) && tree.has_child(property, VAL_KEYWORD)
}

fn is_object_value(tree: &Tree, property: Node) -> bool {
    tree.parent(property).is_some_and(|body| {
        tree.kind(body) == CLASS_BODY
            && tree.is_any_kind(tree.parent(body), &[OBJECT_DECLARATION, COMPANION_BLOCK])
    }) && tree.has_child(property, VAL_KEYWORD)
        && !tree.has_modifier(property, OVERRIDE_KEYWORD)
}

impl PropertyNamingRule {
    fn constant_violation(&self, name: &str) -> Option<&'static str> {
        let valid = name == "serialVersionUID"
            || if self.pascal_case_constants {
                is_pascal_case(name)
            } else {
                is_upper_snake_case(name)
            };
        (!valid).then_some(if self.pascal_case_constants {
            "Property name should use the pascal case notation when the value can not be changed"
        } else {
            "Property name should use the screaming snake case notation when the value can not be changed"
        })
    }

    fn violation(&self, tree: &Tree, property: Node, name: &str) -> Option<&'static str> {
        if is_keyword(name) {
            return None;
        }
        if tree.has_modifier(property, CONST_KEYWORD) {
            return self.constant_violation(name);
        }
        let valid = is_camel_case(name)
            || name.starts_with('_')
            || has_custom_getter(tree, property)
            || is_top_level_value(tree, property)
            || is_object_value(tree, property);
        (!valid).then_some("Property name should start with a lowercase letter and use camel case")
    }
}

impl Rule for PropertyNamingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[PROPERTY])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.pascal_case_constants = config
            .property("ktlint_property_naming_constant_naming")
            .is_some_and(|value| value.trim().to_uppercase() == "PASCAL_CASE");
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == PROPERTY
            && let Some(identifier) = tree.find_child(node, IDENTIFIER)
            && let Some(message) = self.violation(tree, node, tree.leaf_text(identifier))
        {
            emitter.report(tree.start(identifier), message);
        }
        Ok(())
    }
}
