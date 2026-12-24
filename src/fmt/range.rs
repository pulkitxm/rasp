use std::path::Path;

use anyhow::Result;

use super::Span;
use super::stable::{self, Settled};

type Key = fn(&str) -> String;

const REFUSED: &str = "needs more than the chosen lines to be formatted";

fn as_written(line: &str) -> String {
    line.to_owned()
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
    let mut tried: Vec<String> = Vec::new();
    for (key, is_paired) in ways {
        let candidate = splice(text, formatted, span, key, is_paired);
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

fn splice(text: &str, formatted: &str, span: Span, key: Key, is_paired: bool) -> String {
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
        let is_touched = if before.is_empty() {
            before.start >= first && before.start <= last + 1
        } else {
            before.start <= last && before.end > first
        };
        let lines = if is_touched {
            new.get(after)
        } else {
            old.get(before)
        };
        out.extend(lines.unwrap_or_default().iter().copied());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{REFUSED, Span, as_written, chosen, splice};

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
        let raw = splice(NESTED, FORMATTED, Span::Lines(3, 3), as_written, true);
        assert_ne!(squeeze(&raw), squeeze(NESTED));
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
