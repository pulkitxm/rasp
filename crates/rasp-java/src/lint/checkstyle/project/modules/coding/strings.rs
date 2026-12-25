use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::text::is_java_whitespace;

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
        let mut places: BTreeMap<Cow<'_, str>, (Ref, usize)> = BTreeMap::new();
        for at in strings_outside(source, &contexts) {
            let text = match source.kind(at) {
                Kind::TextBlockContent => {
                    Cow::Owned(format!("\"{}\"", block_text(source.text(at))))
                }
                _ => Cow::Borrowed(source.text(at)),
            };
            if !(ignores_some && ignored.finds(&text)) {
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

fn block_text(content: &str) -> String {
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    let content = content.replacen('\n', "", 1);
    let lines: Vec<&str> = content.trim_end_matches('\n').split('\n').collect();
    let blank = |line: &&str| line.chars().take_while(|c| is_java_whitespace(*c)).count();
    let indent = lines.iter().map(blank).min().unwrap_or(0);
    let cut = |line: &&str| -> String {
        let line: String = line.chars().skip(indent).collect();
        line.trim_end_matches(is_java_whitespace).to_owned()
    };
    lines.iter().map(cut).collect::<Vec<String>>().join("\n")
}

fn strings_outside(source: &Source<'_, '_>, contexts: &Kinds) -> Vec<Ref> {
    let mut strings = Vec::new();
    let mut next = Some(source.tree.root());
    while let Some(at) = next {
        let kind = source.kind(at);
        if matches!(kind, Kind::StringLiteral | Kind::TextBlockContent) {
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
