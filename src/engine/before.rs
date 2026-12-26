use std::ops::Range;

use super::{LONGEST_RULE, apply_fixes, is_suppressed, suppressions};
use crate::diagnostic::{Fix, LineIndex};
use crate::generate::Random;
use crate::rules;

struct OldSuppression {
    line: usize,
    rules: Vec<String>,
    names: Vec<Range<usize>>,
}

fn old_suppressions(text: &str, index: &LineIndex) -> Vec<OldSuppression> {
    let mut found = Vec::new();
    for at in memchr::memmem::find_iter(text.as_bytes(), b"rasp-ignore") {
        let line = index.line_of(at) + 1;
        let rest = text.get(at + "rasp-ignore".len()..).unwrap_or("");
        let (next_line, rest) = rest
            .strip_prefix("-next-line")
            .map_or((false, rest), |r| (true, r));
        let tail = rest.lines().next().unwrap_or("");
        let separates = |c: char| c.is_whitespace() || c == ',';
        let mut next = text.len() - rest.len();
        let words: Vec<(usize, &str)> = tail
            .split_inclusive(separates)
            .map(|piece| {
                let start = next;
                next += piece.len();
                (start, piece.trim_end_matches(separates))
            })
            .take_while(|(_, word)| {
                !word.starts_with("--") && !word.starts_with("*/") && !word.starts_with("-->")
            })
            .filter(|(_, word)| {
                !word.is_empty()
                    && word
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/')
            })
            .collect();
        found.push(OldSuppression {
            line: if next_line { line + 1 } else { line },
            rules: words.iter().map(|(_, word)| (*word).to_owned()).collect(),
            names: words
                .iter()
                .filter(|(_, word)| word.starts_with("custom/") || rules::meta(word).is_some())
                .map(|(start, word)| *start..start + word.len())
                .collect(),
        });
    }
    found.sort_by_key(|suppression| suppression.line);
    found
}

fn old_names(suppressions: &[OldSuppression]) -> Vec<Range<usize>> {
    let mut names: Vec<Range<usize>> = suppressions
        .iter()
        .flat_map(|suppression| suppression.names.iter().cloned())
        .collect();
    names.sort_by_key(|name| name.start);
    names.dedup();
    names
}

fn old_is_suppressed(suppressions: &[OldSuppression], line: usize, rule: &str) -> bool {
    let first = suppressions.partition_point(|s| s.line < line);
    suppressions
        .iter()
        .skip(first)
        .take_while(|s| s.line == line)
        .any(|s| s.rules.is_empty() || s.rules.iter().any(|r| r == rule))
}

fn old_apply_fixes(text: &str, mut edits: Vec<Fix>) -> Option<String> {
    edits.sort_by(|a, b| b.start.cmp(&a.start).then(b.end.cmp(&a.end)));
    let mut result = text.to_owned();
    let mut floor = usize::MAX;
    for edit in edits {
        if edit.end > floor
            || edit.start > edit.end
            || !result.is_char_boundary(edit.start)
            || !result.is_char_boundary(edit.end)
        {
            continue;
        }
        result.replace_range(edit.start..edit.end, &edit.replacement);
        floor = edit.start;
    }
    (result != text).then_some(result)
}

const LONG_NAME: &str = "custom/yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy\
    yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy";

const MARKERS: [&str; 35] = [
    LONG_NAME,
    "rasp-ignore",
    "rasp-ignore",
    "rasp-ignore ",
    "rasp-ignore-next-line",
    "rasp-ignore-next-line ",
    "rasp-ignore-nextline",
    "no-em-dash",
    "no-comments",
    "no-comments",
    "secrets",
    "custom/one",
    "custom/",
    "todo-comments",
    "other",
    " ",
    " ",
    " ",
    ",",
    ", ",
    ":",
    "--",
    " -- ",
    "*/",
    "-->",
    " -->",
    "//",
    "\n",
    "\n",
    "\r\n",
    "\r",
    "\t",
    "\u{a0}",
    "\u{e9}",
    "\u{2028}",
];

#[test]
fn ignore_comments_are_read_like_the_old_parser_did() {
    let asked = [
        "no-em-dash",
        "no-comments",
        "secrets",
        "custom/one",
        "custom/",
        LONG_NAME,
        "other",
        "rasp-ignore",
    ];
    let (mut silenced, mut named) = (0, 0);
    for seed in 0..40_000 {
        let text = Random::new(seed).text(&MARKERS, 30);
        let index = LineIndex::new(&text);
        let new = suppressions(&text, &index);
        let old = old_suppressions(&text, &index);
        assert_eq!(new.names, old_names(&old), "seed {seed}: {text:?}");
        named += new.names.len();
        for line in 0..text.lines().count() + 3 {
            for rule in asked {
                let hidden = old_is_suppressed(&old, line, rule);
                assert_eq!(
                    is_suppressed(&new, line, rule),
                    hidden,
                    "seed {seed}: {rule} on {line} of {text:?}"
                );
                silenced += usize::from(hidden);
            }
        }
    }
    assert!(silenced > 10_000 && named > 10_000, "{silenced} {named}");
    assert!(
        rules::CATALOG
            .iter()
            .all(|rule| rule.id.len() <= LONGEST_RULE),
        "a rule name is too long"
    );
}

#[test]
fn fixes_are_applied_like_the_old_replacements_were() {
    let pieces = ["a", "bc", "\u{e9}", "\u{1f980}", "\n", "\r\n", " "];
    let (mut changed, mut unchanged) = (0, 0);
    for seed in 0..60_000 {
        let random = &mut Random::new(seed);
        let text = random.text(&pieces, 16);
        let edits: Vec<Fix> = (0..random.below(8))
            .map(|_| {
                let start = random.below(text.len() + 3);
                let end = if random.chance(5) {
                    random.below(text.len() + 3)
                } else {
                    start + random.below(4)
                };
                let replacement = if random.chance(20) {
                    text.get(start..end).unwrap_or_default().to_owned()
                } else {
                    random.text(&pieces, 4)
                };
                Fix {
                    start,
                    end,
                    replacement,
                }
            })
            .collect();
        let new = apply_fixes(&text, edits.clone());
        assert_eq!(
            new,
            old_apply_fixes(&text, edits.clone()),
            "seed {seed}: {text:?} {edits:?}"
        );
        *(if new.is_some() {
            &mut changed
        } else {
            &mut unchanged
        }) += 1;
    }
    assert!(
        changed > 10_000 && unchanged > 5_000,
        "{changed} {unchanged}"
    );
}
