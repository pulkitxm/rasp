use std::cell::{Cell, OnceCell};
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use rustc_hash::FxHashSet;

use crate::format::config::Configuration;
use crate::format::format;

static DEFAULT: LazyLock<Arc<Configuration>> = LazyLock::new(Arc::default);

pub fn default_settings() -> Arc<Configuration> {
    Arc::clone(&DEFAULT)
}

pub struct Formatter<'f> {
    find: &'f dyn Fn() -> Arc<Configuration>,
    found: OnceCell<Arc<Configuration>>,
}

impl<'f> Formatter<'f> {
    pub fn new(find: &'f dyn Fn() -> Arc<Configuration>) -> Self {
        Self {
            find,
            found: OnceCell::new(),
        }
    }

    pub fn settings(&self) -> &Configuration {
        self.found.get_or_init(self.find)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brace {
    pub gap: Range<usize>,
    pub item: Range<usize>,
    pub body: Option<Range<usize>>,
    pub is_member: bool,
}

pub struct Written<'w> {
    source: &'w str,
    formatter: &'w Formatter<'w>,
    moved: OnceCell<Vec<usize>>,
    wrapped: OnceCell<FxHashSet<usize>>,
    level: OnceCell<Option<&'w str>>,
    asked: Cell<usize>,
}

impl<'w> Written<'w> {
    pub const fn new(source: &'w str, formatter: &'w Formatter<'w>) -> Self {
        Self {
            source,
            formatter,
            moved: OnceCell::new(),
            wrapped: OnceCell::new(),
            level: OnceCell::new(),
            asked: Cell::new(0),
        }
    }

    pub const fn formatter(&self) -> &'w Formatter<'w> {
        self.formatter
    }

    pub fn settings(&self) -> &'w Configuration {
        self.formatter.settings()
    }

    fn level(&self) -> Option<&'w str> {
        *self.level.get_or_init(|| {
            let source = self.source;
            let lines = source.lines().filter(|line| !line.trim().is_empty());
            let (line, next) = lines
                .clone()
                .zip(lines.skip(1))
                .find(|(line, _)| line.ends_with('{'))?;
            blanks(next).strip_prefix(blanks(line))
        })
    }

    pub fn keeps_brace(&self, brace: &Brace) -> bool {
        self.keeps_brace_alone(brace)
            .unwrap_or_else(|| self.keeps_lines(&brace.gap))
    }

    fn keeps_brace_alone(&self, brace: &Brace) -> Option<bool> {
        let Brace {
            gap,
            item,
            body,
            is_member,
        } = brace;
        let length = item.len() - body.as_ref().map_or(0, Range::len);
        if self.asked.get() + length > self.source.len()
            || self.source.contains("swift-format-ignore")
        {
            return None;
        }
        let above = self.source.get(..item.start)?;
        let indentation = above.rsplit('\n').next()?;
        let depth = if indentation.is_empty() {
            0
        } else {
            let level = self.level().filter(|level| !level.is_empty())?;
            let depth = indentation.len().checked_div(level.len())?;
            (level.repeat(depth) == indentation).then_some(depth)?
        };
        let mut text = "do {\n".repeat(depth - usize::from(*is_member && depth > 0));
        if *is_member && depth > 0 {
            text.push_str("class A {\n");
        }
        text.push_str(indentation);
        let start = text.len();
        if let Some(body) = body {
            text.push_str(self.source.get(item.start..body.start)?);
            text.push_str("\nlet a = 1\n");
            text.push_str(self.source.get(body.end..item.end)?);
        } else {
            text.push_str(self.source.get(item.clone())?);
        }
        text.push('\n');
        text.push_str(&"}\n".repeat(depth));
        self.asked.set(self.asked.get() + text.len());
        let output = format(&text, self.settings()).ok()?;
        let place = |position: usize| Some(position.checked_sub(item.start)? + start);
        let gap = place(gap.start)?..place(gap.end)?;
        Some(has_none(&moved(&text, &output), &gap))
    }

    pub fn keeps_lines(&self, range: &Range<usize>) -> bool {
        let moved = self.moved.get_or_init(|| {
            format(self.source, self.settings())
                .ok()
                .filter(|text| text != self.source)
                .map_or_else(Vec::new, |text| moved(self.source, &text))
        });
        has_none(moved, range)
    }

    pub fn wraps(&self, gap: &Range<usize>, gaps: impl FnOnce() -> Vec<Range<usize>>) -> bool {
        self.wrapped
            .get_or_init(|| self.wrapped_among(gaps()))
            .contains(&gap.end)
    }

    fn wrapped_among(&self, mut gaps: Vec<Range<usize>>) -> FxHashSet<usize> {
        gaps.sort_unstable_by_key(|gap| gap.start);
        let mut joined = String::with_capacity(self.source.len());
        let mut places = Vec::with_capacity(gaps.len());
        let mut done = 0;
        for gap in gaps {
            joined.push_str(self.source.get(done..gap.start).unwrap_or_default());
            joined.push(' ');
            places.push((joined.len(), gap.end));
            done = gap.end;
        }
        joined.push_str(self.source.get(done..).unwrap_or_default());
        let moved = format(&joined, self.settings())
            .ok()
            .map(|text| moved(&joined, &text));
        places
            .into_iter()
            .filter(|(place, _)| {
                moved
                    .as_ref()
                    .is_none_or(|moved| moved.binary_search(place).is_ok())
            })
            .map(|(_, end)| end)
            .collect()
    }
}

fn has_none(moved: &[usize], range: &Range<usize>) -> bool {
    let next = moved.partition_point(|position| *position <= range.start);
    moved.get(next).is_none_or(|position| *position > range.end)
}

fn blanks(line: &str) -> &str {
    let text = line.trim_start_matches([' ', '\t']);
    line.strip_suffix(text).unwrap_or_default()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Word<'t> {
    text: &'t str,
    starts_line: bool,
}

fn words(text: &str) -> Vec<(usize, Word<'_>)> {
    let is_part = |letter: char| letter.is_alphanumeric() || letter == '_';
    let mut found = Vec::new();
    let mut starts_line = true;
    let mut rest = text.char_indices().peekable();
    while let Some((start, letter)) = rest.next() {
        if letter.is_whitespace() {
            starts_line |= matches!(letter, '\n' | '\r');
            continue;
        }
        let mut end = start + letter.len_utf8();
        while is_part(letter)
            && let Some((position, next)) = rest.next_if(|(_, next)| is_part(*next))
        {
            end = position + next.len_utf8();
        }
        let text = text.get(start..end).unwrap_or_default();
        found.push((start, Word { text, starts_line }));
        starts_line = false;
    }
    found
}

const FARTHEST_MATCH: usize = 32;
const WORDS_OF_A_MATCH: usize = 3;

fn next_match(old: &[(usize, Word<'_>)], new: &[(usize, Word<'_>)]) -> Option<(usize, usize)> {
    let is_match = |(skipped, added): &(usize, usize)| {
        let (Some(old), Some(new)) = (old.get(*skipped..), new.get(*added..)) else {
            return false;
        };
        (!old.is_empty() && !new.is_empty() || old.len() == new.len())
            && old
                .iter()
                .zip(new)
                .take(WORDS_OF_A_MATCH)
                .all(|((_, old), (_, new))| old.text == new.text)
    };
    (1..=FARTHEST_MATCH)
        .flat_map(|distance| (0..=distance).map(move |skipped| (skipped, distance - skipped)))
        .find(is_match)
}

fn moved(source: &str, output: &str) -> Vec<usize> {
    let (old, new) = (words(source), words(output));
    let (mut old, mut new) = (old.as_slice(), new.as_slice());
    let mut found = Vec::new();
    let mut follows = true;
    while let [(position, word), rest @ ..] = old {
        if let Some((_, same)) = new.first().filter(|(_, other)| other.text == word.text) {
            if !follows || same.starts_line != word.starts_line {
                found.push(*position);
            }
            follows = true;
            (old, new) = (rest, new.get(1..).unwrap_or_default());
            continue;
        }
        let (skipped, added) = next_match(old, new).unwrap_or((1, 1));
        let (gone, rest) = old.split_at(skipped.min(old.len()));
        found.extend(gone.iter().map(|(position, _)| *position));
        (old, new) = (rest, new.get(added..).unwrap_or_default());
        follows = false;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::moved;

    fn words_moved(source: &str, output: &str) -> Vec<String> {
        moved(source, output)
            .iter()
            .map(|position| {
                let rest = source.get(*position..).unwrap();
                rest.split_whitespace().next().unwrap().to_owned()
            })
            .collect()
    }

    #[test]
    fn only_words_with_another_neighbour_or_line_have_moved() {
        for (source, output, expected) in [
            ("a b\n{\n  c\n}\n", "a   b\n  {\n    c\n  }\n", ""),
            ("a b\n{\n  c\n}\n", "a b {\n  c\n}\n", "{"),
            ("if (a) {\n} b\n{\n}\n", "if a {\n} b\n{\n}\n", "(a) a) ) {"),
            ("a; b; c\n\n{\n", "a\nb\nc\n{\n", "; b; ; c"),
            (
                "import B\nimport A\nf()\n{\n",
                "import A\nimport B\nf()\n{\n",
                "B import A f()",
            ),
            (
                "a\n/// one two\nb\n{\n",
                "a\n/// one\n/// two\nb\n{\n",
                "two",
            ),
        ] {
            assert_eq!(words_moved(source, output).join(" "), expected, "{source}");
        }
    }
}
