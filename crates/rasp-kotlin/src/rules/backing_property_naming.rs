use std::collections::HashMap;

use super::class_naming::is_camel_case;
use super::filename::capitalized;
use crate::config::{CodeStyle, Config};
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    CLASS_BODY, COMPANION_KEYWORD, FUN, IDENTIFIER, KindSet, OBJECT_DECLARATION, OVERRIDE_KEYWORD,
    PRIVATE_KEYWORD, PROPERTY, VALUE_PARAMETER, VALUE_PARAMETER_LIST,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
struct Members {
    properties: HashMap<String, Node>,
    getters: HashMap<String, Node>,
}

#[derive(Default)]
pub struct BackingPropertyNamingRule {
    code_style: CodeStyle,
    version: u64,
    members: HashMap<Node, Members>,
}

impl Members {
    fn of(tree: &Tree, body: Node) -> Self {
        let mut members = Self::default();
        for member in tree.children(body) {
            let named = match tree.kind(member) {
                PROPERTY => &mut members.properties,
                FUN if has_no_parameters(tree, member) => &mut members.getters,
                _ => continue,
            };
            if let Some(identifier) = tree.find_child(member, IDENTIFIER) {
                _ = named
                    .entry(tree.leaf_text(identifier).to_owned())
                    .or_insert(member);
            }
        }
        members
    }
}

fn enclosing_companion(tree: &Tree, body: Node) -> Option<Node> {
    tree.parent(body).filter(|object| {
        tree.kind(*object) == OBJECT_DECLARATION && tree.has_modifier(*object, COMPANION_KEYWORD)
    })
}

fn is_in_private_companion(tree: &Tree, property: Node) -> bool {
    tree.parent(property)
        .and_then(|body| enclosing_companion(tree, body))
        .is_some_and(|companion| tree.has_modifier(companion, PRIVATE_KEYWORD))
}

fn has_no_parameters(tree: &Tree, function: Node) -> bool {
    tree.find_child(function, VALUE_PARAMETER_LIST)
        .is_some_and(|parameters| !tree.has_child(parameters, VALUE_PARAMETER))
}

impl BackingPropertyNamingRule {
    fn correlated_member(&mut self, tree: &Tree, property: Node, name: &str) -> Option<Node> {
        if self.version != tree.version() {
            self.version = tree.version();
            self.members.clear();
        }
        let body = tree.find_parent(property, CLASS_BODY)?;
        let outer = enclosing_companion(tree, body)
            .and_then(|companion| tree.find_parent(companion, CLASS_BODY));
        let bodies = [Some(body), outer];
        for body in bodies.into_iter().flatten() {
            _ = self
                .members
                .entry(body)
                .or_insert_with(|| Members::of(tree, body));
        }
        let find = |member: &dyn Fn(&Members) -> Option<Node>| {
            let known = bodies.iter().flatten();
            known
                .filter_map(|body| self.members.get(body))
                .find_map(member)
        };
        find(&|members| members.properties.get(name).copied()).or_else(|| {
            let getter = format!("get{}", capitalized(name));
            find(&|members| members.getters.get(&getter).copied())
        })
    }
}

impl Rule for BackingPropertyNamingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[PROPERTY])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.code_style = config.code_style;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if emitter.is_fixing() || tree.kind(node) != PROPERTY {
            return Ok(());
        }
        let Some(identifier) = tree.find_child(node, IDENTIFIER) else {
            return Ok(());
        };
        let Some(name) = tree.leaf_text(identifier).strip_prefix('_') else {
            return Ok(());
        };
        if name.is_empty() || tree.has_modifier(node, OVERRIDE_KEYWORD) {
            return Ok(());
        }
        let start = tree.start(identifier);
        if !is_camel_case(name) {
            emitter.report(
                start,
                "Backing property should start with underscore followed by lower camel case",
            );
        }
        if !tree.has_modifier(node, PRIVATE_KEYWORD) && !is_in_private_companion(tree, node) {
            emitter.report(
                start,
                "Backing property not allowed when 'private' modifier is missing",
            );
        }
        match self.correlated_member(tree, node, name) {
            None => emitter.report(
                start,
                "Backing property is only allowed when a matching property or function exists",
            ),
            Some(member)
                if self.code_style != CodeStyle::AndroidStudio
                    && tree.has_modifier(member, PRIVATE_KEYWORD) =>
            {
                emitter.report(
                    start,
                    "Backing property is only allowed when the matching property or function is not private",
                );
            }
            Some(_) => {}
        }
        Ok(())
    }
}
