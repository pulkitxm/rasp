/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet};

use super::super::link::Target;
use super::super::locate::{IMPORT, index};
use super::super::names::quote;
use super::super::version::{Stability, stability};
use super::{Analysis, Checker};

type Graph<'p> = BTreeMap<&'p str, BTreeSet<&'p str>>;

fn cycle<'p>(
    graph: &Graph<'p>,
    package: &'p str,
    used: &mut BTreeSet<&'p str>,
    trail: &mut Vec<&'p str>,
) -> bool {
    trail.push(package);
    if !used.insert(package) {
        if trail.first() == trail.last() {
            return true;
        }
        trail.pop();
        return false;
    }
    for next in graph.get(package).into_iter().flatten() {
        if !next.is_empty() && cycle(graph, next, used, trail) {
            return true;
        }
    }
    used.remove(package);
    trail.pop();
    false
}

impl<'p, 'a> Checker<'p, 'a> {
    pub(super) fn imports(&mut self, file: &Analysis<'p, 'a>) {
        let unit = file.unit;
        let stable = stability(&unit.package) == Some(Stability::Stable);
        let mut position = 0;
        for (at, import) in unit.imports.iter().enumerate() {
            if import.option {
                continue;
            }
            let route = [IMPORT, index(position)];
            let flag = position;
            position += 1;
            let name = quote(&import.path);
            if self.on("IMPORT_NO_PUBLIC") && import.public {
                let text = format!("Import {name} must not be public.");
                self.add(file, "IMPORT_NO_PUBLIC", Some(&route), text);
            }
            let used = file.linked.used.get(flag).copied().unwrap_or(true);
            let target = file.linked.targets.get(at).copied();
            let Some(Target::Unit(imported_at)) = target else {
                continue;
            };
            if self.on("IMPORT_USED") && !used {
                let text = format!("Import {name} is unused.");
                self.add(file, "IMPORT_USED", Some(&route), text);
            }
            let Some(imported) = self.program.units.get(imported_at) else {
                continue;
            };
            if self.on("STABLE_PACKAGE_NO_IMPORT_UNSTABLE")
                && stable
                && self.local.contains(&imported_at)
                && stability(&imported.package) == Some(Stability::Unstable)
            {
                let (package, other) = (quote(&unit.package), quote(&imported.package));
                let text = format!(
                    "This file is in stable package {package}, so it should not depend on {name} from unstable package {other}."
                );
                self.add(
                    file,
                    "STABLE_PACKAGE_NO_IMPORT_UNSTABLE",
                    Some(&route),
                    text,
                );
            }
        }
    }

    pub(super) fn cycles(&mut self, files: &[Analysis<'p, 'a>]) {
        if !self.on("PACKAGE_NO_IMPORT_CYCLE") {
            return;
        }
        let program = self.program;
        let mut reached: BTreeSet<usize> = files.iter().map(|file| file.at).collect();
        let mut waiting: Vec<usize> = reached.iter().copied().collect();
        let mut graph: Graph<'p> = BTreeMap::new();
        while let Some(at) = waiting.pop() {
            let (Some(unit), Some(targets)) = (program.units.get(at), program.targets.get(at))
            else {
                continue;
            };
            for target in targets {
                let Target::Unit(next) = target else { continue };
                if reached.insert(*next) {
                    waiting.push(*next);
                }
                if let Some(imported) = program.units.get(*next)
                    && imported.package != unit.package
                {
                    graph
                        .entry(&unit.package)
                        .or_default()
                        .insert(&imported.package);
                }
            }
        }
        let mut known: BTreeMap<(&str, &str), Option<String>> = BTreeMap::new();
        for file in files {
            let package = file.unit.package.as_str();
            for (at, target) in file.linked.targets.iter().enumerate() {
                let Target::Unit(next) = target else { continue };
                let Some(imported) = program.units.get(*next) else {
                    continue;
                };
                let next = imported.package.as_str();
                if package.is_empty() || next.is_empty() || next == package {
                    continue;
                }
                let found = known.entry((package, next)).or_insert_with(|| {
                    let mut trail = vec![package];
                    let mut used = BTreeSet::from([package]);
                    cycle(&graph, next, &mut used, &mut trail).then(|| trail.join(" -> "))
                });
                if let Some(trail) = found {
                    let text = format!("Package import cycle: {trail}");
                    let route = [IMPORT, index(at)];
                    self.add(file, "PACKAGE_NO_IMPORT_CYCLE", Some(&route), text);
                }
            }
        }
    }
}
