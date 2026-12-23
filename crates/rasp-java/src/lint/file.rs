use super::Finding;
use super::pmd::types::{Cell, Types};
use crate::arena::Arena;
use crate::ast::{Ast, Data, Id, Node};
use crate::lexer::lex;
use crate::parser::parse_with;
use crate::text::span;
use crate::token::{Lexed, SyntaxError, Token, TokenKind};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

const TAB_WIDTH: usize = 8;

const fn is_blank(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || (c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}'))
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug)]
pub struct File<'s> {
    pub path: &'s str,
    pub source: &'s str,
    pub lexed: Lexed,
    pub ast: Ast<'s>,
    pub root: Id,
    order: Vec<Id>,
    parents: Arena<Option<Id>>,
    lines: Arena<usize>,
    plain: Arena<bool>,
    types: Cell<'s>,
    pub(super) hiding: Rc<RefCell<BTreeSet<Id>>>,
    pub tab_width: usize,
}

impl<'s> File<'s> {
    #[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
    pub fn new(path: &'s str, source: &'s str) -> Result<Self, SyntaxError> {
        let lexed = lex(source)?;
        let (ast, root) = parse_with(source, &lexed, true)?;
        let mut parents: Arena<Option<Id>> = vec![None; ast.len()].into();
        let mut order = Vec::with_capacity(ast.len());
        ast.walk(root, &mut |id, parent| {
            parents[id] = parent;
            order.push(id);
            true
        });
        let mut lines = vec![0];
        let mut plain = Vec::new();
        let mut is_plain = true;
        let bytes = source.as_bytes();
        for (at, byte) in bytes.iter().enumerate() {
            let ends = *byte == b'\n' || (*byte == b'\r' && bytes.get(at + 1) != Some(&b'\n'));
            is_plain &= byte.is_ascii() && *byte != b'\t';
            if ends {
                lines.push(at + 1);
                plain.push(is_plain);
                is_plain = true;
            }
        }
        plain.push(is_plain);
        Ok(Self {
            path,
            source,
            lexed,
            ast,
            root,
            order,
            parents,
            lines: lines.into(),
            plain: plain.into(),
            types: Cell::default(),
            hiding: Rc::default(),
            tab_width: TAB_WIDTH,
        })
    }

    pub fn types(&self) -> Types<'_, 's> {
        self.types.types(self)
    }

    pub fn nodes(&self) -> impl Iterator<Item = (Id, &Node<'s>)> {
        self.order.iter().map(|id| (*id, &self.ast[*id]))
    }

    pub fn data(&self, id: Id) -> &Data<'s> {
        &self.ast[id].data
    }

    pub fn parent(&self, id: Id) -> Option<Id> {
        self.parents[id]
    }

    pub fn ancestors(&self, id: Id) -> impl Iterator<Item = Id> {
        std::iter::successors(self.parent(id), |id| self.parent(*id))
    }

    pub fn text(&self, start: u32, end: u32) -> &'s str {
        span(self.source, start, end)
    }

    pub const fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line_index(&self, at: u32) -> usize {
        self.lines.partition_point(|start| *start <= at as usize) - 1
    }

    pub fn line(&self, at: u32) -> u32 {
        u32::try_from(self.line_index(at) + 1).unwrap_or(u32::MAX)
    }

    pub fn line_start(&self, index: usize) -> usize {
        self.lines[index]
    }

    pub fn line_text(&self, index: usize) -> &'s str {
        let end = self
            .lines
            .find(index + 1)
            .copied()
            .unwrap_or(self.source.len());
        span(self.source, self.lines[index], end).trim_end_matches(['\n', '\r'])
    }

    pub fn is_plain(&self, index: usize) -> bool {
        self.plain[index]
    }

    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    pub fn column(&self, at: u32) -> u32 {
        let index = self.line_index(at);
        let start = self.lines[index];
        if self.plain[index] {
            return u32::try_from(at as usize - start + 1).unwrap_or(u32::MAX);
        }
        let mut column = 0;
        for c in span(self.source, start, at as usize).chars() {
            column = if c == '\t' {
                (column / self.tab_width + 1) * self.tab_width
            } else {
                column + c.len_utf16()
            };
        }
        u32::try_from(column + 1).unwrap_or(u32::MAX)
    }

    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    pub fn token_column(&self, at: u32) -> u32 {
        let index = self.line_index(at);
        let before = span(self.source, self.lines[index], at as usize);
        if self.plain[index] || before.is_ascii() {
            return self.column(at);
        }
        let mut left = before.chars().count();
        let mut column = 0;
        for c in before.chars() {
            if left == 0 {
                break;
            }
            let width = c.len_utf16().min(left);
            left -= width;
            column = if c == '\t' {
                (column / self.tab_width + 1) * self.tab_width
            } else {
                column + width
            };
        }
        u32::try_from(column + 1).unwrap_or(u32::MAX)
    }

    pub fn is_first_on_line(&self, at: u32) -> bool {
        let start = self.lines[self.line_index(at)];
        span(self.source, start, at as usize).trim().is_empty()
    }

    pub fn offset_of(&self, text: &str) -> Option<u32> {
        let at = text
            .as_ptr()
            .addr()
            .checked_sub(self.source.as_ptr().addr())?;
        let at = (at < self.source.len()).then_some(at)?;
        u32::try_from(at).ok()
    }

    pub fn blank_lines(&self, end: u32, start: u32) -> usize {
        (self.line_index(end.saturating_sub(1)) + 1..self.line_index(start))
            .filter(|index| self.line_text(*index).chars().all(is_blank))
            .count()
    }

    pub fn token_index(&self, at: u32) -> usize {
        self.lexed.tokens.partition_point(|token| token.start < at)
    }

    pub fn tokens(&self, start: u32, end: u32) -> &[Token] {
        let first = self.token_index(start);
        let last = self.token_index(end);
        self.lexed.tokens.get(first..last).unwrap_or_default()
    }

    pub fn token_text(&self, token: Token) -> &'s str {
        self.text(token.start, token.end)
    }

    pub fn previous(&self, at: u32) -> Option<Token> {
        let index = self.token_index(at).checked_sub(1)?;
        self.lexed.tokens.get(index).copied()
    }

    pub fn next(&self, at: u32) -> Option<Token> {
        let token = self.lexed.tokens.get(self.token_index(at)).copied()?;
        (token.kind != TokenKind::Eof).then_some(token)
    }

    pub fn body_start(&self, id: Id) -> Option<u32> {
        let node = &self.ast[id];
        let start = match &node.data {
            Data::Class(class) => self.ast[class.modifiers].end.max(node.start),
            _ => node.start,
        };
        let mut depth = 0_u32;
        for token in self.tokens(start, node.end) {
            match token.kind {
                TokenKind::LeftParen => depth += 1,
                TokenKind::RightParen => depth = depth.saturating_sub(1),
                TokenKind::LeftBrace if depth == 0 => return Some(token.start),
                _ => {}
            }
        }
        None
    }

    pub fn finding(&self, rule: &'static str, at: u32, message: String) -> Finding {
        Finding {
            line: self.line(at),
            column: Some(self.column(at)),
            rule,
            message,
        }
    }

    pub fn token_finding(&self, rule: &'static str, at: u32, message: String) -> Finding {
        Finding {
            column: Some(self.token_column(at)),
            ..self.finding(rule, at, message)
        }
    }
}
