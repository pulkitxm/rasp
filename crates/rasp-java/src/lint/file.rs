use super::Finding;
use super::pmd::types::{Cell, Types};
use crate::ast::{Ast, ClassKind, Data, Id, Node};
use crate::lexer::lex;
use crate::parser::parse_with;
use crate::token::{Comment, Lexed, SyntaxError, Token, TokenKind};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

const TAB_WIDTH: usize = 8;

fn is_blank(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || (c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}'))
}

fn free_leading_classes(ast: &mut Ast<'_>, root: Id, comments: &[Comment]) {
    let Data::CompilationUnit { types, .. } = &ast[root].data else {
        return;
    };
    let [implicit] = types[..] else {
        return;
    };
    let members = match &ast[implicit].data {
        Data::Class(class) if class.kind == ClassKind::Implicit => class.members.clone(),
        _ => return,
    };
    let is_member = |id: &Id| !matches!(ast[*id].data, Data::Class(_));
    let Some(first) = members.iter().position(is_member) else {
        return;
    };
    let doc = match &ast[members[first]].data {
        Data::Method(method) => method.doc,
        Data::Variable(variable) => variable.doc,
        _ => None,
    };
    let doc = doc.and_then(|index| comments.get(index as usize));
    let start = doc.map_or(ast[members[first]].start, |comment| comment.start);
    let mut tops = members;
    let rest = tops.split_off(first);
    tops.push(implicit);
    ast[implicit].start = start;
    if let Data::Class(class) = &mut ast[implicit].data {
        class.members = rest;
    }
    if let Data::CompilationUnit { types, .. } = &mut ast[root].data {
        *types = tops;
    }
}

#[derive(Debug)]
pub struct File<'s> {
    pub path: &'s str,
    pub source: &'s str,
    pub lexed: Lexed,
    pub ast: Ast<'s>,
    pub root: Id,
    order: Vec<Id>,
    parents: Vec<Option<Id>>,
    lines: Vec<usize>,
    plain: Vec<bool>,
    counted: std::cell::Cell<(usize, usize)>,
    measured: std::cell::Cell<(usize, usize)>,
    types: Cell<'s>,
    pub(super) hiding: Rc<RefCell<BTreeSet<Id>>>,
    pub tab_width: usize,
}

impl<'s> File<'s> {
    pub fn new(path: &'s str, source: &'s str) -> Result<Self, SyntaxError> {
        let lexed = lex(source)?;
        let (ast, root) = parse_with(source, &lexed, true)?;
        Ok(Self::with(path, source, lexed, (ast, root)))
    }

    pub fn for_pmd(path: &'s str, source: &'s str) -> Result<Self, SyntaxError> {
        let lexed = lex(source)?;
        let (mut ast, root) = parse_with(source, &lexed, true)?;
        free_leading_classes(&mut ast, root, &lexed.comments);
        Ok(Self::with(path, source, lexed, (ast, root)))
    }

    fn with(path: &'s str, source: &'s str, lexed: Lexed, (ast, root): (Ast<'s>, Id)) -> Self {
        let mut parents = vec![None; ast.len()];
        let mut order = Vec::with_capacity(ast.len());
        ast.walk(root, &mut |id, parent| {
            parents[id.0 as usize] = parent;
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
        Self {
            path,
            source,
            lexed,
            ast,
            root,
            order,
            parents,
            lines,
            plain,
            counted: std::cell::Cell::default(),
            measured: std::cell::Cell::default(),
            types: Cell::default(),
            hiding: Rc::default(),
            tab_width: TAB_WIDTH,
        }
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
        self.parents[id.0 as usize]
    }

    pub fn ancestors(&self, id: Id) -> impl Iterator<Item = Id> {
        std::iter::successors(self.parent(id), |id| self.parent(*id))
    }

    pub fn text(&self, start: u32, end: u32) -> &'s str {
        &self.source[start as usize..end as usize]
    }

    pub fn line_count(&self) -> usize {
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
            .get(index + 1)
            .copied()
            .unwrap_or(self.source.len());
        self.source[self.lines[index]..end].trim_end_matches(['\n', '\r'])
    }

    pub fn is_plain(&self, index: usize) -> bool {
        self.plain[index]
    }

    pub fn column(&self, at: u32) -> u32 {
        let index = self.line_index(at);
        let start = self.lines[index];
        if self.plain[index] {
            return u32::try_from(at as usize - start + 1).unwrap_or(u32::MAX);
        }
        let at = at as usize;
        let (from, mut column) = match self.counted.get() {
            (from, column) if (start + 1..=at).contains(&from) => (from, column),
            _ => (start, 0),
        };
        for c in self.source[from..at].chars() {
            column = if c == '\t' {
                (column / self.tab_width + 1) * self.tab_width
            } else {
                column + c.len_utf16()
            };
        }
        self.counted.set((at, column));
        u32::try_from(column + 1).unwrap_or(u32::MAX)
    }

    pub fn units(&self, index: usize, at: u32) -> usize {
        let (start, at) = (self.lines[index], at as usize);
        if self.plain[index] {
            return at - start;
        }
        let (from, before) = match self.measured.get() {
            (from, units) if (start + 1..=at).contains(&from) => (from, units),
            _ => (start, 0),
        };
        let units = before
            + self.source[from..at]
                .chars()
                .map(char::len_utf16)
                .sum::<usize>();
        self.measured.set((at, units));
        units
    }

    pub fn token_column(&self, at: u32) -> u32 {
        let index = self.line_index(at);
        let before = &self.source[self.lines[index]..at as usize];
        if self.plain[index] || before.is_ascii() {
            return self.column(at);
        }
        let mut left = before.chars().count();
        if !before.contains('\t') {
            return u32::try_from(left + 1).unwrap_or(u32::MAX);
        }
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
        self.source[start..at as usize].trim().is_empty()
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
        &self.lexed.tokens[first..last]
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
            column: Some(self.token_column(at)),
            rule,
            message,
        }
    }

    pub fn token_finding(&self, rule: &'static str, at: u32, message: String) -> Finding {
        self.finding(rule, at, message)
    }

    pub fn single_comments(&self, start: u32, end: u32) -> Vec<Comment> {
        let comments = &self.lexed.comments;
        let first = comments.partition_point(|comment| comment.start < start);
        let last = comments.partition_point(|comment| comment.start < end);
        let mut single = Vec::with_capacity(last.saturating_sub(first));
        for comment in comments.get(first..last).unwrap_or_default() {
            if !self.text(comment.start, comment.end).starts_with("///") {
                single.push(*comment);
                continue;
            }
            let (from, to) = (self.line_index(comment.start), self.line_index(comment.end));
            for index in from..=to {
                let line = self.line_start(index);
                let text = self.line_text(index);
                let blank = if index == from {
                    comment.start as usize - line
                } else {
                    text.len() - text.trim_start().len()
                };
                let end = (line + text.len()).min(comment.end as usize);
                single.push(Comment {
                    start: u32::try_from(line + blank).unwrap_or(u32::MAX),
                    end: u32::try_from(end).unwrap_or(u32::MAX),
                });
            }
        }
        single
    }
}
