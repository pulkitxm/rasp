use super::super::naming::declared_at;
use super::content::{is_empty, line_finding};
use super::missing::{class, constant_owner, is_visible};
use super::tree::{Doc, Kind};
use crate::ast::{ClassKind, Data, Flags, Id, Method};
use crate::lint::{File, Finding};
use std::collections::HashSet;

const RULE: &str = "JavadocMethod";

pub(super) fn is_checked(file: &File<'_>, id: Id, method: &Method<'_>) -> bool {
    if !is_visible(file, id, method.modifiers) {
        return false;
    }
    let mut above = file.ancestors(id);
    let is_counted =
        |outer: &Id| class(file, *outer).is_some_and(|outer| outer.kind != ClassKind::Record);
    let Some(parent) = above.find(is_counted) else {
        return false;
    };
    let Some(outer) = class(file, parent) else {
        return false;
    };
    if outer.kind == ClassKind::Implicit {
        return false;
    }
    if !outer.name.is_empty() {
        return is_visible(file, parent, outer.modifiers);
    }
    constant_owner(file, parent)
        .and_then(|owner| class(file, owner).map(|outer| (owner, outer)))
        .is_some_and(|(owner, outer)| is_visible(file, owner, outer.modifiers))
}

fn parameters<'s>(file: &'s File<'_>, id: Id, method: &Method<'s>) -> HashSet<&'s str> {
    let components = file
        .parent(id)
        .and_then(|parent| class(file, parent))
        .filter(|_| method.compact)
        .map_or(&[][..], |record| &record.record_components[..]);
    method
        .params
        .iter()
        .chain(components)
        .filter_map(|param| match file.data(*param) {
            Data::Variable(variable) => Some(variable.name),
            _ => None,
        })
        .collect()
}

fn only_inherits(doc: &Doc<'_>) -> bool {
    let mut inherits = 0;
    let has_others = doc.nodes.iter().enumerate().any(|(index, node)| {
        let is_inherit = node.kind == Kind::Inline && doc.tag(node) == "inheritDoc";
        inherits += usize::from(is_inherit);
        node.kind == Kind::Block
            && match doc.tag(node) {
                "return" => !is_empty(doc, index),
                "param" => doc
                    .children(index)
                    .any(|(_, node)| node.kind == Kind::Argument),
                "throws" | "exception" => true,
                _ => false,
            }
    });
    inherits == 1 && !has_others
}

fn can_inherit(file: &File<'_>, method: &Method<'_>) -> bool {
    let is_own = matches!(file.data(method.modifiers), Data::Modifiers { flags, .. }
        if flags.contains(Flags::STATIC) || flags.contains(Flags::PRIVATE));
    !method.constructor && !is_own
}

pub(super) fn check(
    file: &File<'_>,
    doc: &Doc<'_>,
    id: Id,
    method: &Method<'_>,
    found: &mut Vec<Finding>,
) {
    if only_inherits(doc) && !can_inherit(file, method) {
        let message = "Nothing can be inherited here, write the comment".to_owned();
        found.push(file.token_finding(RULE, declared_at(file, id), message));
    }
    let mut names = HashSet::new();
    names.extend(parameters(file, id, method));
    let mut types = HashSet::new();
    for param in &method.type_params {
        if let Data::TypeParameter { name, .. } = file.data(*param) {
            types.insert(*name);
        }
    }
    let returns = method
        .return_type
        .is_some_and(|ty| !matches!(file.data(ty), Data::PrimitiveType { name: "void" }));
    let is_annotation = file
        .parent(id)
        .and_then(|parent| class(file, parent))
        .is_some_and(|parent| parent.kind == ClassKind::Annotation);
    let mut returned = false;
    for (index, block) in doc.blocks() {
        match doc.tag(block) {
            "return" if !is_empty(doc, index) => {
                if !returns {
                    let message = "This method returns nothing, remove `@return`";
                    found.push(line_finding(file, RULE, block.start, message));
                } else if returned {
                    let message = "Keep only one `@return`".to_owned();
                    found.push(file.finding(RULE, block.start, message));
                }
                returned = true;
            }
            "param" => {
                let argument = doc
                    .children(index)
                    .find(|(_, node)| node.kind == Kind::Argument)
                    .map(|(_, node)| doc.text(node));
                if is_annotation {
                    let message = "An annotation element has no parameters, remove `@param`";
                    found.push(line_finding(file, RULE, block.start, message));
                    continue;
                }
                let Some(argument) = argument else {
                    continue;
                };
                let known = argument
                    .strip_prefix('<')
                    .and_then(|name| name.strip_suffix('>'))
                    .map_or_else(|| names.remove(argument), |name| types.remove(name));
                if !known {
                    let message =
                        format!("There is no parameter `{argument}`, remove this `@param`");
                    found.push(file.finding(RULE, block.start, message));
                }
            }
            _ => {}
        }
    }
}
