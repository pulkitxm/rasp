use std::collections::HashMap;

use anyhow::Result;

use super::aligned;
use super::discover::ConfigError;
use super::stable::MAX_PASSES;
use crate::child::Stopped;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Span {
    Lines(usize, usize),
    Bytes(usize, usize),
}

impl Span {
    fn lines(self, text: &str) -> (usize, usize) {
        match self {
            Self::Lines(start, end) => (start.saturating_sub(1), end.saturating_sub(1)),
            Self::Bytes(start, end) => {
                let line = |at: usize| {
                    text.as_bytes()
                        .get(..at.min(text.len()))
                        .map_or(0, |head| memchr::memchr_iter(b'\n', head).count())
                };
                (line(start), line(end))
            }
        }
    }
}

fn essence(line: &str) -> String {
    line.trim_end()
        .trim_end_matches([';', ','])
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '\'' { '"' } else { c })
        .collect()
}

fn plain(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

pub(super) fn usual_ending(lines: &[&str]) -> &'static str {
    let with = |ending: &str| lines.iter().filter(|line| line.ends_with(ending)).count();
    if with("\r\n") * 2 > with("\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn ending_of<'l>(line: &'l str, usual: &'l str) -> &'l str {
    line.strip_prefix(plain(line))
        .filter(|ending| ending.ends_with('\n'))
        .unwrap_or(usual)
}

fn push(out: &mut String, line: &str, ending: &str) {
    out.push_str(plain(line));
    if line.ends_with('\n') {
        out.push_str(ending);
    }
}

pub(super) fn push_with_endings(out: &mut String, old: &[&str], new: &[&str], usual: &str) {
    let is_paired = old.len() == new.len();
    for (at, line) in new.iter().enumerate() {
        let kept = old.get(at).filter(|_| is_paired);
        push(out, line, kept.map_or(usual, |old| ending_of(old, usual)));
    }
}

struct Hunks<'t> {
    old: Vec<&'t str>,
    new: Vec<&'t str>,
    diff: Vec<similar::DiffOp>,
    changed: Vec<bool>,
    yaml_lines: usize,
}

impl<'t> Hunks<'t> {
    fn new(original: &'t str, formatted: &'t str, yaml: Yaml) -> Self {
        let old: Vec<&str> = original.split_inclusive('\n').collect();
        let new: Vec<&str> = formatted.split_inclusive('\n').collect();
        let diff = similar::capture_diff_slices(
            similar::Algorithm::Patience,
            &old.iter().copied().map(essence).collect::<Vec<_>>(),
            &new.iter().copied().map(essence).collect::<Vec<_>>(),
        );
        let changed = diff
            .iter()
            .flat_map(|op| {
                let (old_range, new_range) = (op.old_range(), op.new_range());
                let is_paired = old_range.len() == new_range.len();
                let (first_old, first_new) = (old_range.start, new_range.start);
                let (old, new) = (&old, &new);
                old_range.map(move |line| {
                    let written = new.get(first_new + line - first_old);
                    !is_paired
                        || old.get(line).map(|line| plain(line)) != written.map(|line| plain(line))
                })
            })
            .collect();
        let is_fence = |line: &&str| line.trim_end() == "---";
        let yaml_lines = match yaml {
            Yaml::All => old.len(),
            Yaml::FrontMatter if old.first().is_some_and(is_fence) => old
                .iter()
                .skip(1)
                .position(is_fence)
                .map_or(0, |end| end + 1),
            Yaml::FrontMatter | Yaml::None => 0,
        };
        Self {
            old,
            new,
            diff,
            changed,
            yaml_lines,
        }
    }

    fn changes(&self, line: usize) -> bool {
        self.changed.get(line).copied().unwrap_or_default()
    }

    fn whole_runs(&self, start: usize, end: usize) -> (usize, usize) {
        let joins = |line: usize| {
            line < self.yaml_lines
                && (self.changes(line)
                    || self
                        .old
                        .get(line)
                        .is_some_and(|line| line.trim().is_empty()))
        };
        if !(start..=end.min(self.old.len())).any(|line| self.changes(line)) {
            return (start, end);
        }
        let (mut start, mut end) = (start, end);
        while start > 0 && joins(start) && joins(start - 1) {
            start -= 1;
        }
        while joins(end) && joins(end + 1) {
            end += 1;
        }
        (start, end)
    }

    fn within(&self, start: usize, end: usize) -> String {
        let usual = usual_ending(&self.old);
        let mut out = String::new();
        for op in &self.diff {
            let old_range = op.old_range();
            let new_range = op.new_range();
            if old_range.len() == new_range.len() {
                for (line, replacement) in old_range.zip(new_range) {
                    let old = self.old.get(line).copied().unwrap_or_default();
                    if (start..=end).contains(&line) {
                        let new = self.new.get(replacement).copied().unwrap_or_default();
                        push(&mut out, new, ending_of(old, usual));
                    } else {
                        out.push_str(old);
                    }
                }
                continue;
            }
            let touches = if old_range.is_empty() {
                old_range.start >= start && old_range.start <= end + 1
            } else {
                old_range.start <= end && old_range.end > start
            };
            if touches {
                for line in self.new.get(new_range).unwrap_or_default() {
                    push(&mut out, line, usual);
                }
            } else {
                out.extend(self.old.get(old_range).unwrap_or_default().iter().copied());
            }
        }
        out
    }
}

fn becomes(part: &str, formatted: &str, format: &impl Fn(&str) -> Result<String>) -> Result<bool> {
    let mut text = part.to_owned();
    for _ in 0..MAX_PASSES {
        let next = match format(&text) {
            Ok(next) => next,
            Err(error) if error.is::<Stopped>() || error.is::<ConfigError>() => return Err(error),
            Err(_) => return Ok(false),
        };
        if next == formatted {
            return Ok(true);
        }
        if next == text {
            return Ok(false);
        }
        text = next;
    }
    Ok(false)
}

fn writes_a_line_twice(part: &str, original: &str, formatted: &str) -> bool {
    let count = |text: &str| {
        let mut lines: HashMap<String, usize> = HashMap::new();
        for line in text
            .lines()
            .filter(|line| line.contains(char::is_alphanumeric))
        {
            *lines.entry(essence(line)).or_default() += 1;
        }
        lines
    };
    let (old, new) = (count(original), count(formatted));
    count(part)
        .iter()
        .any(|(line, times)| Some(times) > old.get(line).max(new.get(line)))
}

fn holds(
    part: &str,
    original: &str,
    formatted: &str,
    format: &impl Fn(&str) -> Result<String>,
) -> Result<bool> {
    Ok(part == original
        || part == formatted
        || !writes_a_line_twice(part, original, formatted) && becomes(part, formatted, format)?)
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Yaml {
    All,
    FrontMatter,
    None,
}

pub(super) struct Printer<F> {
    pub(super) yaml: Yaml,
    pub(super) format: F,
}

pub(super) fn only_ending(text: &str) -> Option<&'static str> {
    let ends = text.matches('\n').count();
    match text.matches("\r\n").count() {
        _ if ends == 0 => None,
        0 => Some("\n"),
        windows if windows == ends => Some("\r\n"),
        _ => None,
    }
}

fn with_endings_of(original: &str, part: &str) -> String {
    let hunks = Hunks::new(original, part, Yaml::None);
    hunks.within(0, hunks.old.len())
}

pub(super) fn formatted_part(
    original: &str,
    formatted: &str,
    span: Span,
    printer: &Printer<impl Fn(&str) -> Result<String>>,
) -> Result<String> {
    let part = chosen_part(original, formatted, span, printer)?;
    if !original.contains('\n') {
        return Ok(part);
    }
    let kept = with_endings_of(original, &part);
    if kept == original || kept == part || becomes(&kept, formatted, &printer.format)? {
        Ok(kept)
    } else {
        Ok(part)
    }
}

fn chosen_part(
    original: &str,
    formatted: &str,
    span: Span,
    printer: &Printer<impl Fn(&str) -> Result<String>>,
) -> Result<String> {
    let hunks = Hunks::new(original, formatted, printer.yaml);
    let (mut start, mut end) = span.lines(original);
    if hunks.yaml_lines == 0 {
        for part in aligned::parts(original, formatted, (start, end)) {
            if holds(&part, original, formatted, &printer.format)? {
                return Ok(part);
            }
        }
    }
    let mut step = 1;
    loop {
        (start, end) = hunks.whole_runs(start, end);
        let part = hunks.within(start, end);
        if holds(&part, original, formatted, &printer.format)? {
            return Ok(part);
        }
        if start == 0 && end >= hunks.old.len() {
            return Ok(formatted.to_owned());
        }
        start = start.saturating_sub(step);
        end = end.saturating_add(step);
        step *= 4;
    }
}

#[cfg(test)]
mod tests {
    use anyhow::{Result, bail};

    use super::{Printer, Span, Yaml};

    fn formatted_part(
        original: &str,
        formatted: &str,
        span: Span,
        yaml: Yaml,
        format: impl Fn(&str) -> Result<String>,
    ) -> Result<String> {
        super::formatted_part(original, formatted, span, &Printer { yaml, format })
    }

    const ORIGINAL: &str = "a  =  1\nb  =  2\nc  =  3\n";
    const FORMATTED: &str = "a = 1\nb = 2\nc = 3\n";

    #[expect(clippy::unnecessary_wraps, reason = "formatters return a result")]
    fn single_spaces(text: &str) -> Result<String> {
        Ok(text.replace("  ", " "))
    }

    #[test]
    fn only_the_lines_of_the_range_change() {
        for (span, expected) in [
            (Span::Lines(2, 2), "a  =  1\nb = 2\nc  =  3\n"),
            (Span::Bytes(0, 3), "a = 1\nb  =  2\nc  =  3\n"),
            (Span::Lines(9, 9), ORIGINAL),
        ] {
            assert_eq!(
                formatted_part(ORIGINAL, FORMATTED, span, Yaml::None, single_spaces).unwrap(),
                expected,
                "{span:?}"
            );
        }
    }

    #[test]
    fn each_line_of_a_range_keeps_its_ending() {
        for (original, expected) in [
            (
                "a  =  1\r\nb  =  2\r\nc  =  3\n",
                "a  =  1\r\nb = 2\r\nc  =  3\n",
            ),
            (
                "a  =  1\r\nb  =  2\nc  =  3\n",
                "a  =  1\r\nb = 2\nc  =  3\n",
            ),
            (
                "a  =  1\r\nb  =  2\nc  =  3\r\n",
                "a  =  1\r\nb = 2\nc  =  3\r\n",
            ),
        ] {
            for ending in ["\n", "\r\n"] {
                let formatted = FORMATTED.replace('\n', ending);
                let format = |text: &str| {
                    Ok(text
                        .replace("  ", " ")
                        .replace("\r\n", "\n")
                        .replace('\n', ending))
                };
                assert_eq!(
                    formatted_part(original, &formatted, Span::Lines(2, 2), Yaml::None, format)
                        .unwrap(),
                    expected,
                    "{original:?} {ending:?}"
                );
            }
        }
        let format = |_: &str| Ok("a = 1\nb = 2\n".to_owned());
        assert_eq!(
            formatted_part(
                "a  =  1\r\nb  =  2",
                "a = 1\nb = 2\n",
                Span::Lines(1, 1),
                Yaml::None,
                format
            )
            .unwrap(),
            "a = 1\r\nb  =  2"
        );
    }

    #[test]
    fn a_range_grows_until_its_result_reads_the_same() {
        let together = |text: &str| {
            if text.contains("a = 1\nb  =  2") || text.contains("a  =  1\nb = 2") {
                bail!("the first two lines belong together");
            }
            single_spaces(text)
        };
        assert_eq!(
            formatted_part(ORIGINAL, FORMATTED, Span::Lines(1, 1), Yaml::None, together).unwrap(),
            "a = 1\nb = 2\nc  =  3\n"
        );
        assert_eq!(
            formatted_part(
                ORIGINAL,
                FORMATTED,
                Span::Lines(1, 1),
                Yaml::None,
                |_| bail!("never")
            )
            .unwrap(),
            FORMATTED
        );
    }
    #[test]
    fn lines_of_yaml_that_change_together_stay_together() {
        let original = "a:\n    b: 'c\n\n      '\n    d: 1\ne: 2\nf:   3\n";
        let formatted = "a:\n  b: 'c\n\n    '\n  d: 1\ne: 2\nf: 3\n";
        let format = |_: &str| Ok(formatted.to_owned());
        let part = |span, yaml| formatted_part(original, formatted, span, yaml, format);
        assert_eq!(
            part(Span::Lines(2, 2), Yaml::All).unwrap(),
            "a:\n  b: 'c\n\n    '\n  d: 1\ne: 2\nf:   3\n"
        );
        assert_eq!(
            part(Span::Lines(2, 2), Yaml::FrontMatter).unwrap(),
            "a:\n  b: 'c\n\n      '\n    d: 1\ne: 2\nf:   3\n"
        );
        assert_eq!(part(Span::Lines(6, 6), Yaml::All).unwrap(), original);
    }
}
