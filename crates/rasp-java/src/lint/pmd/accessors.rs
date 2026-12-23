use super::File;
use super::testing::is_void;
use super::tree;
use super::types::Ty;
use crate::ast::{Class, Id, Method};
use std::collections::HashSet;

#[derive(Debug, Default)]
pub(super) struct Fields(HashSet<String>);

fn folded(name: &str) -> String {
    name.chars()
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .collect()
}

pub(super) fn word_after<'n>(name: &'n str, prefix: &str) -> Option<&'n str> {
    name.strip_prefix(prefix)
        .filter(|rest| rest.chars().next().is_some_and(char::is_uppercase))
}

impl Fields {
    pub(super) fn new(file: &File<'_>, class: &Class<'_>) -> Self {
        let declared = class.record_components.iter().chain(&class.members);
        let names = declared
            .filter_map(|member| tree::variable(file, *member))
            .map(|variable| {
                let name = variable.name;
                let rest = name.strip_prefix("m_").or_else(|| name.strip_prefix('_'));
                folded(rest.unwrap_or(name))
            });
        Self(names.collect())
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains(&folded(name))
    }

    pub(super) fn is_accessor(&self, file: &File<'_>, method: &Method<'_>) -> bool {
        self.is_getter(file, method) || self.is_setter(file, method)
    }

    pub(super) fn is_getter(&self, file: &File<'_>, method: &Method<'_>) -> bool {
        if method.constructor || !method.params.is_empty() || is_void(file, method) {
            return false;
        }
        if let Some(rest) = word_after(method.name, "get") {
            return self.has(rest);
        }
        match word_after(method.name, "is").filter(|_| returns_boolean(file, method)) {
            Some(rest) => self.has(rest),
            None => self.has(method.name),
        }
    }

    pub(super) fn is_setter(&self, file: &File<'_>, method: &Method<'_>) -> bool {
        !method.constructor
            && method.params.len() == 1
            && is_void(file, method)
            && self.has(word_after(method.name, "set").unwrap_or(method.name))
    }
}

fn returns_boolean(file: &File<'_>, method: &Method<'_>) -> bool {
    method
        .return_type
        .is_some_and(|ty: Id| file.types().type_of(ty) == Ty::BOOLEAN)
}
