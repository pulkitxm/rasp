use std::collections::HashMap;

use super::super::super::tree::{Kind, Ref};
use super::super::source::Source;
use super::Place;

const CHECKS: [&str; 2] = ["RedundantModifier", "WhitespaceAround"];
const MOST: usize = 60;

struct Step {
    is_deep: bool,
    kinds: Option<Vec<Kind>>,
}

pub(super) struct Query(Vec<Step>);

impl Query {
    pub(super) fn is_exact_for(checks: Option<&str>) -> bool {
        checks.is_some_and(|checks| CHECKS.contains(&checks))
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        let mut rest = text.trim();
        let mut steps = Vec::new();
        while !rest.is_empty() {
            rest = rest.strip_prefix('/')?;
            let deep = rest.strip_prefix('/');
            let is_deep = deep.is_some();
            rest = deep.unwrap_or(rest);
            let end = rest.find('/').unwrap_or(rest.len());
            steps.push(Step {
                is_deep,
                kinds: kinds(rest[..end].trim())?,
            });
            rest = &rest[end..];
        }
        (!steps.is_empty() && steps.len() < MOST).then_some(Self(steps))
    }

    pub(super) fn places(&self, source: &Source<'_, '_>) -> HashMap<Place, (Kind, bool)> {
        let mut places: HashMap<Place, (Kind, bool)> = HashMap::new();
        let mut reached: HashMap<Ref, (u64, u64)> = HashMap::new();
        for at in source.tree.walk() {
            let parent = source.parent(at).and_then(|parent| reached.get(&parent));
            let (own, above) = parent.copied().unwrap_or((1, 1));
            let kind = source.kind(at);
            let mine = self.matched(kind, own, above);
            reached.insert(at, (mine, above | mine));
            let place = source
                .file
                .token_finding("", source.start(at), String::new());
            let is_found = mine >> self.0.len() & 1 == 1;
            let place = (place.line, place.column.unwrap_or(0));
            let known = places.get(&place).filter(|(outer, _)| *outer == kind);
            let is_found = is_found || known.is_some_and(|(_, is_found)| *is_found);
            places.insert(place, (kind, is_found));
        }
        places
    }

    fn matched(&self, kind: Kind, parent: u64, above: u64) -> u64 {
        let steps = self.0.iter().enumerate();
        let found = steps.filter(|(index, step)| {
            let from = if step.is_deep { above } else { parent };
            let has_kind = step
                .kinds
                .as_ref()
                .is_none_or(|kinds| kinds.contains(&kind));
            from >> index & 1 == 1 && has_kind
        });
        found.fold(0, |all, (index, _)| all | 1 << (index + 1))
    }
}

fn kinds(test: &str) -> Option<Option<Vec<Kind>>> {
    if test == "*" {
        return Some(None);
    }
    let Some(names) = test.strip_prefix('(') else {
        return Some(Some(vec![Kind::parse(test)?]));
    };
    let names = names.strip_suffix(')')?.split('|');
    let kinds: Option<Vec<Kind>> = names.map(|name| Kind::parse(name.trim())).collect();
    kinds.map(Some)
}
