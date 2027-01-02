use std::ops::Range;

use super::{
    COMMENT_ENDS, ENCLOSING_ENDS, apply_fixes, belongs_to_a_name, changes_a_name, is_rule_name,
    is_suppressed, separates, starts_a_reason, suppressions,
};
use crate::diagnostic::{Fix, LineIndex};
use crate::generate::Random;

struct OldSuppression {
    line: usize,
    is_everything: bool,
    rules: Vec<String>,
    names: Vec<Range<usize>>,
}

struct Named<'t> {
    words: Vec<(usize, &'t str)>,
    is_everything: bool,
}

fn before_the_comment_ends(word: &str) -> &str {
    let end = COMMENT_ENDS.iter().filter_map(|end| word.find(end)).min();
    end.and_then(|end| word.get(..end)).unwrap_or(word)
}

fn named_rules(tail: &str, start: usize) -> Named<'_> {
    let after_colon = tail.strip_prefix(':').unwrap_or(tail);
    let mut next = start + tail.len() - after_colon.len();
    let mut words: Vec<(usize, &str)> = Vec::new();
    let mut is_everything = true;
    for piece in after_colon.split_inclusive(separates) {
        let at = next;
        next += piece.len();
        let word = piece.trim_end_matches(separates);
        if starts_a_reason(word) {
            break;
        }
        let shown = before_the_comment_ends(word);
        let name = shown.split(ENCLOSING_ENDS).next().unwrap_or(shown);
        if name.is_empty() {
            is_everything &= !shown.contains(belongs_to_a_name);
        } else if name != "\\" {
            is_everything = false;
            for form in [name, shown, word] {
                if words.last() != Some(&(at, form)) {
                    words.push((at, form));
                }
            }
        }
        if shown != word || word.starts_with("--") {
            break;
        }
    }
    Named {
        words,
        is_everything,
    }
}

fn old_suppressions(text: &str, index: &LineIndex) -> Vec<OldSuppression> {
    let mut found = Vec::new();
    for at in memchr::memmem::find_iter(text.as_bytes(), b"rasp-ignore") {
        let line = index.line_of(at) + 1;
        let rest = text.get(at + "rasp-ignore".len()..).unwrap_or("");
        let (next_line, rest) = rest
            .strip_prefix("-next-line")
            .map_or((false, rest), |r| (true, r));
        let named = named_rules(rest.lines().next().unwrap_or(""), text.len() - rest.len());
        found.push(OldSuppression {
            line: if next_line { line + 1 } else { line },
            is_everything: named.is_everything,
            rules: named
                .words
                .iter()
                .map(|(_, word)| (*word).to_owned())
                .collect(),
            names: named
                .words
                .iter()
                .filter(|(_, word)| is_rule_name(word))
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
    names.sort_unstable_by_key(|name| (name.start, name.end));
    names.dedup();
    names
}

fn old_is_suppressed(suppressions: &[OldSuppression], line: usize, rule: &str) -> bool {
    let first = suppressions.partition_point(|s| s.line < line);
    suppressions
        .iter()
        .skip(first)
        .take_while(|s| s.line == line)
        .any(|s| s.is_everything || s.rules.iter().any(|r| r == rule))
}

fn old_apply_fixes(text: &str, mut edits: Vec<Fix>) -> Option<String> {
    edits.sort_by(|a, b| b.start.cmp(&a.start).then(b.end.cmp(&a.end)));
    let mut result = text.to_owned();
    let mut floor = usize::MAX;
    let mut removed = Vec::new();
    for edit in edits {
        if edit.end > floor
            || edit.start > edit.end
            || !result.is_char_boundary(edit.start)
            || !result.is_char_boundary(edit.end)
        {
            continue;
        }
        let (kept, after) = result.split_at(edit.end);
        let (left, gone) = kept.split_at(edit.start);
        let left = format!("{left}{}", edit.replacement);
        let is_space = |c: Option<char>| c.is_some_and(char::is_whitespace);
        let is_word = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
        if edit.end == floor
            && removed.contains(&floor)
            && is_space(gone.chars().next_back())
            && is_space(text.split_at(floor).1.chars().next())
            && is_word(after.chars().next())
            && is_word(left.chars().next_back())
        {
            continue;
        }
        if edit.start < edit.end {
            removed.push(edit.start);
        }
        result.replace_range(edit.start..edit.end, &edit.replacement);
        floor = edit.start;
    }
    (result != text).then_some(result)
}

const LONG_NAME: &str = "custom/yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy\
    yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy";

const MARKERS: [&str; 62] = [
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
    ": ",
    ":custom/one",
    "custom/one)",
    "%>",
    "--%>",
    "%}",
    "#}",
    "}}",
    "}",
    "--]]",
    "]]",
    "]",
    "*)",
    ")",
    "(",
    "\"",
    "'",
    "`",
    "|#",
    "#>",
    ">",
    "=#",
    "*@",
    "\\",
    "_",
    "-",
    "*",
];

#[test]
fn ignore_comments_are_read_like_the_old_parser_did() {
    let asked = [
        "no-em-dash",
        "no-comments",
        "secrets",
        "custom/one",
        "custom/",
        "custom/one)",
        "todo-comments",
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
        let ranges = old_names(&old);
        named += ranges.len();
        for start in 0..=text.len() {
            for end in [start, start + 1, start + 4] {
                let fix = Fix {
                    start,
                    end,
                    replacement: String::new(),
                };
                let changes = |name: &Range<usize>| name.start < end && name.end > start;
                assert_eq!(
                    changes_a_name(&new.names, &fix),
                    ranges.iter().any(changes),
                    "seed {seed}: {start}..{end} of {text:?}"
                );
            }
        }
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
