/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::Options;
use crate::ast::{BinaryOp, Data, Id, LiteralKind};
use crate::edit::{Replacement, apply};
use crate::format::Parsed;
use crate::text::{first_break, is_guava_whitespace, line_separator, lines, width};
use crate::token::SyntaxError;
use std::collections::{BTreeMap, VecDeque};

pub fn wrap(source: &str, options: &Options) -> Result<String, SyntaxError> {
    let limit = usize::try_from(options.max_width).unwrap_or(0);
    if !lines(source).any(|line| line.contains('"') && width(line) > limit) {
        return Ok(source.to_owned());
    }
    let parsed = Parsed::new(source)?;
    let replacements = find(&parsed, limit);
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
    let replacements = find(&Parsed::new(&formatted)?, limit);
    Ok(apply(&formatted, &replacements))
}

struct Reflower<'p, 's> {
    parsed: &'p Parsed<'s>,
    separator: &'static str,
    limit: usize,
    replacements: BTreeMap<usize, Replacement>,
}

fn find(parsed: &Parsed, limit: usize) -> Vec<Replacement> {
    let mut reflower = Reflower {
        parsed,
        separator: line_separator(parsed.source),
        limit,
        replacements: BTreeMap::new(),
    };
    reflower.scan();
    reflower.replacements.into_values().collect()
}

impl Reflower<'_, '_> {
    fn scan(&mut self) {
        let parsed = self.parsed;
        let mut parents = vec![None; parsed.ast.len()];
        parsed.ast.walk(parsed.root, &mut |id, parent| {
            parents[id.0 as usize] = parent;
            if !self.is_string(id) {
                return true;
            }
            let receiver = parent
                .is_some_and(|parent| matches!(parsed.ast[parent].data, Data::MemberSelect { .. }));
            if !receiver && self.line_width(id) > self.limit {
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
        let before = &self.parsed.source[..position];
        let line = before.rfind(['\n', '\r']).map_or(0, |at| at + 1);
        width(&before[line..])
    }

    fn trailing(&self, id: Id) -> usize {
        let rest = &self.parsed.source[self.end(id)..];
        let line = &rest[..first_break(rest).unwrap_or(rest.len())];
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
            && self.parsed.source[self.end(left)..self.start(right)]
                .chars()
                .all(|c| is_guava_whitespace(c) || c == '+')
    }

    fn is_reflowed(&self, literal: Id) -> bool {
        let start = self.start(literal);
        let before = self.replacements.range(..=start).next_back();
        before.is_some_and(|(_, known)| start < known.range.end)
    }

    fn reflow(&mut self, literal: Id, parents: &[Option<Id>]) {
        if self.is_reflowed(literal) {
            return;
        }
        let mut root = literal;
        while let Some(parent) = parents[root.0 as usize].filter(|id| self.is_concatenation(*id)) {
            root = parent;
        }
        let operands = self.operands(root);
        let Some(at) = operands.iter().position(|id| *id == literal) else {
            return;
        };
        let (mut first, mut last) = (at, at);
        while first > 0 && self.adjacent(operands[first - 1], operands[first]) {
            first -= 1;
        }
        while last + 1 < operands.len() && self.adjacent(operands[last], operands[last + 1]) {
            last += 1;
        }
        let start = self.start(operands[first]);
        let end = self.end(operands[last]);
        let text = Reflow {
            limit: self.limit,
            separator: self.separator,
            column: self.column(start),
            trailing: self.trailing(operands[last]),
            starts_chain: first == 0,
        }
        .run(self.components(&operands[first..=last]));
        self.replacements.insert(
            start,
            Replacement {
                range: start..end,
                text,
            },
        );
    }

    fn components(&self, literals: &[Id]) -> VecDeque<String> {
        let mut components = VecDeque::new();
        let mut piece = String::new();
        for id in literals {
            split_literal(
                &self.parsed.source[self.start(*id) + 1..self.end(*id) - 1],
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
    while let Some(c) = text[at..].chars().next() {
        let split;
        if is_guava_whitespace(c) {
            split = at;
            at += c.len_utf8();
        } else if text[at..].starts_with("\\t") {
            split = at;
            at += 2;
        } else if escaped_newline_len(&text[at..]) > 0 {
            while escaped_newline_len(&text[at..]) > 0 {
                at += escaped_newline_len(&text[at..]);
            }
            split = at;
        } else {
            at += c.len_utf8();
            if c == '\\' {
                at += text[at..].chars().next().map_or(0, char::len_utf8);
            }
            continue;
        }
        if split > start || !piece.is_empty() {
            piece.push_str(&text[start..split]);
            components.push_back(std::mem::take(piece));
            start = split;
        }
    }
    if !piece.is_empty() {
        components.push_back(std::mem::take(piece));
    }
    piece.push_str(&text[start..]);
}

struct Reflow {
    limit: usize,
    separator: &'static str,
    column: usize,
    trailing: usize,
    starts_chain: bool,
}

impl Reflow {
    fn run(&self, mut components: VecDeque<String>) -> String {
        let signed = |value: usize| i64::try_from(value).unwrap_or(i64::MAX);
        let mut available = signed(self.limit) - signed(self.column) - 2;
        let mut first = self.starts_chain;
        let mut out = String::from("\"");
        let mut rest: usize = components.iter().map(|component| width(component)).sum();
        while let Some(component) = components.pop_front() {
            if signed(rest) <= available {
                available -= signed(self.trailing);
            }
            let mut length = 0;
            let mut next = Some(component);
            while let Some(component) = next {
                out.push_str(&component);
                rest -= width(&component);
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
