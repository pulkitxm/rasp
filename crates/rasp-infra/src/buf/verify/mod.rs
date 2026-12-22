/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod limits;
mod ranges;
mod shape;
mod style;

pub(super) use ranges::{Numbers, fields, is_set};

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use ranges::Held;

use super::eval::{Evaluated, Message};
use super::features::Features;
use super::link::{Found, Issue, Linked, Program, Symbol, SymbolKind};
use super::names::last_name;
use super::unit::{Type, Unit};
use crate::limit;
use crate::proto::{Span, Tokens};

const REQUIRED: &[&str] = &[
    "FileDescriptorProto.options",
    "DescriptorProto.options",
    "FieldDescriptorProto.options",
    "OneofDescriptorProto.options",
    "EnumDescriptorProto.options",
    "EnumValueDescriptorProto.options",
    "ServiceDescriptorProto.options",
    "MethodDescriptorProto.options",
    "FileOptions.java_string_check_utf8",
    "FileOptions.java_multiple_files",
    "FileOptions.optimize_for",
    "MessageOptions.map_entry",
    "FieldOptions.packed",
    "FieldOptions.ctype",
    "FieldOptions.jstype",
    "FieldOptions.lazy",
    "EnumOptions.allow_alias",
    "MessageOptions.message_set_wire_format",
    "FieldDescriptorProto.json_name",
    "FileOptions.deprecated",
    "MessageOptions.deprecated",
    "FieldOptions.deprecated",
    "EnumOptions.deprecated",
    "EnumValueOptions.deprecated",
    "ServiceOptions.deprecated",
    "MethodOptions.deprecated",
];

type Declared<'v> = HashMap<i128, &'v Message>;

pub(super) struct Verifier<'v, 'a> {
    program: &'v Program<'a>,
    links: &'v [Option<Linked<'a>>],
    evaluated: &'v [Option<Evaluated>],
    at: usize,
    unit: &'v Unit<'a>,
    linked: &'v Linked<'a>,
    features: &'v Features<'a>,
    held: RefCell<HashMap<Symbol, Rc<Held>>>,
    declared: HashMap<(Symbol, usize), Declared<'v>>,
    issues: Vec<Issue>,
}

pub(super) fn verify<'a>(
    program: &Program<'a>,
    links: &[Option<Linked<'a>>],
    evaluated: &[Option<Evaluated>],
    at: usize,
) -> Vec<Issue> {
    let (Some(unit), Some(Some(linked))) = (program.units.get(at), links.get(at)) else {
        return Vec::new();
    };
    let mut verifier = Verifier {
        program,
        links,
        evaluated,
        at,
        unit,
        linked,
        features: &linked.features,
        held: RefCell::default(),
        declared: HashMap::new(),
        issues: Vec::new(),
    };
    verifier.builtins();
    verifier.imports();
    verifier.duplicates();
    verifier.early_types();
    verifier.ranges();
    if matches!(evaluated.get(at), Some(Some(evaluated)) if evaluated.aborted) {
        return verifier.issues;
    }
    verifier.types();
    verifier.extensions_allowed();
    verifier.style();
    verifier.limits_of_options();
    verifier.issues
}

pub(super) fn declared_twice(program: &Program<'_>, name: &str, symbols: &[Symbol]) -> String {
    let package = symbols
        .iter()
        .any(|symbol| symbol.kind == SymbolKind::Package);
    let name = symbols
        .first()
        .map_or(name, |symbol| program.full_name(*symbol));
    let name = if package { name } else { last_name(name) };
    format!("`{name}` declared multiple times")
}

impl<'v, 'a> Verifier<'v, 'a> {
    fn tokens(&self) -> &'a Tokens<'a> {
        self.unit.tokens()
    }

    fn issue(&mut self, span: Span, message: impl Into<String>) {
        self.issues.push(Issue {
            span,
            message: message.into(),
            unit: None,
        });
    }

    fn type_at(&self, symbol: Symbol) -> Option<&'v Type<'a>> {
        self.program.units.get(symbol.unit)?.types.get(symbol.at)
    }

    fn describe(&self, found: Found) -> Option<String> {
        match found {
            Found::Scalar(keyword) => Some(format!("scalar type `{}`", keyword.as_str())),
            Found::Symbol(symbol) => {
                let name = self.program.full_name(symbol);
                Some(format!("{} `{name}`", symbol.kind.noun()))
            }
            Found::Missing | Found::Unknown => None,
        }
    }

    fn builtins(&mut self) {
        if self.unit.path != "google/protobuf/descriptor.proto" {
            return;
        }
        let tokens = self.tokens();
        let decls = self.unit.file.decls.iter();
        let span = decls.map(|decl| decl.span(tokens)).reduce(Span::join);
        let Some(span) = span else {
            return;
        };
        for name in REQUIRED {
            let name = format!("google.protobuf.{name}");
            let mut found = self.program.symbol(&name);
            if !found.any(|symbol| symbol.kind == SymbolKind::Field && symbol.unit == self.at) {
                let path = self.unit.path;
                self.issue(
                    span,
                    format!("`{path}` is missing required symbol `{name}`"),
                );
            }
        }
    }

    fn duplicates(&mut self) {
        let program = self.program;
        let mut repeated: BTreeMap<usize, Vec<Symbol>> = BTreeMap::new();
        let others = self.linked.visible().filter(|unit| *unit != self.at);
        for unit in std::iter::once(self.at).chain(others) {
            for (name, symbol) in program.repeats.get(unit).into_iter().flatten() {
                repeated.entry(*name).or_default().push(*symbol);
            }
        }
        for (name, mut symbols) in repeated {
            if limit::step() {
                return;
            }
            let Some(name) = program.repeated.get(name).filter(|_| symbols.len() > 1) else {
                continue;
            };
            symbols.sort_by_key(|symbol| {
                let path = program.units.get(symbol.unit).map(|unit| unit.path);
                let start = program.definition(*symbol).map(|span| span.start);
                (symbol.kind, path, start, symbol.at)
            });
            let mut kept: Vec<Symbol> = Vec::new();
            for symbol in &symbols {
                if kept.is_empty() || self.is_declaration(*symbol, &symbols) {
                    kept.push(*symbol);
                }
            }
            let Some(first) = kept.first() else { continue };
            if kept.len() < 2 {
                continue;
            }
            let message = declared_twice(program, name, &kept);
            if let Some(span) = program.definition(*first) {
                self.issues.push(Issue {
                    span,
                    message,
                    unit: Some(first.unit),
                });
            }
        }
    }

    fn is_declaration(&self, symbol: Symbol, all: &[Symbol]) -> bool {
        if symbol.kind == SymbolKind::Package {
            return false;
        }
        let Some(member) = self.program.member(symbol) else {
            return true;
        };
        if member.def.is_none() {
            return false;
        }
        let group = |other: &Symbol| {
            matches!(other.kind, SymbolKind::Message)
                && self
                    .type_at(*other)
                    .zip(member.def)
                    .is_some_and(|(ty, def)| std::ptr::eq(ty.def, def))
        };
        !(member.group && all.iter().any(group))
    }
}
