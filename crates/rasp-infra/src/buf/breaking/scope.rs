/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet};

use super::super::names::{quote, scope_of};
use super::super::unit::{MemberKind, Unit};
use super::image::{At, Image, nested};
use super::{Comparison, Place, place};
use crate::limit;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Noun {
    Enum,
    Extension,
    Message,
    Service,
}

const NOUNS: &[(Noun, &str, &str, &str)] = &[
    (
        Noun::Enum,
        "enum",
        "ENUM_NO_DELETE",
        "PACKAGE_ENUM_NO_DELETE",
    ),
    (
        Noun::Extension,
        "extension",
        "EXTENSION_NO_DELETE",
        "PACKAGE_EXTENSION_NO_DELETE",
    ),
    (
        Noun::Message,
        "message",
        "MESSAGE_NO_DELETE",
        "PACKAGE_MESSAGE_NO_DELETE",
    ),
    (
        Noun::Service,
        "service",
        "SERVICE_NO_DELETE",
        "PACKAGE_SERVICE_NO_DELETE",
    ),
];

type Packages<'i> = BTreeMap<&'i str, BTreeMap<&'i str, usize>>;

fn declared<'i>(unit: &'i Unit<'i>, noun: Noun) -> Vec<&'i str> {
    let types = |is_enum: bool| {
        let types = unit.types.iter().filter(move |ty| ty.is_enum == is_enum);
        types.map(|ty| nested(unit, &ty.full_name)).collect()
    };
    match noun {
        Noun::Enum => types(true),
        Noun::Message => types(false),
        Noun::Service => {
            let services = unit.services.iter();
            services.map(|service| service.name.as_str()).collect()
        }
        Noun::Extension => {
            let members = unit.members.iter();
            members
                .filter(|member| member.kind == MemberKind::Extension)
                .map(|member| nested(unit, &member.full_name))
                .collect()
        }
    }
}

fn units<'i>(image: &Image<'i>, others: Option<&Image<'_>>) -> Vec<(usize, &'i Unit<'i>)> {
    let is_known = |path: &str, unit: usize| {
        others.is_none_or(|others| {
            !others.unknown
                || others.files.contains_key(path)
                || (image.local.contains(&unit) && !others.missed.contains(path))
        })
    };
    let files = image.files.iter();
    files
        .filter(|(path, unit)| is_known(path, **unit))
        .filter_map(|(_, unit)| Some((*unit, image.side.unit(*unit)?)))
        .collect()
}

fn by_package<'i>(units: &[(usize, &'i Unit<'i>)], noun: Noun) -> Packages<'i> {
    let mut output = Packages::new();
    for (at, unit) in units {
        if limit::look() {
            break;
        }
        if noun == Noun::Service {
            output.entry(unit.package.as_str()).or_default();
        }
        for name in declared(unit, noun) {
            let names = output.entry(unit.package.as_str()).or_default();
            names.insert(name, *at);
        }
    }
    output
}

impl Comparison<'_, '_> {
    fn nearest(&self, file: usize, name: &str, shared: Option<&str>) -> Place {
        let whole = Place {
            unit: file,
            range: None,
        };
        let side = self.new.side;
        let own = side.unit(file).map_or("", |unit| unit.package.as_str());
        let mut scope = scope_of(name);
        while !scope.is_empty() && !limit::step() {
            let found = self.new.message(shared.unwrap_or(own), scope);
            if let Some(at) = found.filter(|at| shared.is_some() || at.unit == file) {
                return place(at, side.type_range(at));
            }
            scope = scope_of(scope);
        }
        whole
    }

    pub(super) fn deleted_files(&mut self) {
        if !self.on("FILE_NO_DELETE") {
            return;
        }
        let gone: Vec<(usize, &str)> = units(self.old, Some(self.new))
            .into_iter()
            .filter(|(_, unit)| !self.new.files.contains_key(unit.path))
            .map(|(at, unit)| (at, unit.path))
            .collect();
        for (at, path) in gone {
            let message = format!("Previously present file {} was deleted.", quote(path));
            self.add("FILE_NO_DELETE", None, Some(at), message);
        }
    }

    pub(super) fn deleted_names(&mut self, file: usize, old: usize) {
        let Some((unit, old_unit)) = self.new.side.unit(file).zip(self.old.side.unit(old)) else {
            return;
        };
        for (noun, word, rule, _) in NOUNS {
            if !self.on(rule) {
                continue;
            }
            let held: BTreeSet<&str> = declared(unit, *noun).into_iter().collect();
            for name in declared(old_unit, *noun) {
                if held.contains(name) || limit::step() {
                    continue;
                }
                let place = self.nearest(file, name, None);
                let name = quote(name);
                let message = format!("Previously present {word} {name} was deleted from file.");
                self.add(rule, Some(place), Some(old), message);
            }
        }
    }

    pub(super) fn packages(&mut self) {
        let old = units(self.old, Some(self.new));
        let new = units(self.new, None);
        if self.on("PACKAGE_NO_DELETE") {
            let held: BTreeSet<&str> = new.iter().map(|(_, unit)| unit.package.as_str()).collect();
            let mut seen = BTreeSet::new();
            for (at, unit) in &old {
                let package = unit.package.as_str();
                if !held.contains(package) && seen.insert(package) {
                    let message =
                        format!("Previously present package {} was deleted.", quote(package));
                    self.add("PACKAGE_NO_DELETE", None, Some(*at), message);
                }
            }
        }
        for (noun, word, _, rule) in NOUNS {
            if !self.on(rule) {
                continue;
            }
            let held = by_package(&new, *noun);
            for (package, names) in by_package(&old, *noun) {
                let Some(held) = held.get(package) else {
                    continue;
                };
                for (name, old_unit) in names {
                    if held.contains_key(name) || limit::step() {
                        continue;
                    }
                    let path = self.old.side.unit(old_unit).map_or("", |unit| unit.path);
                    let file = self.new.files.get(path).copied();
                    let place = file.map(|file| match noun {
                        Noun::Service => Place {
                            unit: file,
                            range: None,
                        },
                        _ => self.nearest(file, name, (*noun == Noun::Message).then_some(package)),
                    });
                    let (name, package) = (quote(name), quote(package));
                    let message = format!(
                        "Previously present {word} {name} was deleted from package {package}."
                    );
                    self.add(rule, place, Some(old_unit), message);
                }
            }
        }
    }
}

impl At {
    pub(super) fn sibling(self, at: usize) -> Self {
        Self { at, ..self }
    }
}
