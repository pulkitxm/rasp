/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod options;
mod ranges;
mod shape;

use super::features::Features;
use super::link::{Found, Issue, Linked, Program, Symbol, SymbolKind};
use super::names::last_name;
use super::unit::{Type, Unit};
use crate::proto::{Span, Tokens};

pub(super) struct Verifier<'v, 'a> {
    program: &'v Program<'a>,
    links: &'v [Option<Linked<'a>>],
    at: usize,
    unit: &'v Unit<'a>,
    linked: &'v Linked<'a>,
    features: Features<'a>,
    issues: Vec<Issue>,
}

pub(super) fn verify<'a>(
    program: &Program<'a>,
    links: &[Option<Linked<'a>>],
    at: usize,
) -> Vec<Issue> {
    let (Some(unit), Some(Some(linked))) = (program.units.get(at), links.get(at)) else {
        return Vec::new();
    };
    let mut verifier = Verifier {
        program,
        links,
        at,
        unit,
        linked,
        features: Features::new(unit, &linked.options),
        issues: Vec::new(),
    };
    verifier.imports();
    verifier.duplicates();
    verifier.types();
    verifier.ranges();
    verifier.options();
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

    fn element(&self, member: Symbol) -> Option<Found> {
        let linked = self.links.get(member.unit)?.as_ref()?;
        linked.members.get(member.at).copied()
    }

    fn container(&self, member: Symbol) -> Option<Symbol> {
        let unit = self.program.units.get(member.unit)?;
        let found = unit.members.get(member.at)?;
        if let Some(extend) = found.extend {
            let linked = self.links.get(member.unit)?.as_ref()?;
            return match linked.extendees.get(extend)? {
                Found::Symbol(symbol) => Some(*symbol),
                _ => None,
            };
        }
        found.parent.map(|at| Symbol {
            kind: SymbolKind::Message,
            unit: member.unit,
            at,
        })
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

    fn duplicates(&mut self) {
        let program = self.program;
        for name in &program.repeated {
            let mut symbols: Vec<Symbol> = program
                .symbol(name)
                .filter(|symbol| symbol.unit == self.at || self.linked.sees(symbol.unit))
                .collect();
            if symbols.len() < 2 {
                continue;
            }
            symbols.sort_by_key(|symbol| {
                let path = program.units.get(symbol.unit).map(|unit| unit.path);
                (symbol.kind, path, symbol.at)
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
