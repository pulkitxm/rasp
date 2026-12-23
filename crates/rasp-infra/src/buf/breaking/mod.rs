/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod change;
mod field;
mod image;
mod item;
mod option;
mod range;
mod scope;
mod service;
mod value;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::Finding;
use super::config::{Breaking, Settings};
use super::lines::Range;
use super::path::any_contains;
use super::rules::{Selection, known_rules};
use super::unit::Unit;
use super::version::{Stability, stability};
use crate::limit;
pub(super) use image::Side;
use image::{At, Image};

struct Comparison<'c, 'i> {
    new: &'c Image<'i>,
    old: &'c Image<'i>,
    config: &'c Breaking,
    rules: &'c Selection,
    findings: &'c mut BTreeSet<Finding>,
    extended: RefCell<HashMap<(At, At), bool>>,
}

#[derive(Clone, Copy)]
struct Place {
    unit: usize,
    range: Option<Range>,
}

pub(super) struct Target<'t> {
    pub(super) module: usize,
    pub(super) local: &'t [usize],
}

pub(super) struct Compared<'i, 't> {
    pub(super) side: &'i Side<'i>,
    pub(super) targets: Vec<Target<'t>>,
}

impl<'i> Compared<'i, '_> {
    fn breaking(&self, target: &Target<'_>) -> Option<&'i Breaking> {
        let placed = self.side.workspace.modules.get(target.module)?;
        placed.module.breaking.as_ref()
    }

    fn settings(&self, target: &Target<'_>) -> Option<&'i Settings> {
        let placed = self.side.workspace.modules.get(target.module)?;
        placed.module.settings.as_ref()
    }

    fn uses(&self) -> impl Iterator<Item = &'i Vec<String>> {
        let modules = &self.side.workspace.modules;
        let placed = self
            .targets
            .iter()
            .filter_map(|target| modules.get(target.module));
        placed.map(|placed| &placed.module.uses)
    }

    fn has_one_config(&self) -> bool {
        let mut all = self.targets.iter().map(|target| self.settings(target));
        let first = all.next();
        all.all(|settings| Some(settings) == first)
    }

    fn paths(&self, target: &Target<'_>) -> BTreeSet<&'i str> {
        let units = target.local.iter();
        units
            .filter_map(|at| Some(self.side.unit(*at)?.path))
            .collect()
    }

    fn match_with(&mut self, old: &Compared<'_, '_>) -> Result<(), String> {
        let (count, wanted) = (self.targets.len(), old.targets.len());
        if count == wanted {
            return Ok(());
        }
        let error =
            || format!("input contained {count} images, whereas against contained {wanted} images");
        if count < wanted || !self.has_one_config() {
            return Err(error());
        }
        let mut owners: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, target) in old.targets.iter().enumerate() {
            for path in old.paths(target) {
                owners.entry(path).or_default().push(at);
            }
        }
        let mut used = BTreeSet::new();
        let kept: Vec<bool> = self
            .targets
            .iter()
            .map(|target| {
                let mut paths = self.paths(target).into_iter();
                paths.any(|path| {
                    let mut found = owners.get(path).into_iter().flatten();
                    found.any(|at| used.insert(*at))
                })
            })
            .collect();
        let mut kept = kept.into_iter();
        self.targets.retain(|_| kept.next().unwrap_or(true));
        if used.len() != wanted || self.targets.len() != wanted {
            return Err(error());
        }
        Ok(())
    }
}

pub(super) fn compare(
    mut new: Compared<'_, '_>,
    old: &Compared<'_, '_>,
) -> Result<BTreeSet<Finding>, String> {
    new.match_with(old)?;
    let mut findings = BTreeSet::new();
    for (target, old_target) in new.targets.iter().zip(&old.targets) {
        let Some(config) = new.breaking(target) else {
            continue;
        };
        let rules = config.rules.as_ref().map_err(Clone::clone)?;
        if !config.lenient {
            for uses in new.uses() {
                known_rules(config.version, uses)?;
            }
        }
        let mut comparison = Comparison {
            new: &Image::new(new.side, target.local),
            old: &Image::new(old.side, old_target.local),
            config,
            rules,
            findings: &mut findings,
            extended: RefCell::default(),
        };
        comparison.run();
    }
    Ok(findings)
}

pub(super) fn removed(new: &Side<'_>, old: &Compared<'_, '_>) -> Result<BTreeSet<Finding>, String> {
    let mut findings = BTreeSet::new();
    for target in &old.targets {
        let Some(config) = old.breaking(target) else {
            continue;
        };
        let mut comparison = Comparison {
            new: &Image::new(new, &[]),
            old: &Image::new(old.side, target.local),
            config,
            rules: config.rules.as_ref().map_err(Clone::clone)?,
            findings: &mut findings,
            extended: RefCell::default(),
        };
        comparison.run();
    }
    Ok(findings)
}

impl<'i> Comparison<'_, 'i> {
    fn on(&self, rule: &str) -> bool {
        self.rules.rules.contains(rule)
    }

    fn is_ignored(&self, unit: Option<&Unit<'_>>, rule: &str) -> bool {
        let Some(unit) = unit else { return false };
        let is_unstable = || stability(&unit.package) == Some(Stability::Unstable);
        any_contains(&self.config.ignore, unit.path)
            || (self.config.ignore_unstable && is_unstable())
            || self
                .rules
                .ignored
                .get(rule)
                .is_some_and(|paths| any_contains(paths, unit.path))
    }

    fn add(
        &mut self,
        rule: &'static str,
        place: Option<Place>,
        old: Option<usize>,
        message: String,
    ) {
        if limit::step() {
            return;
        }
        let new_unit = place.and_then(|place| self.new.side.unit(place.unit));
        let old_unit = old.and_then(|old| self.old.side.unit(old));
        if self.is_ignored(new_unit, rule) || self.is_ignored(old_unit, rule) {
            return;
        }
        let external = |place: Place| self.new.side.external(place.unit).to_owned();
        let range = place.and_then(|place| place.range);
        self.findings.insert(Finding {
            path: place.map_or_default(external),
            range: range.unwrap_or(Range::FILE),
            rule,
            message,
            against: match (place, old) {
                (None, Some(old)) => self.old.side.external(old).to_owned(),
                _ => String::new(),
            },
        });
    }

    fn enter(&self, unit: usize) -> bool {
        limit::at(self.new.side.external(unit));
        !limit::look()
    }

    fn run(&mut self) {
        let (new, old) = (self.new, self.old);
        self.deleted_files();
        self.packages();
        for (path, old_unit) in &old.files {
            if let Some(unit) = new.files.get(path)
                && self.enter(*unit)
            {
                self.file(*unit, *old_unit);
            }
        }
        for (name, old_ty) in &old.types {
            let Some(ty) = new.types.get(name) else {
                continue;
            };
            if !self.enter(ty.unit) {
                return;
            }
            let is_enum = |image: &Image<'i>, at| image.side.ty(at).is_some_and(|ty| ty.is_enum);
            match (is_enum(new, *ty), is_enum(old, *old_ty)) {
                (true, true) => self.enumeration(*ty, *old_ty),
                (false, false) => self.message(*ty, *old_ty),
                _ => {}
            }
        }
        for (key, old_field) in &old.extensions {
            if let Some(field) = new.extensions.get(key)
                && self.enter(field.unit)
            {
                self.field(*field, *old_field);
            }
        }
        for (name, old_service) in &old.services {
            if let Some(service) = new.services.get(name)
                && self.enter(service.unit)
            {
                self.service(*service, *old_service);
            }
        }
    }
}

fn place(at: At, range: Option<Range>) -> Place {
    Place {
        unit: at.unit,
        range,
    }
}
