/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeSet, HashMap};

use super::rules::number_of;
use crate::buf::cel::{Initial, Kind, Provider, Type, globals};
use crate::buf::link::{Found, Linked, Program, Symbol, SymbolKind, Target};
use crate::buf::unit::Unit;
use crate::proto::Keyword;
use crate::proto::tree::Path;

pub(super) struct Descriptors<'p, 'a> {
    pub(super) program: &'p Program<'a>,
    pub(super) links: &'p [Option<Linked<'a>>],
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
        files: &[usize],
    ) -> Self {
        let mut found = Self {
            program,
            links,
            files: files.iter().copied().collect(),
            extensions: HashMap::new(),
            partial: false,
        };
        let mut waiting = files.to_vec();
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

    pub(super) fn only(&self, files: &[usize]) -> Self {
        Self::new(self.program, self.links, files)
    }

    pub(super) fn files_of(&self, member: Symbol) -> Vec<usize> {
        let unit = self.program.units.get(member.unit);
        let entry = self.program.member(member).and_then(|found| found.entry);
        let inner = entry.and_then(|entry| unit?.types.get(entry));
        let inner = inner.map_or_else(Vec::new, |ty| ty.members.clone());
        let members = inner.iter().map(|at| Symbol { at: *at, ..member });
        let files = members.chain([member]).filter_map(|member| {
            let Some(Found::Symbol(symbol)) = self.found(member) else {
                return None;
            };
            (symbol.kind == SymbolKind::Message).then_some(symbol.unit)
        });
        files.collect()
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

    fn member(&self, message: Symbol, name: &str) -> Option<Symbol> {
        let unit = self.program.units.get(message.unit)?;
        let mut members = unit.types.get(message.at)?.members.iter().copied();
        let named = |at: &usize| {
            unit.members
                .get(*at)
                .is_some_and(|member| member.name == name)
        };
        let own = members.find(named).map(|at| Symbol {
            kind: SymbolKind::Field,
            at,
            ..message
        });
        let key = (self.program.full_name(message), name);
        own.or_else(|| self.extensions.get(&key).copied())
    }

    fn first(&self, member: Symbol) -> Initial {
        let unit = self.program.units.get(member.unit);
        let options = self
            .program
            .member(member)
            .and_then(|member| member.def?.options.as_ref());
        let is_default = |path: &Path| {
            let tokens = unit.map(Unit::tokens);
            tokens.is_some_and(|tokens| {
                let first = path.components(tokens).next();
                let ident = first.and_then(|first| first.ident(tokens));
                ident.is_some_and(|ident| tokens.text(ident) == "default")
            })
        };
        let mut entries = options.into_iter().flat_map(|options| &options.entries);
        if entries.any(|entry| is_default(&entry.value.path)) {
            return Initial::Unsure;
        }
        let Some(Found::Symbol(symbol)) = self.found(member) else {
            return Initial::Zero;
        };
        if symbol.kind != SymbolKind::Enum || self.program.is_repeated(member) {
            return Initial::Zero;
        }
        let unit = self.program.units.get(symbol.unit);
        let ty = unit.and_then(|unit| unit.types.get(symbol.at));
        let number = ty.and_then(|ty| ty.members.first()).and_then(|at| {
            let value = Symbol {
                kind: SymbolKind::EnumValue,
                at: *at,
                ..symbol
            };
            number_of(self.program, value)
        });
        number.map_or(Initial::Unsure, |number| Initial::Number(number.into()))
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
        self.type_of(self.member(symbol, name)?, false)
    }

    fn initial(&self, message: &str, name: &str) -> Initial {
        let member = self
            .find(message, SymbolKind::Message)
            .and_then(|symbol| self.member(symbol, name));
        member.map_or(Initial::Zero, |member| self.first(member))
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
