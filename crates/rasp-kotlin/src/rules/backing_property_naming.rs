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
pub struct BackingPropertyNamingRule {
    code_style: CodeStyle,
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

fn has_name(tree: &Tree, declaration: Node, name: &str) -> bool {
    tree.find_child(declaration, IDENTIFIER)
        .is_some_and(|identifier| tree.leaf_text(identifier) == name)
}

fn is_getter(tree: &Tree, node: Node, name: &str) -> bool {
    tree.kind(node) == FUN
        && tree
            .find_child(node, VALUE_PARAMETER_LIST)
            .is_some_and(|parameters| !tree.has_child(parameters, VALUE_PARAMETER))
        && has_name(tree, node, name)
}

fn find_member(tree: &Tree, property: Node, matches: impl Fn(Node) -> bool + Copy) -> Option<Node> {
    let body = tree.find_parent(property, CLASS_BODY)?;
    tree.children(body)
        .find(|member| matches(*member))
        .or_else(|| {
            let companion = enclosing_companion(tree, body)?;
            let outer = tree.find_parent(companion, CLASS_BODY)?;
            tree.children(outer).find(|member| matches(*member))
        })
}

fn correlated_member(tree: &Tree, property: Node, name: &str) -> Option<Node> {
    find_member(tree, property, |member| {
        tree.kind(member) == PROPERTY && has_name(tree, member, name)
    })
    .or_else(|| {
        let getter = format!("get{}", capitalized(name));
        find_member(tree, property, |member| is_getter(tree, member, &getter))
    })
}

impl Rule for BackingPropertyNamingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[PROPERTY])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.code_style = config.code_style;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != PROPERTY {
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
        match correlated_member(tree, node, name) {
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
