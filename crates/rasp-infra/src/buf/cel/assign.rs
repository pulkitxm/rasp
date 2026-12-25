/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use super::types::{Kind, Type};
use crate::limit;

#[derive(Debug, Default)]
pub(super) struct Mapping {
    known: HashMap<Rc<str>, Type>,
    undo: Vec<(Rc<str>, Option<Type>)>,
    work: Cell<usize>,
}

fn is_general(first: &Type, second: &Type) -> bool {
    if first.is_dyn() || first.kind() == Kind::Param {
        return true;
    }
    if second.is_dyn() || second.kind() == Kind::Param || first.kind() != second.kind() {
        return false;
    }
    let all = || {
        let pairs = first.params().iter().zip(second.params());
        first.params().len() == second.params().len()
            && pairs
                .into_iter()
                .all(|(left, right)| is_general(left, right))
    };
    match first.kind() {
        Kind::Function => first.name() == second.name() && all(),
        Kind::List | Kind::Map => all(),
        Kind::Type => first.params().is_empty() || (!second.params().is_empty() && all()),
        _ => first == second,
    }
}

pub(super) fn most_general(first: Type, second: Type) -> Type {
    if is_general(&first, &second) {
        first
    } else {
        second
    }
}

fn has_param(ty: &Type) -> bool {
    ty.kind() == Kind::Param || ty.params().iter().any(has_param)
}

fn takes_null(ty: &Type) -> bool {
    matches!(
        ty.kind(),
        Kind::Function | Kind::Struct | Kind::Any | Kind::Duration | Kind::Timestamp | Kind::Null
    ) || ty.is_nullable()
}

const MAX_WORK: usize = 3_000_000;

impl Mapping {
    pub(super) fn spend(&self, work: usize) -> bool {
        self.work.set(self.work.get().saturating_add(work));
        self.is_spent() || limit::step()
    }

    pub(super) fn is_spent(&self) -> bool {
        self.work.get() > MAX_WORK
    }

    pub(super) fn add(&mut self, param: &str, to: Type) {
        let name: Rc<str> = param.into();
        let before = self.known.insert(name.clone(), to);
        self.undo.push((name, before));
    }

    fn find(&self, ty: &Type) -> Option<&Type> {
        if ty.kind() == Kind::Param {
            self.known.get(ty.name())
        } else {
            None
        }
    }

    fn attempt(&mut self, work: impl FnOnce(&mut Self) -> bool) -> bool {
        self.undo.clear();
        let fits = work(self);
        if !fits {
            while let Some((name, before)) = self.undo.pop() {
                match before {
                    Some(ty) => self.known.insert(name, ty),
                    None => self.known.remove(&name),
                };
            }
        }
        fits
    }

    pub(super) fn fits(&mut self, to: &Type, from: &Type) -> bool {
        self.attempt(|this| this.assign(to, from))
    }

    pub(super) fn all_fit(&mut self, to: &[Type], from: &[Type]) -> bool {
        self.attempt(|this| this.assign_all(to, from))
    }

    fn assign_all(&mut self, to: &[Type], from: &[Type]) -> bool {
        to.len() == from.len() && to.iter().zip(from).all(|(to, from)| self.assign(to, from))
    }

    fn assign(&mut self, first: &Type, second: &Type) -> bool {
        if self.spend(1) {
            return true;
        }
        if second.kind() == Kind::Param {
            let (valid, known) = self.bind(first, second);
            if valid {
                return true;
            }
            if known {
                return false;
            }
        }
        if first.kind() == Kind::Param {
            return self.bind(second, first).0;
        }
        let loose = |ty: &Type| ty.is_dyn() || ty.is_error();
        if loose(first) || loose(second) {
            return true;
        }
        match (first.kind(), second.kind()) {
            (Kind::Null, _) => takes_null(second),
            (_, Kind::Null) => takes_null(first),
            (Kind::Type, Kind::Type) => self.assign_types(first, second),
            (Kind::Function | Kind::List | Kind::Map, kind) => {
                first.kind() == kind
                    && first.name() == second.name()
                    && self.assign_all(first.params(), second.params())
            }
            (Kind::Type, _) => false,
            _ => second.accepts(first),
        }
    }

    fn assign_types(&mut self, first: &Type, second: &Type) -> bool {
        match (first.params(), second.params()) {
            ([from], [to]) => !(has_param(from) || has_param(to)) || self.assign(from, to),
            (_, to) => to.is_empty(),
        }
    }

    fn bind(&mut self, ty: &Type, param: &Type) -> (bool, bool) {
        if ty.kind() == Kind::Param && ty == param {
            return (true, true);
        }
        if let Some(found) = self.find(param).cloned() {
            if *ty == found {
                return (true, true);
            }
            if self.assign(ty, &found) {
                let general = most_general(ty.clone(), found);
                if self.is_free(param, &general) {
                    self.add(param.name(), general);
                }
                return (true, true);
            }
            return (false, true);
        }
        if self.is_free(param, ty) {
            self.add(param.name(), ty.clone());
            return (true, false);
        }
        (false, false)
    }

    fn is_free(&self, param: &Type, inside: &Type) -> bool {
        if param == inside || self.spend(1) {
            return false;
        }
        match inside.kind() {
            Kind::Param => self
                .find(inside)
                .is_none_or(|found| self.is_free(param, found)),
            Kind::Function | Kind::List | Kind::Map | Kind::Type => inside
                .params()
                .iter()
                .all(|inner| self.is_free(param, inner)),
            _ => true,
        }
    }

    pub(super) fn substitute(&self, ty: &Type, params_to_dyn: bool) -> Type {
        if self.spend(1) {
            return Type::cut();
        }
        if let Some(found) = self.find(ty) {
            return self.substitute(found, params_to_dyn);
        }
        match ty.kind() {
            Kind::Param if params_to_dyn => Type::simple(Kind::Dyn),
            Kind::Function | Kind::List | Kind::Map | Kind::Type => {
                let inner = ty.params().iter();
                ty.with_params(
                    inner
                        .map(|inner| self.substitute(inner, params_to_dyn))
                        .collect(),
                )
            }
            _ => ty.clone(),
        }
    }
}
