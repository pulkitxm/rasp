use crate::lint::names;
use std::collections::HashSet;

use super::super::vars::{Use, Vars, collect};
use super::super::words::is_name;
use super::wording::Enabled;
use super::{Lint, Severity};

const REST: &[&str] = &["REST", "rest"];

const UPPERCASE: &str = "check-unassigned-uppercase";

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let vars = collect(lint.tree);
    unused(lint, &vars);
    unassigned(lint, &vars);
    misspelled(lint, &vars);
    super::cases::options(lint, &vars);
    super::subshells::run(lint, &vars);
}

fn unused(lint: &mut Lint<'_, '_>, vars: &Vars<'_>) {
    if vars.exports {
        return;
    }
    let read: HashSet<&str> = vars.read.iter().map(|used| used.name.as_ref()).collect();
    let mut seen = HashSet::new();
    for Use { name, span, .. } in vars.assigned.iter().rev() {
        if name.starts_with('_')
            || names::VARIABLES.contains(&name.as_ref())
            || REST.contains(&name.as_ref())
            || read.contains(name.as_ref())
            || vars.named.contains(name.as_ref())
            || !seen.insert(name.as_ref())
        {
            continue;
        }
        lint.span(
            2034,
            Severity::Warning,
            *span,
            format!("`{name}` is set but never read. Remove it, or export it if another program reads it."),
        );
    }
}

fn unassigned(lint: &mut Lint<'_, '_>, vars: &Vars<'_>) {
    let upper = Enabled::of(lint).has(UPPERCASE);
    let assigned: HashSet<&str> = vars
        .assigned
        .iter()
        .map(|used| used.name.as_ref())
        .collect();
    let mut seen = HashSet::new();
    for Use {
        name, span, safe, ..
    } in &vars.read
    {
        let name = name.as_ref();
        if assigned.contains(name)
            || vars.guarded.contains(name)
            || names::VARIABLES.contains(&name)
            || REST.contains(&name)
            || !(upper && is_name(name) && name != "_"
                || name.contains(|c: char| c.is_ascii_lowercase()))
            || !seen.insert(name)
            || *safe
        {
            continue;
        }
        lint.span(
            2154,
            Severity::Warning,
            *span,
            format!("`{name}` is read but never set."),
        );
    }
}

fn distance(a: &str, b: &str) -> usize {
    if a.eq_ignore_ascii_case(b) {
        return 1;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (at, a) in a.bytes().enumerate() {
        let mut corner = at;
        let mut left = at + 1;
        for (b, cell) in b.bytes().zip(row.iter_mut().skip(1)) {
            let best = (corner + usize::from(a != b)).min(left + 1).min(*cell + 1);
            corner = std::mem::replace(cell, best);
            left = best;
        }
        if let Some(first) = row.first_mut() {
            *first = at + 1;
        }
    }
    row.last().copied().unwrap_or_default()
}

fn misspelled(lint: &mut Lint<'_, '_>, vars: &Vars<'_>) {
    let assigned: HashSet<&str> = vars
        .assigned
        .iter()
        .map(|used| used.name.as_ref())
        .collect();
    let guarded = vars.guarded.iter().map(AsRef::as_ref);
    let mut candidates: Vec<&str> = assigned.iter().copied().chain(guarded).collect();
    candidates.sort_unstable();
    candidates.dedup();
    let mut seen = HashSet::new();
    for Use {
        name, span, safe, ..
    } in &vars.read
    {
        let name = name.as_ref();
        if assigned.contains(name)
            || vars.guarded.contains(name)
            || names::VARIABLES.contains(&name)
            || name.contains(|c: char| c.is_ascii_lowercase())
            || !seen.insert(name)
            || *safe
        {
            continue;
        }
        let near = candidates
            .iter()
            .filter(|other| other.len().abs_diff(name.len()) <= 2)
            .map(|other| (distance(name, other), *other))
            .min()
            .filter(|(distance, other)| *distance <= (other.len() >> 2).min(2));
        if let Some((_, near)) = near {
            lint.span(
                2153,
                Severity::Info,
                *span,
                format!("`{name}` is read but never set. Did you mean `{near}`?"),
            );
        }
    }
}
