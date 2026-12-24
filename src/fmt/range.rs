use std::ops::Range;
use std::path::Path;

use anyhow::Result;

use super::Span;
use super::stable::{self, Settled};

type Key = fn(&str) -> String;
type Pair = (Range<usize>, Range<usize>);

const LONGEST_GAP: usize = 256;
const SURE: [usize; 2] = [12, 4];

const REFUSED: &str = "needs more than the chosen lines to be formatted";

fn as_written(line: &str) -> String {
    line.trim_end_matches(['\r', '\n']).to_owned()
}

fn without_space(line: &str) -> String {
    line.split_whitespace().collect()
}

pub(super) fn within(
    path: &Path,
    text: &str,
    formatted: String,
    span: Option<Span>,
    format: impl Fn(&str) -> Result<String>,
) -> std::result::Result<String, &'static str> {
    match span {
        Some(span) => chosen(path, text, &formatted, span, format),
        None => Ok(formatted),
    }
}

pub(super) fn chosen(
    path: &Path,
    text: &str,
    formatted: &str,
    span: Span,
    format: impl Fn(&str) -> Result<String>,
) -> std::result::Result<String, &'static str> {
    let ways: [(Key, bool); 4] = [
        (without_space, true),
        (as_written, true),
        (without_space, false),
        (as_written, false),
    ];
    let aligned = SURE
        .into_iter()
        .filter_map(|sure| aligned(text, formatted, span, sure));
    let compared = ways
        .into_iter()
        .filter_map(|(key, is_paired)| splice(text, formatted, span, key, is_paired));
    let mut tried: Vec<String> = Vec::new();
    for candidate in aligned.chain(compared) {
        if tried.contains(&candidate) {
            continue;
        }
        if candidate == text || candidate == formatted {
            return Ok(candidate);
        }
        if crate::tools::keeps_code(path, text, &candidate)
            && leads_to(&candidate, formatted, &format)
        {
            return Ok(candidate);
        }
        tried.push(candidate);
    }
    Err(REFUSED)
}

fn leads_to(candidate: &str, formatted: &str, format: impl Fn(&str) -> Result<String>) -> bool {
    matches!(
        stable::settle(candidate, format),
        Ok(Settled::Becomes { text, .. }) if text == formatted
    )
}

struct Letters {
    bytes: Vec<u8>,
    ends: Vec<usize>,
}

impl Letters {
    fn of(text: &str) -> Self {
        let mut bytes = Vec::with_capacity(text.len());
        let mut ends = Vec::new();
        for line in text.split_inclusive('\n') {
            let letters = line.split_whitespace().flat_map(str::bytes);
            bytes.extend(letters.map(|byte| if byte == b'\'' { b'"' } else { byte }));
            ends.push(bytes.len());
        }
        Self { bytes, ends }
    }

    fn lines_up_to(&self, at: usize) -> usize {
        self.ends.partition_point(|end| *end <= at)
    }

    fn first_line_up_to(&self, at: usize) -> usize {
        match at {
            0 => 0,
            _ => self.ends.partition_point(|end| *end < at) + 1,
        }
    }

    fn last_end(&self, within: &Range<usize>) -> Option<usize> {
        let lines = self.lines_up_to(within.end);
        let end = *self.ends.get(lines.checked_sub(1)?)?;
        (end >= within.start).then_some(end)
    }

    fn rest(&self, at: usize) -> &[u8] {
        self.bytes.get(at..).unwrap_or_default()
    }
}

fn gap(
    old: &Letters,
    new: &Letters,
    (at, to): (usize, usize),
    sure: usize,
) -> Option<(usize, usize)> {
    let is_same = |skipped: usize, added: usize| {
        let start = at + skipped;
        let line = old.lines_up_to(start);
        let left = old.ends.get(line).map_or(0, |end| end - start);
        let length = sure.min(left);
        let (Some(before), Some(after)) = (old.bytes.get(start..), new.bytes.get(to + added..))
        else {
            return false;
        };
        (length > 0 || after.is_empty()) && before.get(..length) == after.get(..length)
    };
    (1..=LONGEST_GAP).find_map(|size| {
        (0..=size)
            .map(|skipped| (skipped, size - skipped))
            .find(|(skipped, added)| is_same(*skipped, *added))
    })
}

fn aligned(text: &str, formatted: &str, span: Span, sure: usize) -> Option<String> {
    let (first, last) = span.lines(text);
    let (old, new) = (Letters::of(text), Letters::of(formatted));
    let mut pairs: Vec<Pair> = Vec::new();
    let mut done = (0, 0);
    let mut cut = |before: usize, after: usize| {
        if before >= done.0 && after >= done.1 && (before, after) != done {
            pairs.push((done.0..before, done.1..after));
            done = (before, after);
        }
    };
    let mut cut_at = |before: usize, after: usize| {
        cut(old.first_line_up_to(before), new.first_line_up_to(after));
        cut(old.lines_up_to(before), new.lines_up_to(after));
    };
    let (mut at, mut to) = (0, 0);
    while at < old.bytes.len() || to < new.bytes.len() {
        let same = old
            .rest(at)
            .iter()
            .zip(new.rest(to))
            .take_while(|(a, b)| a == b)
            .count();
        let line = old.lines_up_to(at.saturating_sub(1));
        for end in old
            .ends
            .get(line..)?
            .iter()
            .take_while(|end| **end <= at + same)
        {
            let there = to + end.checked_sub(at)?;
            if new.ends.binary_search(&there).is_ok() {
                cut_at(*end, there);
            }
        }
        (at, to) = (at + same, to + same);
        if at == old.bytes.len() && to == new.bytes.len() {
            break;
        }
        let (skipped, added) = gap(&old, &new, (at, to), sure)?;
        if let (Some(before), Some(after)) = (
            old.last_end(&(at..at + skipped)),
            new.last_end(&(to..to + added)),
        ) {
            cut_at(before, after);
        }
        (at, to) = (at + skipped, to + added);
    }
    cut(old.ends.len(), new.ends.len());
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let changed: Vec<&str> = formatted.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len());
    for (before, after) in pairs {
        let is_chosen = is_touched(&before, first, last);
        if is_chosen && is_swapped(&before, &after, first, last) {
            return None;
        }
        let picked = if is_chosen {
            changed.get(after)
        } else {
            lines.get(before)
        };
        out.extend(picked?.iter().copied());
    }
    Some(out)
}

fn is_swapped(before: &Range<usize>, after: &Range<usize>, first: usize, last: usize) -> bool {
    let reaches_out = before.start < first || before.end > last + 1;
    reaches_out && before.len() > 1 && before.len() == after.len()
}

const fn is_touched(before: &Range<usize>, first: usize, last: usize) -> bool {
    if before.start == before.end {
        before.start >= first && before.start <= last + 1
    } else {
        before.start <= last && before.end > first
    }
}

fn splice(text: &str, formatted: &str, span: Span, key: Key, is_paired: bool) -> Option<String> {
    let (first, last) = span.lines(text);
    let old: Vec<&str> = text.split_inclusive('\n').collect();
    let new: Vec<&str> = formatted.split_inclusive('\n').collect();
    let keys = |lines: &[&str]| lines.iter().map(|line| key(line)).collect::<Vec<_>>();
    let diff = similar::capture_diff_slices(similar::Algorithm::Myers, &keys(&old), &keys(&new));
    let mut out = String::with_capacity(text.len());
    for op in diff {
        let before = op.old_range();
        let after = op.new_range();
        let is_equal = matches!(op.tag(), similar::DiffTag::Equal);
        if is_equal || (is_paired && before.len() == after.len()) {
            for (line, replacement) in before.zip(after) {
                let pick = if (first..=last).contains(&line) {
                    new.get(replacement)
                } else {
                    old.get(line)
                };
                out.extend(pick.copied());
            }
            continue;
        }
        let is_chosen = is_touched(&before, first, last);
        if is_chosen && is_swapped(&before, &after, first, last) {
            return None;
        }
        let lines = if is_chosen {
            new.get(after)
        } else {
            old.get(before)
        };
        out.extend(lines.unwrap_or_default().iter().copied());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{REFUSED, Span, aligned, as_written, chosen, splice};

    const NESTED: &str = "[\n    {\n        \"a\": 1,\n        \"b\": {\n            \"c\": 2\n        }\n    }\n]\n";
    const FORMATTED: &str = "[\n  {\n    \"a\": 1,\n    \"b\": {\n      \"c\": 2\n    }\n  }\n]\n";

    fn squeeze(text: &str) -> String {
        text.split_whitespace().collect()
    }

    fn format(text: &str) -> String {
        if squeeze(text) == squeeze(FORMATTED) {
            FORMATTED.to_owned()
        } else {
            text.to_owned()
        }
    }

    #[test]
    fn every_line_of_a_nested_value_keeps_all_its_brackets() {
        let path = std::path::Path::new("a.json");
        for line in 1..=8 {
            let span = Span::Lines(line, line);
            let result = chosen(path, NESTED, FORMATTED, span, |text| Ok(format(text))).unwrap();
            assert_eq!(squeeze(&result), squeeze(NESTED), "line {line}");
            for (at, (old, new)) in NESTED.lines().zip(result.lines()).enumerate() {
                assert!(at + 1 == line || old == new, "line {line} changed {at}");
            }
        }
        let raw = splice(NESTED, FORMATTED, Span::Lines(3, 3), as_written, true).unwrap();
        assert_ne!(squeeze(&raw), squeeze(NESTED));
    }

    #[test]
    fn one_line_of_many_changes_alone() {
        let old: String = "f(){a}\n".repeat(5) + "\n\n" + &"f(){a}\n".repeat(5);
        let new = "f() {\n  a;\n}\n".repeat(5) + "\n" + &"f() {\n  a;\n}\n".repeat(5);
        let one = aligned(&old, &new, Span::Lines(3, 3), 12).unwrap();
        assert_eq!(
            one,
            old.replacen(
                "f(){a}\nf(){a}\nf(){a}\n",
                "f(){a}\nf(){a}\nf() {\n  a;\n}\n",
                1
            )
        );
        let gap = aligned(&old, &new, Span::Lines(6, 6), 12).unwrap();
        assert_eq!(gap, old.replacen("\n\n\n", "\n\n", 1));
        let all = aligned(&old, &new, Span::Lines(1, 12), 12).unwrap();
        assert_eq!(all, new);
    }

    #[test]
    fn a_choice_that_would_change_the_code_is_refused() {
        let path = std::path::Path::new("a.js");
        let result = chosen(
            path,
            "a\nk\nb\n",
            "a;\nk\nb;\n",
            Span::Lines(1, 1),
            |text| Ok(text.to_owned()),
        );
        assert_eq!(result, Err(REFUSED));
    }
}
