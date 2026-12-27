use std::borrow::Cow;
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
        let mut places: BTreeMap<Cow<'_, str>, (Ref, usize)> = BTreeMap::new();
        for at in strings_outside(source, &contexts) {
            let text = match source.kind(at) {
                Kind::TextBlockContent => Cow::Owned(quoted(source.text(at))),
                _ => Cow::Borrowed(source.text(at)),
            };
            if !(ignores_some && ignored.finds(&text)) {
                places.entry(text).or_insert((at, 0)).1 += 1;
            }
        }
        for (text, (at, count)) in places {
            if count > allowed {
                let text = text.replace('\n', "\\n");
                found.node(source, at, format!("{text} appears {count} times"));
            }
        }
    })
}

fn quoted(block: &str) -> String {
    let block = block.replace("\r\n", "\n");
    let is_end = |c: char| {
        matches!(
            c,
            '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
    };
    let block = match block.split_once(is_end) {
        Some((before, after)) => format!("{before}{after}"),
        None => block,
    };
    let mut lines: Vec<&str> = block.split(is_end).collect();
    while lines.len() > 1 && lines.last().is_some_and(|line| line.is_empty()) {
        _ = lines.pop();
    }
    let indents = lines.iter().map(|line| {
        let spaces = line.chars().take_while(|c| is_space(*c));
        spaces.count()
    });
    let indent = indents.min().unwrap_or(0);
    let lines: Vec<String> = lines
        .iter()
        .map(|line| {
            line.trim_end_matches(is_space)
                .chars()
                .skip(indent)
                .collect()
        })
        .collect();
    format!("\"{}\"", lines.join("\n"))
}

const fn is_space(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || (c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}'))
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

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn a_text_block_is_compared_without_its_indent() {
        for (block, text) in [
            ("\n      a\tb\n      c", "\"a\tb\nc\""),
            ("\r\n      a\tb \r\n      c", "\"a\tb\nc\""),
            ("\n    q\n  ", "\"  q\n\""),
            ("\n  q\n", "\"q\""),
            ("\n     ", "\"\""),
            ("\n x", "\"x\""),
        ] {
            assert_eq!(quoted(block), text, "{block:?}");
        }
    }
}
