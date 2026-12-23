/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::Options;
use crate::arena::Arena;
use crate::ast::{BinaryOp, Data, Id, LiteralKind};
use crate::edit::{Replacement, apply};
use crate::format::{MAX_WIDTH, Parsed};
use crate::text::{
    first_break, is_guava_whitespace, last_line_width, line_separator, lines, span, width,
};
use crate::token::SyntaxError;
use std::collections::{BTreeMap, VecDeque};

const LIMIT: usize = MAX_WIDTH as usize;

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "passing options by reference keeps callers uniform"
)]
pub(crate) fn wrap(source: &str, options: &Options) -> Result<String, SyntaxError> {
    if !lines(source).any(|line| line.contains('"') && width(line) > LIMIT) {
        return Ok(source.to_owned());
    }
    let parsed = Parsed::new(source)?;
    let replacements = find(&parsed);
    if replacements.is_empty() {
        return Ok(source.to_owned());
    }
    let wanted: Vec<_> = replacements
        .iter()
        .map(|replacement| replacement.range.clone())
        .collect();
    let formatted = apply(source, &parsed.layout(options, &wanted)?);
    if formatted == source {
        return Ok(apply(source, &replacements));
    }
    let replacements = find(&Parsed::new(&formatted)?);
    Ok(apply(&formatted, &replacements))
}

struct Reflower<'p, 's> {
    parsed: &'p Parsed<'s>,
    separator: &'static str,
    replacements: BTreeMap<usize, Replacement>,
}

fn find(parsed: &Parsed<'_>) -> Vec<Replacement> {
    let mut reflower = Reflower {
        parsed,
        separator: line_separator(parsed.source),
        replacements: BTreeMap::new(),
    };
    reflower.scan();
    reflower.replacements.into_values().collect()
}

impl Reflower<'_, '_> {
    fn scan(&mut self) {
        let parsed = self.parsed;
        let mut parents: Arena<Option<Id>> = vec![None; parsed.ast.len()].into();
        parsed.ast.walk(parsed.root, &mut |id, parent| {
            parents[id] = parent;
            if !self.is_string(id) {
                return true;
            }
            let receiver = parent
                .is_some_and(|parent| matches!(parsed.ast[parent].data, Data::MemberSelect { .. }));
            if !receiver && self.line_width(id) > LIMIT {
                self.reflow(id, &parents);
            }
            false
        });
    }

    fn is_string(&self, id: Id) -> bool {
        matches!(
            self.parsed.ast[id].data,
            Data::Literal {
                kind: LiteralKind::String
            }
        )
    }

    fn is_concatenation(&self, id: Id) -> bool {
        matches!(
            self.parsed.ast[id].data,
            Data::Binary {
                op: BinaryOp::Plus,
                ..
            }
        )
    }

    fn start(&self, id: Id) -> usize {
        self.parsed.ast[id].start as usize
    }

    fn end(&self, id: Id) -> usize {
        self.parsed.ast[id].end as usize
    }

    fn column(&self, position: usize) -> usize {
        last_line_width(span(self.parsed.source, 0, position))
    }

    fn trailing(&self, id: Id) -> usize {
        let rest = span(self.parsed.source, self.end(id), self.parsed.source.len());
        let line = span(rest, 0, first_break(rest).unwrap_or(rest.len()));
        width(line.trim_end_matches(['\n', '\r']))
    }

    fn line_width(&self, id: Id) -> usize {
        self.column(self.end(id)) + self.trailing(id)
    }

    fn operands(&self, root: Id) -> Vec<Id> {
        let mut operands = Vec::new();
        let mut pending = vec![root];
        while let Some(id) = pending.pop() {
            match self.parsed.ast[id].data {
                Data::Binary {
                    op: BinaryOp::Plus,
                    left,
                    right,
                } => pending.extend([right, left]),
                _ => operands.push(id),
            }
        }
        operands
    }

    fn adjacent(&self, left: Id, right: Id) -> bool {
        self.is_string(left)
            && self.is_string(right)
            && span(self.parsed.source, self.end(left), self.start(right))
                .chars()
                .all(|c| is_guava_whitespace(c) || c == '+')
    }

    fn reflow(&mut self, literal: Id, parents: &Arena<Option<Id>>) {
        let mut root = literal;
        while let Some(parent) = parents[root].filter(|id| self.is_concatenation(*id)) {
            root = parent;
        }
        let operands = self.operands(root);
        let Some(at) = operands.iter().position(|id| *id == literal) else {
            return;
        };
        let (mut first, mut last) = (at, at);
        let adjacent = |left: usize, right: usize| {
            let pair = (operands.get(left), operands.get(right));
            matches!(pair, (Some(left), Some(right)) if self.adjacent(*left, *right))
        };
        while first > 0 && adjacent(first - 1, first) {
            first -= 1;
        }
        while adjacent(last, last + 1) {
            last += 1;
        }
        let Some(chain) = operands.get(first..=last) else {
            return;
        };
        let (Some(&head), Some(&tail)) = (chain.first(), chain.last()) else {
            return;
        };
        let start = self.start(head);
        let end = self.end(tail);
        let text = Reflow {
            separator: self.separator,
            column: self.column(start),
            trailing: self.trailing(tail),
            starts_chain: first == 0,
        }
        .run(self.components(chain));
        drop(self.replacements.insert(
            start,
            Replacement {
                range: start..end,
                text,
            },
        ));
    }

    fn components(&self, literals: &[Id]) -> VecDeque<String> {
        let mut components = VecDeque::new();
        let mut piece = String::new();
        for id in literals {
            split_literal(
                span(self.parsed.source, self.start(*id) + 1, self.end(*id) - 1),
                &mut piece,
                &mut components,
            );
        }
        if !piece.is_empty() {
            components.push_back(piece);
        }
        components
    }
}

fn escaped_newline_len(text: &str) -> usize {
    let carriage_return = if text.starts_with("\\r") { 2 } else { 0 };
    let line_feed = if text.starts_with("\\n") { 2 } else { 0 };
    carriage_return + line_feed
}

fn split_literal(text: &str, piece: &mut String, components: &mut VecDeque<String>) {
    let mut start = 0;
    let mut at = 0;
    while let Some(rest) = text.get(at..)
        && let Some(c) = rest.chars().next()
    {
        let split;
        if is_guava_whitespace(c) {
            split = at;
            at += c.len_utf8();
        } else if rest.starts_with("\\t") {
            split = at;
            at += 2;
        } else if escaped_newline_len(rest) > 0 {
            let newline = |at| {
                text.get(at..)
                    .map(escaped_newline_len)
                    .filter(|len| *len > 0)
            };
            while let Some(length) = newline(at) {
                at += length;
            }
            split = at;
        } else {
            at += c.len_utf8();
            if c == '\\' {
                let escaped = text.get(at..).and_then(|rest| rest.chars().next());
                at += escaped.map_or(0, char::len_utf8);
            }
            continue;
        }
        if split > start || !piece.is_empty() {
            piece.push_str(span(text, start, split));
            components.push_back(std::mem::take(piece));
            start = split;
        }
    }
    if !piece.is_empty() {
        components.push_back(std::mem::take(piece));
    }
    piece.push_str(span(text, start, text.len()));
}

struct Reflow {
    separator: &'static str,
    column: usize,
    trailing: usize,
    starts_chain: bool,
}

impl Reflow {
    fn run(&self, mut components: VecDeque<String>) -> String {
        let signed = |value: usize| i64::try_from(value).unwrap_or(i64::MAX);
        let mut available = i64::from(MAX_WIDTH) - signed(self.column) - 2;
        let mut first = self.starts_chain;
        let mut out = String::from("\"");
        while let Some(component) = components.pop_front() {
            let rest: usize = components.iter().map(|component| width(component)).sum();
            if signed(rest + width(&component)) <= available {
                available -= signed(self.trailing);
            }
            let mut length = 0;
            let mut next = Some(component);
            while let Some(component) = next {
                out.push_str(&component);
                length += signed(width(&component));
                if component.ends_with("\\n") || component.ends_with("\\r") {
                    break;
                }
                next = components.pop_front_if(|component| {
                    length <= 4 || length + signed(width(component)) <= available
                });
            }
            if first {
                available -= 6;
                first = false;
            }
            if !components.is_empty() {
                let indent = if self.starts_chain {
                    self.column + 4
                } else {
                    self.column.saturating_sub(2)
                };
                out.push('"');
                out.push_str(self.separator);
                out.push_str(&" ".repeat(indent));
                out.push_str("+ \"");
            }
        }
        out.push('"');
        out
    }
}
