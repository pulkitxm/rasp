use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use similar::{Algorithm, DiffOp, DiffTag, capture_diff_slices};

use super::Span;
use super::stable::{self, Settled};

pub(crate) fn part(
    path: &Path,
    text: &str,
    settled: Settled,
    span: Option<Span>,
    format: impl Fn(&str) -> Result<String>,
) -> Settled {
    match (span, settled) {
        (
            Some(span),
            Settled::Becomes {
                text: formatted,
                seen,
            },
        ) => {
            let range = span.lines(text);
            if !crate::tools::compares_code(path) {
                let text = grow(text, &formatted, range, format);
                return Settled::Becomes { text, seen };
            }
            let part = Lines::new(text, &formatted).pick(range.0, range.1);
            if crate::tools::keeps_code(path, text, &part) {
                Settled::Becomes { text: part, seen }
            } else {
                Settled::Left("needs more than the chosen lines to be formatted".to_owned())
            }
        }
        (_, settled) => settled,
    }
}

fn grow(
    original: &str,
    formatted: &str,
    (start, end): (usize, usize),
    format: impl Fn(&str) -> Result<String>,
) -> String {
    let lines = Lines::new(original, formatted);
    let (before, after) = (counts(original), counts(formatted));
    let keeps_every_line = |part: &str| {
        let now = counts(part);
        let count = |of: &HashMap<String, usize>, key: &str| of.get(key).copied().unwrap_or(0);
        before.keys().chain(after.keys()).all(|key| {
            let (old, new) = (count(&before, key), count(&after, key));
            (old.min(new)..=old.max(new)).contains(&count(&now, key))
        })
    };
    let settles = |part: &str| match format(part) {
        Ok(first) if first == formatted => true,
        Ok(first) => matches!(
            stable::resume(part, first, &format),
            Ok(Settled::Becomes { text, .. }) if text == formatted
        ),
        Err(_) => false,
    };
    let is_whole = |part: &str| {
        part == original || part == formatted || (keeps_every_line(part) && settles(part))
    };
    let attempt =
        |start: usize, end: usize| Some(lines.pick(start, end)).filter(|part| is_whole(part));
    let count = lines.old.len();
    let mut more = 0_usize;
    while more < count {
        let (above, below) = (start.saturating_sub(more), end.saturating_add(more));
        if let Some(part) = attempt(above, below) {
            if more == 0 {
                return part;
            }
            return attempt(start, below)
                .or_else(|| attempt(above, end))
                .unwrap_or(part);
        }
        more = (more * 4).max(1);
    }
    formatted.to_owned()
}

struct Lines<'text> {
    old: Vec<&'text str>,
    new: Vec<&'text str>,
    ops: Vec<DiffOp>,
}

impl<'text> Lines<'text> {
    fn new(original: &'text str, formatted: &'text str) -> Self {
        let old: Vec<&str> = original.split_inclusive('\n').collect();
        let new: Vec<&str> = formatted.split_inclusive('\n').collect();
        let keys = |lines: &[&str]| lines.iter().map(|line| key(line)).collect::<Vec<_>>();
        let ops = capture_diff_slices(Algorithm::Myers, &keys(&old), &keys(&new));
        Self { old, new, ops }
    }

    fn pick(&self, start: usize, end: usize) -> String {
        let mut out = String::new();
        for op in &self.ops {
            let (old, new) = (op.old_range(), op.new_range());
            if old.len() == new.len() {
                for (line, replacement) in old.zip(new) {
                    let picked = if (start..=end).contains(&line) {
                        self.new.get(replacement)
                    } else {
                        self.old.get(line)
                    };
                    out.extend(picked.copied());
                }
                continue;
            }
            let touches = if op.tag() == DiffTag::Insert {
                old.start >= start && old.start <= end.saturating_add(1)
            } else {
                old.start <= end && old.end > start
            };
            let picked = if touches {
                self.new.get(new)
            } else {
                self.old.get(old)
            };
            out.extend(picked.unwrap_or_default().iter().copied());
        }
        out
    }
}

fn counts(text: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for line in text.lines() {
        let key = key(line);
        if key.contains(char::is_alphanumeric) {
            *counts.entry(key).or_default() += 1;
        }
    }
    counts
}

fn key(line: &str) -> String {
    let words: String = line.chars().filter(|c| c.is_alphanumeric()).collect();
    if words.is_empty() {
        line.split_whitespace().collect()
    } else {
        words
    }
}

#[cfg(test)]
mod tests {
    use anyhow::{Result, bail};

    use super::{super::Span, grow};

    fn tidy(text: &str) -> Result<String> {
        if text.contains('?') {
            bail!("cannot parse");
        }
        let mut out = String::new();
        for line in text.lines() {
            let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
            if !line.is_empty() {
                out.push_str(line.trim_end_matches(';'));
                out.push_str(";\n");
            }
        }
        Ok(out)
    }

    fn part(text: &str, span: Span) -> String {
        grow(text, &tidy(text).unwrap(), span.lines(text), tidy)
    }

    #[test]
    fn only_the_lines_of_the_range_change() {
        let text = "a  =  1\nb  =  2\nc  =  3\n";
        assert_eq!(part(text, Span::Lines(2, 2)), "a  =  1\nb = 2;\nc  =  3\n");
        assert_eq!(part(text, Span::Bytes(0, 3)), "a = 1;\nb  =  2\nc  =  3\n");
        assert_eq!(part(text, Span::Lines(9, 9)), text);
    }

    #[test]
    fn no_line_is_lost_or_doubled_whatever_the_range() {
        let text = "a(0)\n\na(1)\n\n\na(1)\n b(  2)\n\n\n";
        let words = |text: &str| tidy(text).unwrap();
        for start in 1..10 {
            for end in start..10 {
                assert_eq!(
                    words(&part(text, Span::Lines(start, end))),
                    words(text),
                    "{start}-{end}"
                );
            }
        }
    }

    #[test]
    fn a_line_that_moves_is_there_once_whatever_the_range() {
        let sorted = |text: &str| -> Result<String> {
            let lines: std::collections::BTreeSet<&str> = text.lines().map(str::trim).collect();
            let lines: Vec<&str> = lines.into_iter().collect();
            Ok(format!(" {}\n", lines.join("\n ")))
        };
        let text = "d\nb\nc\na\n";
        for start in 1..5 {
            for end in start..5 {
                let part = grow(
                    text,
                    &sorted(text).unwrap(),
                    Span::Lines(start, end).lines(text),
                    sorted,
                );
                let mut words: Vec<&str> = part.split_whitespace().collect();
                words.sort_unstable();
                assert_eq!(words, ["a", "b", "c", "d"], "{start}-{end}: {part}");
            }
        }
    }

    #[test]
    fn a_part_that_cannot_stand_alone_grows() {
        let pair = |text: &str| -> Result<String> {
            Ok(match text {
                "x\n(a\nb)\ny\n" | "X\n(a\nb)\ny\n" | "X\n[A\nB]\ny\n" | "x\n[A\nB]\ny\n" => {
                    "X\n[A\nB]\nY\n".to_owned()
                }
                _ => bail!("cannot parse"),
            })
        };
        let text = "x\n(a\nb)\ny\n";
        assert_eq!(grow(text, "X\n[A\nB]\nY\n", (1, 1), pair), "x\n[A\nB]\ny\n");
    }
}
