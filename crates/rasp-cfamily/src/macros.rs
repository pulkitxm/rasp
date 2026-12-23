mod lines;
mod spelling;
mod statements;

pub use spelling::{Gap, may_quote};
pub use statements::{LITERAL, Piece, Statements};

use crate::kinds::{Kind, LangOpts};
use crate::raw_lexer::RawLexer;
use crate::verify::{has_line_break, is_only_joined_lines};
use rustc_hash::{FxHashMap, FxHashSet};
use std::ops::Range;

const CONTROL: [&str; 12] = [
    "if", "else", "for", "while", "do", "switch", "case", "default", "try", "catch", "return",
    "goto",
];

#[derive(Debug, Clone, Copy)]
struct Word {
    start: usize,
    end: usize,
    kind: Kind,
    breaks: bool,
}

#[derive(Debug)]
struct Definition<'a> {
    name: &'a str,
    at: usize,
    parameters: Vec<&'a str>,
    is_variadic: bool,
    body: Range<usize>,
}

impl Definition<'_> {
    fn parameter(&self, name: &str) -> Option<usize> {
        let name = if self.is_variadic && name == "__VA_OPT__" {
            "__VA_ARGS__"
        } else {
            name
        };
        self.parameters.iter().position(|known| *known == name)
    }
}

#[derive(Debug)]
pub struct Source<'a> {
    text: &'a str,
    words: Vec<Word>,
    partners: Vec<usize>,
    definitions: Vec<Definition<'a>>,
    by_name: FxHashMap<&'a str, Vec<usize>>,
}

fn is_a_word(code: &str) -> bool {
    code.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '$')
}

impl<'a> Source<'a> {
    pub fn read(text: &'a str, lang: LangOpts) -> Self {
        let mut source = Self {
            text,
            words: words(text, lang),
            partners: Vec::new(),
            definitions: Vec::new(),
            by_name: FxHashMap::default(),
        };
        source.find_partners();
        source.find_definitions();
        source
    }

    fn code(&self, at: usize) -> &'a str {
        self.words
            .get(at)
            .and_then(|word| self.text.get(word.start..word.end))
            .unwrap_or_default()
    }

    fn is_name(&self, at: usize) -> bool {
        self.words
            .get(at)
            .is_some_and(|word| !word.kind.is_literal())
            && is_a_word(self.code(at))
    }

    fn touches(&self, at: usize) -> bool {
        let before = at.checked_sub(1).and_then(|before| self.words.get(before));
        before
            .zip(self.words.get(at))
            .is_some_and(|(before, word)| {
                let gap = self.text.get(before.end..word.start).unwrap_or_default();
                gap.is_empty() || is_only_joined_lines(gap)
            })
    }

    fn find_partners(&mut self) {
        let mut partners = vec![usize::MAX; self.words.len()];
        let mut open = Vec::new();
        for at in 0..self.words.len() {
            match self.code(at) {
                "(" => open.push(at),
                ")" => {
                    if let Some(start) = open.pop() {
                        for (from, to) in [(start, at), (at, start)] {
                            if let Some(partner) = partners.get_mut(from) {
                                *partner = to;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.partners = partners;
    }

    fn partner(&self, at: usize) -> Option<usize> {
        self.partners
            .get(at)
            .copied()
            .filter(|partner| *partner != usize::MAX)
    }

    fn end_of_line(&self, at: usize) -> usize {
        self.words
            .iter()
            .enumerate()
            .skip(at)
            .find(|(_, word)| word.breaks)
            .map_or(self.words.len(), |(end, _)| end)
    }

    fn find_definitions(&mut self) {
        let mut definitions = Vec::new();
        let mut at = 0;
        while let Some(word) = self.words.get(at) {
            let is_definition = word.breaks
                && self.code(at) == "#"
                && self.code(at + 1) == "define"
                && self.is_name(at + 2);
            if !is_definition {
                at += 1;
                continue;
            }
            let end = self.end_of_line(at + 1);
            let name = at + 2;
            at = end;
            if name < end {
                definitions.push(self.definition(name, end));
            }
        }
        for (index, definition) in definitions.iter().enumerate() {
            self.by_name.entry(definition.name).or_default().push(index);
        }
        self.definitions = definitions;
    }

    fn definition(&self, at: usize, end: usize) -> Definition<'a> {
        let mut definition = Definition {
            name: self.code(at),
            at,
            parameters: Vec::new(),
            is_variadic: false,
            body: at + 1..end,
        };
        if self.code(at + 1) != "(" || !self.touches(at + 1) {
            return definition;
        }
        let close = (at + 2..end)
            .find(|&index| self.code(index) == ")")
            .unwrap_or(end);
        for index in at + 2..close {
            match self.code(index) {
                "..." => {
                    definition.is_variadic = true;
                    if matches!(self.code(index - 1), "," | "(") {
                        definition.parameters.push("__VA_ARGS__");
                    }
                }
                "," => {}
                name => definition.parameters.push(name),
            }
        }
        definition.body = (close + 1).min(end)..end;
        definition
    }

    fn named(&self, name: &str) -> impl Iterator<Item = (usize, &Definition<'a>)> {
        self.by_name
            .get(name)
            .into_iter()
            .flatten()
            .filter_map(|&index| Some((index, self.definitions.get(index)?)))
    }

    fn users(&self) -> FxHashMap<&'a str, Vec<usize>> {
        let mut users: FxHashMap<&str, Vec<usize>> = FxHashMap::default();
        for (index, definition) in self.definitions.iter().enumerate() {
            for at in definition.body.clone() {
                let code = self.code(at);
                if self.by_name.contains_key(code) {
                    let known = users.entry(code).or_default();
                    if known.last() != Some(&index) {
                        known.push(index);
                    }
                }
            }
        }
        users
    }

    fn with_users(&self, mut found: Vec<&'a str>) -> FxHashSet<&'a str> {
        let users = self.users();
        let mut names = FxHashSet::default();
        while let Some(name) = found.pop() {
            if names.insert(name) {
                found.extend(
                    users
                        .get(name)
                        .into_iter()
                        .flatten()
                        .filter_map(|&index| Some(self.definitions.get(index)?.name)),
                );
            }
        }
        names
    }

    fn is_open(&self, definition: &Definition<'_>) -> bool {
        let mut open = Vec::new();
        for at in definition.body.clone() {
            let code = self.code(at);
            match code {
                "(" | "[" | "{" => open.push(code),
                ")" | "]" | "}" => {
                    let is_closed = matches!(
                        (open.pop(), code),
                        (Some("("), ")") | (Some("["), "]") | (Some("{"), "}")
                    );
                    if !is_closed {
                        return true;
                    }
                }
                _ if open.is_empty() && (code == ";" || CONTROL.contains(&code)) => return true,
                _ => {}
            }
        }
        !open.is_empty()
    }

    #[must_use]
    pub fn names(&self) -> Names<'a> {
        let open = self
            .definitions
            .iter()
            .filter(|definition| self.is_open(definition))
            .map(|definition| definition.name)
            .collect();
        Names {
            defined: self.by_name.keys().copied().collect(),
            open: self.with_users(open),
        }
    }
}

fn words(text: &str, lang: LangOpts) -> Vec<Word> {
    let mut lexer = RawLexer::new(text, lang);
    lexer.set_comment_retention(true);
    let mut words = Vec::with_capacity(text.len() / 4);
    let mut end = 0;
    let mut breaks = true;
    loop {
        let token = lexer.lex();
        let start = token.start as usize;
        breaks |= has_line_break(text.get(end..start).unwrap_or_default());
        if token.kind == Kind::Eof {
            return words;
        }
        end = start + token.len as usize;
        if token.kind == Kind::Comment {
            breaks |= text
                .get(start..end)
                .is_some_and(|comment| comment.ends_with('\n'));
            continue;
        }
        words.push(Word {
            start,
            end,
            kind: token.kind,
            breaks: std::mem::take(&mut breaks),
        });
    }
}

#[derive(Debug, Default)]
pub struct Names<'a> {
    defined: FxHashSet<&'a str>,
    open: FxHashSet<&'a str>,
}
