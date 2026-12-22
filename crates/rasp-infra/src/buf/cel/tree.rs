/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::antlr::Token;

pub(super) type Child = Option<Box<Tree>>;

#[derive(Debug, Clone, Default)]
pub(super) struct Entries {
    pub(super) at: usize,
    pub(super) keys: Vec<Key>,
    pub(super) colons: Vec<Token>,
    pub(super) values: Vec<Child>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Key {
    pub(super) at: usize,
    pub(super) optional: Option<Token>,
    pub(super) value: Child,
    pub(super) name: Name,
}

#[derive(Debug, Clone, Default)]
pub(super) enum Name {
    #[default]
    Unknown,
    Simple(Token),
    Escaped(Token),
}

#[derive(Debug, Clone, Default)]
pub(super) enum Shape {
    #[default]
    Broken,
    Unary,
    Conditional {
        op: Token,
        first: Child,
        yes: Child,
        no: Child,
    },
    Logic {
        and: bool,
        first: Child,
        ops: Vec<Token>,
        rest: Vec<Child>,
    },
    Binary {
        op: Option<Token>,
        left: Child,
        right: Child,
    },
    Prefix {
        not: bool,
        ops: Vec<Token>,
        member: Child,
    },
    Select {
        member: Child,
        op: Option<Token>,
        optional: Option<Token>,
        name: Option<(usize, Name)>,
    },
    MemberCall {
        member: Child,
        name: Option<Token>,
        open: Option<Token>,
        args: Vec<Child>,
    },
    Index {
        member: Child,
        op: Option<Token>,
        optional: Option<Token>,
        index: Child,
    },
    Ident {
        dot: Option<Token>,
        name: Option<Token>,
    },
    Call {
        dot: Option<Token>,
        name: Option<Token>,
        open: Option<Token>,
        args: Vec<Child>,
    },
    List {
        open: Option<Token>,
        items: Vec<Key>,
    },
    Map {
        open: Option<Token>,
        entries: Entries,
    },
    Message {
        dot: Option<Token>,
        names: Vec<Token>,
        open: Option<Token>,
        entries: Entries,
    },
    Literal {
        sign: Option<Token>,
        value: Token,
    },
}

#[derive(Debug, Clone, Default)]
pub(super) struct Tree {
    pub(super) at: usize,
    pub(super) shape: Shape,
}
