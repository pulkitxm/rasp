use std::collections::BTreeMap;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::{Kinds, Options};
use super::super::super::source::Source;

pub(super) fn multiple_string_literals(options: &mut Options<'_>) -> Check {
    let allowed = options.number("allowedDuplicates", 1);
    let ignored = options.pattern("ignoreStringsRegexp", "^\"\"$");
    let ignores_some = options.given("ignoreStringsRegexp") != Some("");
    let contexts = options.any_kinds("ignoreOccurrenceContext", "ANNOTATION");
    if contexts.has(Kind::StringLiteral) {
        options.refuse("ignoreOccurrenceContext");
    }
    Box::new(move |source, found| {
        let mut places: BTreeMap<&str, (Ref, usize)> = BTreeMap::new();
        for at in strings_outside(source, &contexts) {
            let text = source.text(at);
            if !(ignores_some && ignored.finds(text)) {
                places.entry(text).or_insert((at, 0)).1 += 1;
            }
        }
        for (text, (at, count)) in places {
            if count > allowed {
                found.node(source, at, format!("{text} appears {count} times"));
            }
        }
    })
}

fn strings_outside(source: &Source<'_, '_>, contexts: &Kinds) -> Vec<Ref> {
    let mut strings = Vec::new();
    let mut next = Some(source.tree.root());
    while let Some(at) = next {
        let kind = source.kind(at);
        if kind == Kind::StringLiteral {
            strings.push(at);
        }
        let inner = source.first(at).filter(|_| !contexts.has(kind));
        next = inner.or_else(|| {
            let mut above = std::iter::successors(Some(at), |at| source.parent(*at));
            above.find_map(|at| source.next(at))
        });
    }
    strings
}
