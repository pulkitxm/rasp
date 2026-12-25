/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::rc::Rc;

use super::catalog::Catalog;
use super::library::{Library, Overload, standard_type};
use super::types::Type;
use super::value::Initial;

pub(in super::super) trait Provider {
    fn has_message(&self, name: &str) -> bool;
    fn field(&self, message: &str, name: &str) -> Option<Type>;
    fn enum_value(&self, name: &str) -> Option<i64>;
    fn initial(&self, message: &str, name: &str) -> Initial;
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Meaning {
    Local,
    Variable(Rc<str>),
    Constant(i64),
    Type(Type),
    Function,
}

#[derive(Debug, Clone)]
pub(super) struct Resolved {
    pub(super) ty: Type,
    pub(super) meaning: Meaning,
}

pub(super) struct Scope<'e> {
    pub(super) library: &'e Library,
    pub(super) provider: &'e dyn Provider,
    pub(super) variables: &'e [(&'e str, Type)],
    pub(super) catalog: Catalog,
    pub(super) locals: Vec<(Rc<str>, Type)>,
}

impl Scope<'_> {
    fn local(&self, name: &str) -> Option<&Type> {
        self.locals
            .iter()
            .rev()
            .find(|local| &*local.0 == name)
            .map(|local| &local.1)
    }

    fn global(&self, name: &str) -> Option<Resolved> {
        let name = name.strip_prefix('.').unwrap_or(name);
        if let Some((known, ty)) = self.variables.iter().find(|variable| variable.0 == name) {
            return Some(Resolved {
                ty: ty.clone(),
                meaning: Meaning::Variable((*known).into()),
            });
        }
        if let Some(ty) = self.type_named(name) {
            return Some(Resolved {
                ty: Type::type_of(ty.clone()),
                meaning: Meaning::Type(ty),
            });
        }
        let value = self.provider.enum_value(name)?;
        let ty = Type::named("int")?;
        Some(Resolved {
            ty,
            meaning: Meaning::Constant(value),
        })
    }

    pub(super) fn type_named(&self, name: &str) -> Option<Type> {
        let name = name.strip_prefix('.').unwrap_or(name);
        standard_type(name).or_else(|| self.provider.has_message(name).then(|| Type::object(name)))
    }

    pub(super) fn resolve(&self, names: &[Rc<str>]) -> Option<Resolved> {
        let first = names.first()?;
        if let Some(ty) = self.local(first) {
            let resolved = Resolved {
                ty: ty.clone(),
                meaning: Meaning::Local,
            };
            return (names.len() == 1).then_some(resolved);
        }
        self.global(&names.join("."))
    }

    pub(super) fn function(&self, name: &str) -> Option<&[Overload]> {
        self.library.find(name)
    }

    pub(super) fn knows_prefix(&self, names: &[Rc<str>]) -> bool {
        (1..=names.len()).any(|size| {
            names
                .get(..size)
                .is_some_and(|prefix| self.resolve(prefix).is_some())
        })
    }

    pub(super) fn field(&self, message: &str, name: &str) -> Result<Type, String> {
        if !self.provider.has_message(message) {
            return Err(format!("unexpected failed resolution of '{message}'"));
        }
        self.provider
            .field(message, name)
            .ok_or_else(|| format!("undefined field '{name}'"))
    }
}
