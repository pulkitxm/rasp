use crate::syntax::lexer::strip_shebang;
use crate::verify::Node::{self, Group, Leaf};
use crate::verify::{is_trivia, is_word, string_lines, tokens};

const JOINED: [&str; 24] = [
    "<<=", ">>=", "...", "..=", "&&", "||", "<<", ">>", "==", "!=", "<=", ">=", "->", "=>", "::",
    "..", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=",
];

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

#[derive(Default)]
pub(crate) struct Joins {
    opened: usize,
    in_parameters: bool,
    closed_at: Option<usize>,
}

impl Joins {
    pub(crate) fn leave_parameters(&mut self) {
        self.in_parameters = false;
    }

    pub(crate) fn single(&mut self, token: &str, nodes: &[Node<'_>]) {
        match token {
            "<" => self.opened += 1,
            ">" if self.opened > 0 => {
                self.opened -= 1;
                self.closed_at = Some(nodes.len() + 1);
            }
            "|" if self.in_parameters => self.in_parameters = false,
            "|" => self.in_parameters = !self.follows_operand(nodes),
            "=" => self.in_parameters = false,
            ";" => *self = Self::default(),
            _ => {}
        }
    }

    pub(crate) fn is_operator(&mut self, joined: &str, rest: &str, nodes: &[Node<'_>]) -> bool {
        let after = rest.get(joined.len()..).unwrap_or_default();
        match joined {
            "::" => false,
            "&&" => {
                let is_operator = self.follows_operand(nodes);
                if is_operator {
                    self.opened = 0;
                }
                is_operator
            }
            "||" if self.in_parameters => false,
            "||" => {
                let is_operator = self.follows_operand(nodes);
                if is_operator {
                    self.opened = 0;
                }
                is_operator
            }
            "<<" if opens_paths(after) => {
                self.opened += 2;
                false
            }
            ">>" | ">=" | ">>=" if self.opened > 0 => {
                let closed = joined.matches('>').count();
                self.opened = self.opened.saturating_sub(closed);
                self.closed_at = Some(nodes.len() + closed);
                false
            }
            "=>" => {
                *self = Self::default();
                true
            }
            "->" => true,
            _ => {
                self.in_parameters = false;
                true
            }
        }
    }

    fn follows_operand(&self, nodes: &[Node<'_>]) -> bool {
        match nodes {
            [.., Leaf(">")] => self.closed_at == Some(nodes.len()),
            [.., Leaf("#") | Leaf("!"), Group("[", _)] => false,
            [.., Group(..) | Leaf("?")] => true,
            [.., last @ Leaf(text)] => {
                is_word(last) && !is_prefix_keyword(text)
                    || text.starts_with('"')
                    || text.starts_with('\'') && text.len() > 1 && text.ends_with('\'')
            }
            [] => false,
        }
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

fn opens_paths(after: &str) -> bool {
    let end = after.find([';', '{', '}']).unwrap_or(after.len());
    let mut rest = after.get(..end).unwrap_or_default();
    while let Some((_, tail)) = rest.split_once('>') {
        if tail.trim_start().starts_with("::") {
            return true;
        }
        rest = tail;
    }
    false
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
            start += token.len();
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
                joined_until = at + joined.len();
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
    matches!(
        name,
        "stringify"
            | "concat"
            | "concat_bytes"
            | "quote"
            | "quote_spanned"
            | "parse_quote"
            | "parse_quote_spanned"
    )
}

pub(crate) fn same_exact_tokens(name: &str, before: &str, after: &str) -> bool {
    let inner = |text| Exact {
        text: arguments(text),
        keeps_spaces: name == "stringify",
    };
    inner(before).tokens() == inner(after).tokens()
}

fn arguments(call: &str) -> &str {
    let shebang = strip_shebang(call).unwrap_or(0);
    call.get(shebang..)
        .and_then(|call| {
            let open = call.find(['(', '[', '{'])?;
            let close = call.rfind([')', ']', '}'])?;
            call.get(open + 1..close)
        })
        .unwrap_or(call)
}
