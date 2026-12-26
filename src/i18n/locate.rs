use std::collections::HashMap;

use crate::diagnostic::LineIndex;

const LONG_LINE: usize = 1024;
const SHOWN: usize = 240;
const QUOTES: [char; 3] = ['"', '\'', '`'];

pub(crate) struct Line<'t> {
    text: &'t str,
    index: Option<Index<'t>>,
}

struct Index<'t> {
    quoted: [HashMap<&'t str, usize>; 3],
    words: HashMap<&'t str, usize>,
    columns: LineIndex,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c| !is_word(c)).filter(|word| !word.is_empty())
}

fn first_words(text: &str) -> HashMap<&str, usize> {
    let mut found = HashMap::new();
    let mut at = 0;
    for part in text.split_inclusive(|c| !is_word(c)) {
        _ = found
            .entry(part.trim_end_matches(|c| !is_word(c)))
            .or_insert(at);
        at += part.len();
    }
    found
}

fn between_quotes(text: &str, quote: char) -> HashMap<&str, usize> {
    let mut found = HashMap::new();
    let mut open = None;
    for (at, _) in text.match_indices(quote) {
        if let Some(open) = open
            && let Some(inner) = text.get(open + 1..at)
        {
            _ = found.entry(inner).or_insert(open);
        }
        open = Some(at);
    }
    found
}

impl<'t> Index<'t> {
    fn new(text: &'t str) -> Self {
        Self {
            quoted: QUOTES.map(|quote| between_quotes(text, quote)),
            words: first_words(text),
            columns: LineIndex::new(text),
        }
    }
}

impl<'t> Line<'t> {
    pub(crate) fn new(text: &'t str) -> Self {
        let index = Self::is_long(text).then(|| Index::new(text));
        Self { text, index }
    }

    pub(crate) const fn is_long(text: &str) -> bool {
        text.len() > LONG_LINE
    }

    fn quoted(&self, needle: &str) -> Option<usize> {
        QUOTES
            .into_iter()
            .enumerate()
            .find_map(|(which, quote)| match &self.index {
                Some(index) if !needle.contains(quote) => {
                    index.quoted.get(which)?.get(needle).copied()
                }
                _ => self.text.find(&format!("{quote}{needle}{quote}")),
            })
    }

    fn word(&self, needle: &str) -> Option<usize> {
        if let Some(index) = &self.index {
            if !needle.is_empty() && needle.chars().all(is_word) {
                return index.words.get(needle).copied();
            }
            if !words(needle).all(|word| index.words.contains_key(word)) {
                return None;
            }
        }
        let mut from = 0;
        while let Some(found) = self.text.get(from..).and_then(|rest| rest.find(needle)) {
            let at = from + found;
            let before = self
                .text
                .get(..at)
                .and_then(|text| text.chars().next_back());
            let after = self
                .text
                .get(at + needle.len()..)
                .and_then(|text| text.chars().next());
            if !before.is_some_and(is_word) && !after.is_some_and(is_word) {
                return Some(at);
            }
            from = at + needle.len().max(1);
        }
        None
    }

    pub(crate) fn columns(&self, key: &str, separator: &str) -> Option<(usize, usize)> {
        let (byte, width) = self.locate(key, separator).or_else(|| {
            let indent = self.text.len() - self.text.trim_start().len();
            (indent < self.text.len()).then_some((indent, 0))
        })?;
        let column = self.index.as_ref().map_or_else(
            || self.text.get(..byte).map_or(0, |text| text.chars().count()) + 1,
            |index| index.columns.position(self.text, byte).1,
        );
        Some((column, column + width))
    }

    pub(crate) fn shown(&self) -> String {
        if self.text.len() <= SHOWN {
            return self.text.to_owned();
        }
        self.text.chars().take(SHOWN).collect()
    }

    fn locate(&self, key: &str, separator: &str) -> Option<(usize, usize)> {
        if key.is_empty() {
            return None;
        }
        let leaf = key.rsplit(separator).next().unwrap_or(key);
        let leaf = leaf.rsplit(':').next().unwrap_or(leaf);
        let width = |needle: &str| needle.chars().count();
        [key, leaf]
            .into_iter()
            .filter(|needle| !needle.is_empty())
            .find_map(|needle| Some((self.quoted(needle)? + 1, width(needle))))
            .or_else(|| {
                [key, leaf]
                    .into_iter()
                    .find_map(|needle| Some((self.word(needle)?, width(needle))))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Index, LONG_LINE, Line};

    #[test]
    fn long_lines_give_the_same_places_as_short_ones() {
        let parts = [
            "\"a.b\"",
            "'c'",
            "`d-e`",
            "f g",
            "\u{e9}h",
            "\"\"",
            "\"c\": 'x'",
            "_i",
            "a.b.c",
            "h",
            "\"it's\"",
            "'say \"c\"'",
            "k:c",
            "\u{65e5}\u{672c}",
            "g",
            "de",
        ];
        let keys = [
            "a.b",
            "c",
            "d-e",
            "f",
            "f g",
            "h",
            "\u{e9}h",
            "it's",
            "k:c",
            "x.c",
            "a.c",
            "b",
            "i",
            "_i",
            "say \"c\"",
            "\u{65e5}\u{672c}",
            "\u{672c}",
            "",
            ".",
            "a.",
            "d",
            "e",
            "zz",
            "-",
        ];
        for first in parts {
            for second in parts {
                for between in ["", " ", ", ", "."] {
                    let text = format!("{first}{between}{second}");
                    let short = Line {
                        text: &text,
                        index: None,
                    };
                    let long = Line {
                        text: &text,
                        index: Some(Index::new(&text)),
                    };
                    for key in keys {
                        assert_eq!(
                            long.columns(key, "."),
                            short.columns(key, "."),
                            "{key:?} in {text:?}"
                        );
                    }
                }
            }
        }
        assert!(Line::new(&"a".repeat(LONG_LINE + 1)).index.is_some());
    }
}
