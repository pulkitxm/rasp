#![expect(
    clippy::string_slice,
    reason = "the old code is kept as it was, and a panic fails the test"
)]

use super::{Braces, FLUID_IN_CODE, Tags};
use crate::generate::Random;

fn after_comment(text: &str, from: usize) -> Option<usize> {
    let opened = text[from..].trim_start_matches(['-', '~']).trim_start();
    let at = text.len() - opened.len();
    let ends: &[&str] = if opened.starts_with("/*") {
        &["*/"]
    } else if opened.starts_with("!--") {
        &["--}}", "--~}}"]
    } else {
        &[]
    };
    ends.iter()
        .filter_map(|end| text[at..].find(end))
        .min()
        .map(|end| at + end)
}

fn balanced(text: &str) -> Option<usize> {
    let mut open = 0_usize;
    for (at, next) in text.char_indices() {
        match next {
            '{' => open += 1,
            '}' => open = open.checked_sub(1)?,
            _ => {}
        }
        if open == 0 {
            return (at > 0).then_some(at + 1);
        }
    }
    None
}

fn tag_end(text: &str, start: usize, braces: Braces) -> Option<usize> {
    let rest = &text[start..];
    let close = if rest.starts_with("{%") {
        "%}"
    } else if rest.starts_with("{#") {
        "#}"
    } else if braces != Braces::None && rest.starts_with("{{{") {
        "}}}"
    } else if braces != Braces::None && rest.starts_with("{{") {
        "}}"
    } else if braces == Braces::Fluid
        || braces == Braces::FluidInCode
            && FLUID_IN_CODE
                .as_ref()
                .is_some_and(|fluid| fluid.is_match(rest))
    {
        return Some(start + balanced(rest)?);
    } else {
        return None;
    };
    let mut from = start + close.len();
    if close == "}}" {
        from = after_comment(text, from).unwrap_or(from);
    }
    Some(from + text[from..].find(close)? + close.len())
}

pub(super) fn is_escaped(text: &str, at: usize) -> bool {
    let before = &text.as_bytes()[..at];
    let backslashes = before.iter().rev().take_while(|byte| **byte == b'\\');
    backslashes.count() % 2 == 1
}

const PIECES: [&str; 32] = [
    "{", "{", "}", "}", "{{", "{{{", "}}", "}}}", "{%", "%}", "{#", "#}", "{{-", "{{~", "/*", "*/",
    "!--", "--", "--}}", "--~}}", "{{!--", "~", "->", "f:a(", "a.b", ":", "\n", " ", " ", "\\",
    "\"", "\u{e9}",
];

#[test]
fn tags_end_where_the_old_search_ended_them() {
    let kinds = [
        Braces::None,
        Braces::Double,
        Braces::Fluid,
        Braces::FluidInCode,
    ];
    let mut found = 0;
    for seed in 0..30_000 {
        let random = &mut Random::new(seed);
        let text = random.text(&PIECES, 40);
        let mut starts: Vec<usize> = text.match_indices('{').map(|(at, _)| at).collect();
        for _ in 0..random.below(8) {
            let (one, other) = (random.below(starts.len()), random.below(starts.len()));
            if !starts.is_empty() {
                starts.swap(one, other);
            }
        }
        let mut tags = Tags::default();
        for start in starts {
            let braces = kinds[random.below(kinds.len())];
            let old = tag_end(&text, start, braces);
            assert_eq!(
                tags.end(&text, start, braces),
                old,
                "seed {seed}: {start} {braces:?} {text:?}"
            );
            found += usize::from(old.is_some());
        }
    }
    assert!(found > 30_000, "{found}");
}

#[test]
fn scripts_track_backslashes_like_the_old_count() {
    let pieces = [
        "<script>",
        "</script>",
        "\\",
        "\\",
        "\\\\",
        "\"",
        "'",
        "`",
        "{{ a }}",
        "{% b %}",
        "\n",
        "c",
        "<style>",
        "</style>",
        "\u{e9}",
    ];
    for seed in 0..20_000 {
        let text = Random::new(seed).text(&pieces, 40);
        drop(super::format_html("a.html", &text, |hidden| {
            Ok::<_, ()>(hidden.to_owned())
        }));
    }
}
