/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;
use std::hash::{BuildHasher, BuildHasherDefault, Hasher, RandomState};

use super::link::{Symbol, SymbolKind};
use super::unit::{MemberKind, Unit};
use crate::limit;

const SHARDS: u64 = 64;

#[derive(Default)]
struct Hashed(u64);

impl Hasher for Hashed {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(*byte);
        }
    }

    fn write_u64(&mut self, hash: u64) {
        self.0 = hash;
    }
}

#[derive(Debug)]
enum List {
    One([Symbol; 1]),
    Many(Vec<Symbol>),
}

impl List {
    fn symbols(&self) -> &[Symbol] {
        match self {
            Self::One(symbol) => symbol,
            Self::Many(symbols) => symbols,
        }
    }

    fn push(&mut self, symbol: Symbol) {
        match self {
            Self::One([first]) => *self = Self::Many(vec![*first, symbol]),
            Self::Many(symbols) => symbols.push(symbol),
        }
    }
}

type Shard = HashMap<u64, List, BuildHasherDefault<Hashed>>;

#[derive(Debug)]
pub(super) struct Table {
    state: RandomState,
    shards: Vec<Shard>,
}

fn declared(unit: &Unit<'_>, at: usize, mut add: impl FnMut(&str, Symbol)) {
    let symbol = |kind, index| Symbol {
        kind,
        unit: at,
        at: index,
    };
    for (index, ty) in unit.types.iter().enumerate() {
        let kind = if ty.is_enum {
            SymbolKind::Enum
        } else {
            SymbolKind::Message
        };
        add(&ty.full_name, symbol(kind, index));
    }
    for (index, member) in unit.members.iter().enumerate() {
        let kind = match member.kind {
            MemberKind::Field => SymbolKind::Field,
            MemberKind::Extension => SymbolKind::Extension,
            MemberKind::EnumValue => SymbolKind::EnumValue,
        };
        add(&member.full_name, symbol(kind, index));
    }
    for (index, oneof) in unit.oneofs.iter().enumerate() {
        add(&oneof.full_name, symbol(SymbolKind::Oneof, index));
    }
    for (index, service) in unit.services.iter().enumerate() {
        add(&service.full_name, symbol(SymbolKind::Service, index));
    }
    for (index, method) in unit.methods.iter().enumerate() {
        add(&method.full_name, symbol(SymbolKind::Method, index));
    }
}

const fn shard_of(hash: u64) -> u64 {
    (hash >> 32) % SHARDS
}

impl Table {
    pub(super) fn new(units: &[Unit<'_>], bytes: usize) -> Self {
        let state = RandomState::new();
        let sorted = limit::spread(
            bytes,
            units,
            |_| "",
            |at, unit| {
                let mut symbols = Vec::new();
                declared(unit, at, |name, symbol| {
                    symbols.push((state.hash_one(name), symbol));
                });
                symbols.sort_by_key(|(hash, _)| shard_of(*hash));
                symbols
            },
        );
        let numbers: Vec<u64> = (0..SHARDS).collect();
        let shards = limit::spread(
            bytes,
            &numbers,
            |_| "",
            |_, number| {
                let mut shard = Shard::default();
                for symbols in &sorted {
                    if limit::step() {
                        break;
                    }
                    let start = symbols.partition_point(|(hash, _)| shard_of(*hash) < *number);
                    let own = symbols.get(start..).unwrap_or_default().iter();
                    for (hash, symbol) in own.take_while(|(hash, _)| shard_of(*hash) == *number) {
                        shard
                            .entry(*hash)
                            .and_modify(|list| list.push(*symbol))
                            .or_insert(List::One([*symbol]));
                    }
                }
                let rank = |symbol: &Symbol| {
                    let path = units.get(symbol.unit).map(|unit| unit.path);
                    (symbol.kind, path, symbol.at)
                };
                for list in shard.values_mut() {
                    if let List::Many(symbols) = list {
                        symbols.sort_by_key(rank);
                    }
                }
                shard
            },
        );
        Self { state, shards }
    }

    pub(super) fn get(&self, name: &str) -> &[Symbol] {
        let hash = self.state.hash_one(name);
        let shard = usize::try_from(shard_of(hash)).unwrap_or(0);
        let list = self.shards.get(shard).and_then(|shard| shard.get(&hash));
        list.map_or(&[], List::symbols)
    }

    pub(super) fn lists(&self) -> impl Iterator<Item = &[Symbol]> {
        self.shards
            .iter()
            .flat_map(HashMap::values)
            .map(List::symbols)
    }
}
