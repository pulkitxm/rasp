/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::rc::Rc;

pub(super) type Id = usize;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Constant {
    Null,
    Bool(bool),
    Int(i64),
    Uint(u64),
    Double(f64),
    String(Rc<str>),
    Bytes(Rc<[u8]>),
}

#[derive(Debug, Clone)]
pub(super) struct Expr {
    pub(super) id: Id,
    pub(super) node: Node,
}

#[derive(Debug, Clone)]
pub(super) struct MapEntry {
    pub(super) key: Expr,
    pub(super) value: Expr,
}

#[derive(Debug, Clone)]
pub(super) struct FieldEntry {
    pub(super) id: Id,
    pub(super) name: Rc<str>,
    pub(super) value: Expr,
}

#[derive(Debug, Clone)]
pub(super) struct Fold {
    pub(super) range: Expr,
    pub(super) variable: Rc<str>,
    pub(super) initial: Expr,
    pub(super) condition: Expr,
    pub(super) step: Expr,
    pub(super) result: Expr,
}

#[derive(Debug, Clone)]
pub(super) enum Node {
    Unknown,
    Constant(Constant),
    Ident(Rc<str>),
    Select {
        operand: Box<Expr>,
        field: Rc<str>,
        test: bool,
    },
    Call {
        function: Rc<str>,
        target: Option<Box<Expr>>,
        args: Vec<Expr>,
    },
    List(Vec<Expr>),
    Map(Vec<MapEntry>),
    Struct {
        name: Rc<str>,
        fields: Vec<FieldEntry>,
    },
    Fold(Box<Fold>),
}

pub(super) const ACCUMULATOR: &str = "@result";

#[derive(Debug, Default)]
pub(super) struct Places(Vec<Option<usize>>);

pub(super) const NOWHERE: Id = usize::MAX;

impl Places {
    pub(super) fn add(&mut self, at: Option<usize>) -> Id {
        self.0.push(at);
        self.0.len() - 1
    }

    pub(super) fn get(&self, id: Id) -> Option<usize> {
        self.0.get(id).copied().flatten()
    }

    pub(super) fn remove(&mut self, id: Id) {
        if id != NOWHERE && id + 1 == self.0.len() {
            self.0.pop();
        } else if let Some(place) = self.0.get_mut(id) {
            *place = None;
        }
    }

    pub(super) fn count(&self) -> usize {
        self.0.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Issue {
    pub(super) at: Option<usize>,
    pub(super) message: String,
}

const MAX_ISSUES: usize = 100;

#[derive(Debug, Default)]
pub(super) struct Issues(Vec<Issue>);

impl Issues {
    pub(super) fn add(&mut self, at: Option<usize>, message: impl Into<String>) {
        if self.0.len() < MAX_ISSUES {
            self.0.push(Issue {
                at,
                message: message.into(),
            });
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn sorted(mut self) -> Vec<String> {
        self.0.sort_by_key(|issue| issue.at);
        self.0.into_iter().map(|issue| issue.message).collect()
    }
}
