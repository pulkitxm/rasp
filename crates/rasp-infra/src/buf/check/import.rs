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
use crate::limit;

type Graph<'p> = BTreeMap<&'p str, BTreeSet<&'p str>>;

const SHOWN_AT_END: usize = 250;

fn keep_cycles(graph: &mut Graph<'_>) {
    let mut sources: Graph<'_> = BTreeMap::new();
    for (package, next) in &*graph {
        for next in next {
            sources.entry(next).or_default().insert(package);
        }
    }
    let ends = |package: &&str| !graph.contains_key(package);
    let mut waiting: Vec<&str> = sources.keys().copied().filter(ends).collect();
    while let Some(end) = waiting.pop() {
        if limit::step() {
            return;
        }
        for package in sources.remove(end).unwrap_or_default() {
            let Some(next) = graph.get_mut(package) else {
                continue;
            };
            next.remove(end);
            if next.is_empty() {
                graph.remove(package);
                waiting.push(package);
            }
        }
    }
}

fn cycle<'p>(graph: &Graph<'p>, start: &'p str, next: &'p str) -> Option<String> {
    let mut seen = BTreeSet::from([start, next]);
    let targets = |package: &str| graph.get(package).into_iter().flatten().copied();
    let mut trail = vec![(next, targets(next))];
    while let Some((_, rest)) = trail.last_mut() {
        if limit::step() {
            return None;
        }
        let Some(package) = rest.next() else {
            trail.pop();
            continue;
        };
        if package == start {
            let names = trail.iter().map(|(name, _)| *name);
            let mut names: Vec<&str> = std::iter::once(start).chain(names).chain([start]).collect();
            if names.len() > 2 * SHOWN_AT_END {
                let middle = SHOWN_AT_END..names.len() - SHOWN_AT_END;
                names.splice(middle, ["..."]);
            }
            return Some(names.join(" -> "));
        }
        if !package.is_empty() && seen.insert(package) {
            trail.push((package, targets(package)));
        }
    }
    None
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
            if self.on("IMPORT_USED")
                && !used
                && !(file.linked.has_unknown_name
                    && self.program.public_imports(imported_at).1.is_some())
            {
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
            for (import, target) in unit.imports.iter().zip(targets) {
                let Target::Unit(next) = target else { continue };
                if import.option {
                    continue;
                }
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
        keep_cycles(&mut graph);
        let mut known: BTreeMap<(&str, &str), Option<String>> = BTreeMap::new();
        for file in files {
            let package = file.unit.package.as_str();
            let targets = file.unit.imports.iter().zip(&file.linked.targets);
            let targets = targets.filter(|(import, _)| !import.option);
            for (at, (_, target)) in targets.enumerate() {
                let Target::Unit(next) = target else { continue };
                let Some(imported) = program.units.get(*next) else {
                    continue;
                };
                let next = imported.package.as_str();
                if package.is_empty() || next.is_empty() || next == package {
                    continue;
                }
                let found = known
                    .entry((package, next))
                    .or_insert_with(|| cycle(&graph, package, next));
                if let Some(trail) = found {
                    let text = format!("Package import cycle: {trail}");
                    let route = [IMPORT, index(at)];
                    self.add(file, "PACKAGE_NO_IMPORT_CYCLE", Some(&route), text);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 7] = ["a", "b", "c", "d", "e", "f", "g"];

    fn slow(graph: &Graph<'_>, package: &str, trail: &mut Vec<String>) -> bool {
        let is_known = trail.iter().any(|known| known == package);
        trail.push(package.to_owned());
        if is_known && trail.first() == trail.last() {
            return true;
        }
        if !is_known {
            for next in graph.get(package).into_iter().flatten() {
                if slow(graph, next, trail) {
                    return true;
                }
            }
        }
        trail.pop();
        false
    }

    #[test]
    fn the_first_cycle_is_the_one_of_a_search_over_all_paths() {
        let mut seed = 7_u64;
        for _ in 0..20_000 {
            let mut graph: Graph<'_> = BTreeMap::new();
            for (at, from) in NAMES.iter().enumerate() {
                for (other, to) in NAMES.iter().enumerate() {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    if at != other && seed.is_multiple_of(4) {
                        graph.entry(from).or_default().insert(to);
                    }
                }
            }
            let mut small = graph.clone();
            keep_cycles(&mut small);
            for (from, next) in &graph {
                for to in next {
                    let mut trail = vec![(*from).to_owned()];
                    let expected = slow(&graph, to, &mut trail).then(|| trail.join(" -> "));
                    assert_eq!(cycle(&small, from, to), expected);
                }
            }
        }
    }
}
