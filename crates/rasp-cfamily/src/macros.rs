mod lines;
mod lists;
mod spelling;
mod statements;

pub use spelling::{Gap, may_quote};
pub use statements::{LITERAL, Piece, Statements};

use crate::budget;
use crate::kinds::{Kind, LangOpts};
use crate::raw_lexer::RawLexer;
use crate::verify::{
    has_line_break, is_only_joined_lines, is_raw_string, without_escaped_newlines,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::ops::Range;
use typed_arena::Arena;

const CONTROL: [&str; 12] = [
    "if", "else", "for", "while", "do", "switch", "case", "default", "try", "catch", "return",
    "goto",
];

const NEVER_IN_A_PLAIN_TYPE: [&str; 17] = [
    "*", "&", "&&", "^", "(", "[", "{", ";", "=", ",", "struct", "class", "union", "enum",
    "typename", "template", "##",
];

const TAKES_A_BLOCK_BEFORE: [&str; 4] = ["else", "catch", "__except", "__finally"];

#[derive(Debug, Clone, Copy)]
struct Word<'a> {
    code: &'a str,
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
    fn is_called(&self) -> bool {
        self.body.start > self.at + 1
    }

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
    words: Vec<Word<'a>>,
    partners: Vec<usize>,
    definitions: Vec<Definition<'a>>,
    by_name: FxHashMap<&'a str, Vec<usize>>,
}

struct Branches {
    before: Vec<Vec<usize>>,
    ends: Vec<Vec<Vec<usize>>>,
}

impl Branches {
    fn joined(self, last: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        let mut ends = self.ends.into_iter().chain([last]);
        let mut open = ends.next().unwrap_or_default();
        for end in ends
            .filter(|end| end.len() == open.len())
            .collect::<Vec<_>>()
        {
            for (known, starts) in open.iter_mut().zip(end) {
                known.extend(starts);
                known.sort_unstable();
                known.dedup();
            }
        }
        open
    }
}

fn is_a_word(code: &str) -> bool {
    code.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '$')
}

impl<'a> Source<'a> {
    pub fn read(text: &'a str, lang: LangOpts, strings: &'a Arena<String>) -> Self {
        let mut source = Self {
            text,
            words: words(text, lang, strings),
            partners: Vec::new(),
            definitions: Vec::new(),
            by_name: FxHashMap::default(),
        };
        source.find_partners();
        source.find_definitions();
        source
    }

    fn code(&self, at: usize) -> &'a str {
        self.words.get(at).map_or("", |word| word.code)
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
        let mut open: Vec<Vec<usize>> = Vec::new();
        let mut branches: Vec<Branches> = Vec::new();
        for (at, word) in self.words.iter().enumerate() {
            match word.code {
                "(" => open.push(vec![at]),
                ")" => {
                    for start in open.pop().into_iter().flatten() {
                        for (from, to) in [(start, at), (at, start)] {
                            if let Some(partner) = partners.get_mut(from) {
                                *partner = to;
                            }
                        }
                    }
                }
                "#" if word.breaks => match self.code(at + 1) {
                    "if" | "ifdef" | "ifndef" => branches.push(Branches {
                        before: open.clone(),
                        ends: Vec::new(),
                    }),
                    "else" | "elif" | "elifdef" | "elifndef" => {
                        if let Some(branch) = branches.last_mut() {
                            let end = std::mem::replace(&mut open, branch.before.clone());
                            branch.ends.push(end);
                        }
                    }
                    "endif" => {
                        if let Some(branch) = branches.pop() {
                            open = branch.joined(open);
                        }
                    }
                    _ => {}
                },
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

    fn unlike_a_type(&self) -> FxHashSet<&'a str> {
        let is_unlike = |definition: &&Definition<'a>| {
            definition.is_called()
                || definition
                    .body
                    .clone()
                    .any(|at| NEVER_IN_A_PLAIN_TYPE.contains(&self.code(at)))
        };
        let unlike = self.definitions.iter().filter(is_unlike);
        self.with_users(unlike.map(|definition| definition.name).collect())
    }

    fn ending_a_list(&self) -> FxHashSet<&'a str> {
        let mut queue = Vec::new();
        let mut ending_with: FxHashMap<&str, Vec<&'a str>> = FxHashMap::default();
        for definition in &self.definitions {
            let body = definition.body.clone();
            let Some(last) = body.end.checked_sub(1).filter(|_| !body.is_empty()) else {
                queue.push(definition.name);
                continue;
            };
            let code = self.code(last);
            if matches!(code, "," | "{") || definition.parameter(code).is_some() {
                queue.push(definition.name);
                continue;
            }
            let called = self
                .partner(last)
                .filter(|_| code == ")")
                .and_then(|open| open.checked_sub(1));
            let ending = called.map_or(code, |name| self.code(name));
            ending_with.entry(ending).or_default().push(definition.name);
        }
        let mut found = FxHashSet::default();
        while let Some(name) = queue.pop() {
            if found.insert(name) {
                queue.extend(ending_with.get(name).into_iter().flatten());
            }
        }
        found
    }

    #[must_use]
    pub fn names(&self) -> Names<'a> {
        let mut open: Vec<&str> = self
            .definitions
            .iter()
            .filter(|definition| self.is_open(definition))
            .map(|definition| definition.name)
            .collect();
        if !open.is_empty() {
            let pasting = self
                .definitions
                .iter()
                .filter(|definition| definition.body.clone().any(|at| self.code(at) == "##"));
            open.extend(pasting.map(|definition| definition.name));
        }
        Names {
            defined: self.by_name.keys().copied().collect(),
            unlike_a_type: self.unlike_a_type(),
            ending_a_list: self.ending_a_list(),
            open: self.with_users(open),
            taking_a_block: self.starting_with(&TAKES_A_BLOCK_BEFORE),
            ending_a_loop: self.starting_with(&["while"]),
        }
    }

    fn first_word(&self, definition: &Definition<'_>) -> Option<&'a str> {
        let mut at = definition.body.start;
        while at < definition.body.end {
            let code = self.code(at);
            let mut known = self.named(code).peekable();
            let is_empty =
                known.peek().is_some() && known.all(|(_, definition)| definition.body.is_empty());
            if !is_empty {
                return Some(code);
            }
            at = match self.partner(at + 1) {
                Some(close) if self.code(at + 1) == "(" => close + 1,
                _ => at + 1,
            };
        }
        None
    }

    #[must_use]
    pub fn called(&self) -> FxHashSet<&'a str> {
        self.definitions
            .iter()
            .filter(|definition| definition.is_called())
            .map(|definition| definition.name)
            .collect()
    }

    fn starting_with(&self, words: &[&'a str]) -> FxHashSet<&'a str> {
        let mut starting: FxHashMap<&str, Vec<&'a str>> = FxHashMap::default();
        for definition in &self.definitions {
            if let Some(first) = self.first_word(definition) {
                starting.entry(first).or_default().push(definition.name);
            }
        }
        let mut queue = words.to_vec();
        let mut found = FxHashSet::default();
        while let Some(first) = queue.pop() {
            for &name in starting.get(first).into_iter().flatten() {
                if found.insert(name) {
                    queue.push(name);
                }
            }
        }
        found
    }
}

fn spelled_out(code: &str) -> &str {
    match code {
        "%:" => "#",
        "%:%:" => "##",
        "<%" => "{",
        "%>" => "}",
        "<:" => "[",
        ":>" => "]",
        _ => code,
    }
}

fn words<'a>(text: &'a str, lang: LangOpts, strings: &'a Arena<String>) -> Vec<Word<'a>> {
    let mut lexer = RawLexer::new(text, lang);
    lexer.set_comment_retention(true);
    let mut words = budget::vec_for(text.len() / 4);
    let mut end = 0;
    let mut breaks = true;
    loop {
        let token = lexer.lex();
        let mut start = token.start as usize;
        breaks |= has_line_break(text.get(end..start).unwrap_or_default());
        if token.kind == Kind::Eof || budget::is_spent() {
            return words;
        }
        end = start + token.len as usize;
        if token.kind == Kind::Comment {
            breaks |= text
                .get(start..end)
                .is_some_and(|comment| comment.ends_with('\n'));
            continue;
        }
        let mut code = text.get(start..end).unwrap_or_default();
        while let Some((blank, rest)) = code.split_once('\n')
            && is_only_joined_lines(text.get(start..start + blank.len() + 1).unwrap_or_default())
        {
            start = end - rest.len();
            code = rest;
        }
        if code.is_empty() {
            continue;
        }
        if !is_raw_string(token.kind, code)
            && let Cow::Owned(joined) = without_escaped_newlines(code)
        {
            code = strings.alloc(joined);
        }
        words.push(Word {
            code: spelled_out(code),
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
    unlike_a_type: FxHashSet<&'a str>,
    ending_a_list: FxHashSet<&'a str>,
    open: FxHashSet<&'a str>,
    taking_a_block: FxHashSet<&'a str>,
    ending_a_loop: FxHashSet<&'a str>,
}

impl Names<'_> {
    #[must_use]
    pub fn is_unlike_a_type(&self, name: &str) -> bool {
        self.unlike_a_type.contains(name)
    }

    #[must_use]
    pub fn ends_a_list(&self, name: &str) -> bool {
        self.ending_a_list.contains(name)
    }
}
