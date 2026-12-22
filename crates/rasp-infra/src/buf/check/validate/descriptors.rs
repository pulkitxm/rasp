/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeSet, HashMap};

use super::rules::number_of;
use crate::buf::cel::{Kind, Provider, Type, globals};
use crate::buf::link::{Found, Linked, Program, Symbol, SymbolKind, Target};
use crate::proto::Keyword;

pub(super) struct Descriptors<'p, 'a> {
    program: &'p Program<'a>,
    links: &'p [Option<Linked<'a>>],
    files: BTreeSet<usize>,
    extensions: HashMap<(&'p str, &'p str), Symbol>,
    pub(super) partial: bool,
}

fn scalar(keyword: Keyword) -> Type {
    Type::simple(match keyword {
        Keyword::Double | Keyword::Float => Kind::Double,
        Keyword::Uint32 | Keyword::Uint64 | Keyword::Fixed32 | Keyword::Fixed64 => Kind::Uint,
        Keyword::Bool => Kind::Bool,
        Keyword::String => Kind::String,
        Keyword::Bytes => Kind::Bytes,
        _ => Kind::Int,
    })
}

impl<'p, 'a> Descriptors<'p, 'a> {
    pub(super) fn new(
        program: &'p Program<'a>,
        links: &'p [Option<Linked<'a>>],
        file: usize,
    ) -> Self {
        let mut found = Self {
            program,
            links,
            files: BTreeSet::from([file]),
            extensions: HashMap::new(),
            partial: false,
        };
        let mut waiting = vec![file];
        while let Some(at) = waiting.pop() {
            for target in program.targets.get(at).into_iter().flatten() {
                match target {
                    Target::Unit(next) if found.files.insert(*next) => waiting.push(*next),
                    Target::Unit(_) => {}
                    Target::Missing | Target::Unknown => found.partial = true,
                }
            }
            found.partial |= links.get(at).is_none_or(Option::is_none);
        }
        for unit in found.files.clone() {
            found.add_extensions(unit);
        }
        found
    }

    fn add_extensions(&mut self, unit: usize) {
        let members = self
            .program
            .units
            .get(unit)
            .map_or(&[][..], |unit| &unit.members);
        for (at, member) in members.iter().enumerate() {
            let extendee = member
                .extend
                .and_then(|extend| self.links.get(unit)?.as_ref()?.extendees.get(extend));
            if let Some(Found::Symbol(extendee)) = extendee {
                let symbol = Symbol {
                    kind: SymbolKind::Extension,
                    unit,
                    at,
                };
                let key = (self.program.full_name(*extendee), member.full_name.as_str());
                self.extensions.insert(key, symbol);
            }
        }
    }

    fn find(&self, name: &str, kind: SymbolKind) -> Option<Symbol> {
        let mut symbols = self.program.symbol(name);
        symbols.find(|symbol| symbol.kind == kind && self.files.contains(&symbol.unit))
    }

    fn element(&self, member: Symbol) -> Option<Type> {
        match self
            .links
            .get(member.unit)?
            .as_ref()?
            .members
            .get(member.at)?
        {
            Found::Scalar(keyword) => Some(scalar(*keyword)),
            Found::Symbol(symbol) if symbol.kind == SymbolKind::Enum => {
                Some(Type::simple(Kind::Int))
            }
            Found::Symbol(symbol) => Some(Type::object(self.program.full_name(*symbol))),
            Found::Missing | Found::Unknown => None,
        }
    }

    pub(super) fn type_of(&self, member: Symbol, items: bool) -> Option<Type> {
        let found = self.program.member(member)?;
        let unit = self.program.units.get(member.unit)?;
        if let Some(entry) = found.entry {
            let mut inner = unit.types.get(entry)?.members.iter();
            let mut next = || {
                self.element(Symbol {
                    at: *inner.next()?,
                    ..member
                })
            };
            return Some(Type::map(next()?, next()?));
        }
        let element = self.element(member)?;
        let listed = !items && self.program.is_repeated(member);
        Some(if listed { Type::list(element) } else { element })
    }
}

impl Provider for Descriptors<'_, '_> {
    fn has_message(&self, name: &str) -> bool {
        self.find(name, SymbolKind::Message).is_some() || globals::has_message(name)
    }

    fn field(&self, message: &str, name: &str) -> Option<Type> {
        let Some(symbol) = self.find(message, SymbolKind::Message) else {
            return globals::field(message, name);
        };
        let unit = self.program.units.get(symbol.unit)?;
        let mut members = unit.types.get(symbol.at)?.members.iter().copied();
        let named = |at: &usize| {
            unit.members
                .get(*at)
                .is_some_and(|member| member.name == name)
        };
        let own = members.find(named).map(|at| Symbol {
            kind: SymbolKind::Field,
            at,
            ..symbol
        });
        self.type_of(
            own.or_else(|| self.extensions.get(&(message, name)).copied())?,
            false,
        )
    }

    fn enum_value(&self, name: &str) -> Option<i64> {
        let (parent, short) = name.rsplit_once('.')?;
        let Some(symbol) = self.find(parent, SymbolKind::Enum) else {
            return globals::enum_value(name);
        };
        let unit = self.program.units.get(symbol.unit)?;
        let mut members = unit.types.get(symbol.at)?.members.iter().copied();
        let named = |at: &usize| {
            unit.members
                .get(*at)
                .is_some_and(|member| member.name == short)
        };
        let at = members.find(named)?;
        number_of(
            self.program,
            Symbol {
                kind: SymbolKind::EnumValue,
                at,
                ..symbol
            },
        )
        .map(i64::from)
    }
}
