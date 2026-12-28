/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::super::compile::reachable;
use super::super::eval::Evaluated;
use super::super::lines::Range;
use super::super::link::{Found, Linked, Program, Symbol, Target};
use super::super::locate::{Locations, SERVICE, extend, index};
use super::super::names::append;
use super::super::unit::{Member, Type, Unit, integer_of};
use super::super::verify::{Numbers, is_set};
use super::super::workspace::Workspace;
use crate::limit;
use crate::proto::Tokens;

const NAME: i32 = 1;
const TYPE: i32 = 5;
const TYPE_NAME: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct At {
    pub(super) unit: usize,
    pub(super) at: usize,
}

pub(in crate::buf) struct Side<'i> {
    pub(super) workspace: &'i Workspace,
    pub(super) program: &'i Program<'i>,
    links: &'i [Option<Linked<'i>>],
    evaluated: &'i [Option<Evaluated>],
    externals: &'i [&'i str],
    located: Vec<OnceCell<Locations>>,
    pub(super) numbers: RefCell<HashMap<At, HashMap<i128, usize>>>,
    pub(super) file_options: RefCell<HashMap<usize, HashMap<i32, usize>>>,
}

pub(super) struct Image<'i> {
    pub(super) side: &'i Side<'i>,
    pub(super) local: BTreeSet<usize>,
    pub(super) files: BTreeMap<&'i str, usize>,
    pub(super) types: BTreeMap<&'i str, At>,
    pub(super) services: BTreeMap<&'i str, At>,
    pub(super) extensions: BTreeMap<(&'i str, i128), At>,
    pub(super) unknown: bool,
    pub(super) missed: BTreeSet<&'i str>,
}

impl<'i> Side<'i> {
    pub(in crate::buf) fn new(
        workspace: &'i Workspace,
        program: &'i Program<'i>,
        links: &'i [Option<Linked<'i>>],
        evaluated: &'i [Option<Evaluated>],
        externals: &'i [&'i str],
    ) -> Self {
        Self {
            workspace,
            program,
            links,
            evaluated,
            externals,
            located: program.units.iter().map(|_| OnceCell::new()).collect(),
            numbers: RefCell::default(),
            file_options: RefCell::default(),
        }
    }

    pub(super) fn external(&self, unit: usize) -> &'i str {
        self.externals.get(unit).copied().unwrap_or_default()
    }

    pub(super) fn unit(&self, unit: usize) -> Option<&'i Unit<'i>> {
        self.program.units.get(unit)
    }

    pub(super) fn tokens(&self, unit: usize) -> Option<&'i Tokens<'i>> {
        self.unit(unit).map(Unit::tokens)
    }

    pub(super) fn linked(&self, unit: usize) -> Option<&'i Linked<'i>> {
        self.links.get(unit)?.as_ref()
    }

    pub(super) fn evaluated(&self, unit: usize) -> Option<&'i Evaluated> {
        self.evaluated.get(unit)?.as_ref()
    }

    pub(super) fn ty(&self, at: At) -> Option<&'i Type<'i>> {
        self.unit(at.unit)?.types.get(at.at)
    }

    pub(super) fn member(&self, at: At) -> Option<&'i Member<'i>> {
        self.unit(at.unit)?.members.get(at.at)
    }

    pub(super) fn found(&self, at: At) -> Found {
        let found = self
            .linked(at.unit)
            .and_then(|linked| linked.members.get(at.at));
        found.copied().unwrap_or(Found::Unknown)
    }

    pub(super) fn number(&self, at: At) -> Option<i128> {
        let member = self.member(at)?;
        match member.def {
            Some(def) => integer_of(self.tokens(at.unit)?, def.value.as_ref()?),
            None if member.name == "key" => Some(1),
            None => Some(2),
        }
    }

    pub(super) fn extendee(&self, at: At) -> Option<&'i str> {
        let extend = self.member(at)?.extend?;
        match self.linked(at.unit)?.extendees.get(extend)? {
            Found::Symbol(symbol) => Some(self.program.full_name(*symbol)),
            Found::Scalar(_) | Found::Missing | Found::Unknown => None,
        }
    }

    pub(super) fn name_of(&self, found: Found) -> Option<&'i str> {
        match found {
            Found::Symbol(symbol) => Some(self.program.full_name(symbol)),
            Found::Scalar(_) | Found::Missing | Found::Unknown => None,
        }
    }

    pub(super) fn map_field(&self, member: At) -> Option<At> {
        let parent = self.member(member)?.parent?;
        let ty = self.unit(member.unit)?.types.get(parent)?;
        ty.map_field.map(|at| At { at, ..member })
    }

    fn locations(&self, unit: usize) -> Option<&Locations> {
        let known = self.located.get(unit)?;
        let unit = self.unit(unit)?;
        Some(known.get_or_init(|| Locations::new(unit)))
    }

    pub(super) fn route(&self, unit: usize, route: &[i32]) -> Option<Range> {
        self.locations(unit)?
            .get(route)
            .map(|location| location.range)
    }

    fn member_part(&self, at: At, part: &[i32]) -> Option<Range> {
        let locations = self.locations(at.unit)?;
        let route = locations.members.get(at.at)?;
        let found = locations.get(&extend(route, part));
        found.map(|location| location.range)
    }

    pub(super) fn type_range(&self, at: At) -> Option<Range> {
        if let Some(field) = self.ty(at)?.map_field {
            return self.member_part(At { at: field, ..at }, &[TYPE_NAME]);
        }
        let locations = self.locations(at.unit)?;
        let route = locations.types.get(at.at)?;
        locations.get(route).map(|location| location.range)
    }

    pub(super) fn member_range(&self, at: At) -> Option<Range> {
        match self.map_field(at) {
            Some(field) => self.member_part(field, &[TYPE_NAME]),
            None => self.member_part(at, &[]),
        }
    }

    pub(super) fn member_name_range(&self, at: At) -> Option<Range> {
        match self.map_field(at) {
            Some(field) => self.member_part(field, &[TYPE_NAME]),
            None => self
                .member_part(at, &[NAME])
                .or_else(|| self.member_part(at, &[])),
        }
    }

    pub(super) fn member_type_range(&self, at: At, named: bool) -> Option<Range> {
        match self.map_field(at) {
            Some(field) => self.member_part(field, &[TYPE_NAME]),
            None => self.member_part(at, &[if named { TYPE_NAME } else { TYPE }]),
        }
    }

    pub(super) fn value_number_range(&self, at: At) -> Option<Range> {
        self.member_part(at, &[2])
    }

    pub(super) fn service_range(&self, at: At) -> Option<Range> {
        self.route(at.unit, &[SERVICE, index(at.at)])
    }

    pub(super) fn method_range(&self, service: At, position: usize, part: &[i32]) -> Option<Range> {
        let route = [SERVICE, index(service.at), 2, index(position)];
        self.route(service.unit, &extend(&route, part))
    }

    pub(super) fn numbers(&self, ty: At) -> Numbers {
        let is_enum = self.ty(ty).is_some_and(|ty| ty.is_enum);
        let is_set = self
            .unit(ty.unit)
            .zip(self.linked(ty.unit))
            .is_some_and(|(unit, linked)| is_set(unit, &linked.options, ty.at));
        match (is_enum, is_set) {
            (true, _) => Numbers::Enum,
            (false, true) => Numbers::Set,
            (false, false) => Numbers::Field,
        }
    }

    pub(super) fn fields(&self, message: At) -> BTreeMap<i128, At> {
        let members = self.ty(message).into_iter().flat_map(|ty| &ty.members);
        members
            .filter_map(|at| {
                let at = At { at: *at, ..message };
                Some((self.number(at)?, at))
            })
            .collect()
    }

    pub(super) fn type_symbol(symbol: Symbol) -> At {
        At {
            unit: symbol.unit,
            at: symbol.at,
        }
    }
}

impl<'i> Image<'i> {
    pub(super) fn new(side: &'i Side<'i>, local: &[usize]) -> Self {
        let mut image = Self {
            side,
            local: local.iter().copied().collect(),
            files: BTreeMap::new(),
            types: BTreeMap::new(),
            services: BTreeMap::new(),
            extensions: BTreeMap::new(),
            unknown: false,
            missed: BTreeSet::new(),
        };
        for at in reachable(side.program, local) {
            limit::at(side.external(at));
            if limit::look() {
                break;
            }
            image.add(at);
        }
        image
    }

    fn add(&mut self, unit_at: usize) {
        let side = self.side;
        let Some(unit) = side.unit(unit_at) else {
            return;
        };
        let targets = side.program.targets.get(unit_at);
        let imports = unit.imports.iter().zip(targets.into_iter().flatten());
        for (import, _) in imports.filter(|(_, target)| **target == Target::Unknown) {
            self.unknown = true;
            self.missed.insert(&import.path);
        }
        self.files.insert(unit.path, unit_at);
        let place = |at| At { unit: unit_at, at };
        for (at, ty) in unit.types.iter().enumerate() {
            self.types.insert(&ty.full_name, place(at));
        }
        for (at, service) in unit.services.iter().enumerate() {
            self.services.insert(&service.full_name, place(at));
        }
        for at in unit.extends.iter().flat_map(|extend| &extend.members) {
            let at = place(*at);
            if let Some(key) = side.extendee(at).zip(side.number(at)) {
                self.extensions.insert(key, at);
            }
        }
    }

    pub(super) fn message(&self, package: &str, nested: &str) -> Option<At> {
        let at = self.types.get(append(package, nested).as_str())?;
        let is_message = !self.side.ty(*at)?.is_enum;
        is_message.then_some(*at)
    }
}

pub(super) fn nested<'n>(unit: &Unit<'_>, full_name: &'n str) -> &'n str {
    if unit.package.is_empty() {
        return full_name;
    }
    full_name
        .strip_prefix(unit.package.as_str())
        .and_then(|rest| rest.strip_prefix('.'))
        .unwrap_or(full_name)
}
