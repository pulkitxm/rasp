/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use crate::marks::Marks;
use crate::verify::Node::Leaf;
use crate::verify::{is_trivia, is_word, string_lines, tokens};

const JOINED: [&str; 24] = [
    "<<=", ">>=", "...", "..=", "&&", "||", "<<", ">>", "==", "!=", "<=", ">=", "->", "=>", "::",
    "..", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=",
];
const MAX_SCAN: usize = 1 << 12;

pub(crate) fn joined_at(rest: &str) -> Option<&'static str> {
    let second = *rest.as_bytes().get(1)?;
    if !matches!(second, b'<' | b'>' | b'=' | b'.' | b'&' | b'|' | b':') {
        return None;
    }
    JOINED
        .iter()
        .find(|joined| rest.starts_with(**joined))
        .copied()
}

fn offset(text: &str, part: &str) -> Option<usize> {
    let at = part.as_ptr().addr().checked_sub(text.as_ptr().addr())?;
    text.get(at..)?.starts_with(part).then_some(at)
}

pub(crate) fn touches(first: &str, second: &str) -> bool {
    first.as_ptr().addr().plus(first.len()) == second.as_ptr().addr()
}

pub(crate) struct Joins<'a> {
    text: &'a str,
    tokens: &'a [&'a str],
    joined: Vec<bool>,
}

impl<'a> Joins<'a> {
    pub(crate) fn new(text: &'a str, tokens: &'a [&'a str]) -> Self {
        let mut joined = Vec::with_capacity(tokens.len());
        let mut operator = 0..0;
        for (index, token) in tokens.iter().enumerate() {
            let next = tokens.get(index.plus(1));
            let at = offset(text, token).unwrap_or(text.len());
            if !operator.contains(&at) {
                let length = text.get(at..).and_then(joined_at).map_or(0, str::len);
                operator = at..at.plus(length);
            }
            let end = at.plus(token.len());
            joined.push(
                operator.contains(&end) && next.and_then(|next| offset(text, next)) == Some(end),
            );
        }
        Self {
            text,
            tokens,
            joined,
        }
    }

    pub(crate) fn changed(&self, after: &Self, marks: Option<&[Marks; 2]>) -> Option<String> {
        let index = self.joined.iter().zip(&after.joined).enumerate().position(
            |(index, (is_joined, will_be_joined))| {
                is_joined != will_be_joined
                    && marks.is_none_or(|[before_marks, after_marks]| {
                        let (joins, marks) = if *is_joined {
                            (self, before_marks)
                        } else {
                            (after, after_marks)
                        };
                        joins.token(index).is_none_or(|token| {
                            if marks.knows(token) {
                                !marks.splits_after(token)
                            } else {
                                !self.is_free(index)
                            }
                        })
                    })
            },
        )?;
        Some(format!("{}{}", self.token(index)?, self.next(index)?))
    }

    pub(crate) fn operators(&self) -> Vec<String> {
        let mut found = Vec::new();
        for (index, _) in self
            .joined
            .iter()
            .enumerate()
            .filter(|(_, joined)| **joined)
        {
            if let (Some(first), Some(second), false) =
                (self.token(index), self.next(index), self.is_free(index))
            {
                found.push(format!("{index}{first}{second}"));
            }
        }
        found
    }

    fn token(&self, index: usize) -> Option<&'a str> {
        self.tokens.get(index).copied()
    }

    fn next(&self, index: usize) -> Option<&'a str> {
        self.token(index.plus(1))
    }

    fn previous(&self, index: usize) -> Option<&'a str> {
        self.token(index.checked_sub(1)?)
    }

    fn is_free(&self, index: usize) -> bool {
        match (self.token(index), self.next(index)) {
            (Some("|"), Some("|")) if matches!(self.previous(index), Some(">" | "}")) => true,
            (Some("&"), Some("&")) => !self.follows_operand(index),
            (Some("|"), Some("|")) => !self.follows_operand(index) || self.closes_parameters(index),
            (Some(">"), Some(">" | "=")) => self.closes_generics(index),
            (Some("<"), Some("<")) => self.opens_generics(index),
            _ => false,
        }
    }

    fn follows_operand(&self, index: usize) -> bool {
        let Some(last) = index.checked_sub(1) else {
            return false;
        };
        if matches!(self.written(index), "," | ";") {
            return false;
        }
        match self.token(last) {
            Some("}") => {
                let open = self.opening(last);
                open.is_none_or(|open| !self.is_arrow(open.saturating_sub(1)))
            }
            Some("]") => {
                let open = self.opening(last);
                open.is_none_or(|open| match self.previous(open) {
                    Some("!") => self.previous(open.saturating_sub(1)) != Some("#"),
                    before => before != Some("#"),
                })
            }
            Some(")" | "?") => true,
            Some(">") => !self.is_arrow(last) && self.closes_generics(last),
            Some(text) => {
                is_word(&Leaf(text)) && !is_prefix_keyword(text)
                    || text.starts_with('"')
                    || text.starts_with('\'') && text.len() > 1 && text.ends_with('\'')
            }
            None => false,
        }
    }

    fn is_arrow(&self, index: usize) -> bool {
        self.token(index) == Some(">") && matches!(self.previous(index), Some("-" | "="))
    }

    fn before(&self, index: usize) -> impl Iterator<Item = (usize, &'a str)> {
        let mut depth = 0_usize;
        self.tokens
            .iter()
            .copied()
            .enumerate()
            .take(index)
            .rev()
            .take(MAX_SCAN)
            .map_while(move |(index, token)| {
                let is_inside = depth > 0;
                match token {
                    ")" | "]" | "}" => depth = depth.plus(1),
                    "(" | "[" | "{" => depth = depth.checked_sub(1)?,
                    _ => {}
                }
                Some((!is_inside).then_some((index, token)))
            })
            .flatten()
    }

    fn opening(&self, close: usize) -> Option<usize> {
        let mut depth = 0_usize;
        let mut scan = (0..=close).rev().take(MAX_SCAN);
        scan.find(|index| {
            match self.token(*index) {
                Some(")" | "]" | "}") => depth = depth.plus(1),
                Some("(" | "[" | "{") => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0
        })
    }

    fn closes_generics(&self, index: usize) -> bool {
        let mut opened = 1_usize;
        for (index, token) in self.before(index) {
            match token {
                ";" => return false,
                ">" if !self.is_arrow(index) => opened = opened.plus(1),
                "<" => opened = opened.saturating_sub(1),
                _ => {}
            }
            if opened == 0 {
                return true;
            }
        }
        false
    }

    fn opens_generics(&self, index: usize) -> bool {
        let mut opened = 0_usize;
        let mut depth = 0_usize;
        for (index, token) in self.tokens.iter().enumerate().skip(index).take(MAX_SCAN) {
            match *token {
                "(" | "[" | "{" => depth = depth.plus(1),
                ")" | "]" | "}" if depth == 0 => return false,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ if depth > 0 => {}
                ";" => return false,
                "<" => opened = opened.plus(1),
                ">" if !self.is_arrow(index) => {
                    opened = opened.saturating_sub(1);
                    if opened == 0 {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn closes_parameters(&self, index: usize) -> bool {
        self.before(index)
            .find_map(|(index, token)| {
                if token == "|" {
                    return Some(self.previous(index) != Some("|") && !self.follows_operand(index));
                }
                let is_dropped = self.previous(index) != Some("|") && self.written(index) == "|";
                is_dropped.then_some(true)
            })
            .unwrap_or_default()
    }

    fn written(&self, index: usize) -> &'a str {
        self.token(index)
            .and_then(|token| self.text.get(..offset(self.text, token)?))
            .map(str::trim_end)
            .and_then(|text| text.get(text.len().checked_sub(1)?..))
            .unwrap_or_default()
    }
}

fn is_prefix_keyword(text: &str) -> bool {
    matches!(
        text,
        "return"
            | "in"
            | "match"
            | "if"
            | "while"
            | "break"
            | "else"
            | "mut"
            | "ref"
            | "as"
            | "move"
            | "yield"
            | "let"
            | "box"
            | "const"
            | "dyn"
            | "where"
            | "impl"
            | "async"
            | "unsafe"
            | "loop"
            | "static"
            | "for"
            | "pub"
            | "become"
            | "do"
    )
}

#[derive(Clone, Copy)]
pub(crate) struct Exact<'a> {
    pub(crate) text: &'a str,
    pub(crate) keeps_spaces: bool,
}

impl<'a> Exact<'a> {
    pub(crate) fn tokens(self) -> Vec<&'a str> {
        let mut found = Vec::new();
        let mut start = 0;
        let mut joined_until = 0;
        let mut is_apart = false;
        for (kind, token) in tokens(self.text) {
            let at = start;
            start = start.plus(token.len());
            if is_trivia(kind) {
                is_apart = true;
                continue;
            }
            if at < joined_until {
                continue;
            }
            if self.keeps_spaces && is_apart && !found.is_empty() {
                found.push(" ");
            }
            is_apart = false;
            let rest = self.text.get(at..).unwrap_or_default();
            if let Some(joined) = joined_at(rest) {
                joined_until = at.plus(joined.len());
                found.push(joined);
            } else if !self.keeps_spaces && token.ends_with('"') {
                found.extend(string_lines(token));
            } else {
                found.push(token);
            }
        }
        found
    }
}

pub(crate) fn reads_tokens(name: &str) -> bool {
    shows_their_text(name)
        || matches!(
            name,
            "quote" | "quote_spanned" | "parse_quote" | "parse_quote_spanned"
        )
}

pub(crate) fn shows_their_text(name: &str) -> bool {
    matches!(name, "stringify" | "concat" | "concat_bytes")
}

pub(crate) fn same_exact_tokens(name: &str, before: &str, after: &str) -> bool {
    let inner = |text| Exact {
        text: arguments(text),
        keeps_spaces: name == "stringify",
    };
    inner(before).tokens() == inner(after).tokens()
}

fn arguments(call: &str) -> &str {
    call.find(['(', '[', '{'])
        .zip(call.rfind([')', ']', '}']))
        .and_then(|(open, close)| call.get(open.plus(1)..close))
        .unwrap_or(call)
}
