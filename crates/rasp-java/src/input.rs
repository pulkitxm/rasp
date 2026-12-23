/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::arena::Arena;
use crate::text::{first_break, lines, span, width};
use crate::token::{Lexed, TokenKind};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokKind {
    Token,
    Spaces,
    Newline,
    LineComment,
    BlockComment,
    Eof,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Tok {
    pub index: Option<u32>,
    pub start: u32,
    pub end: u32,
    pub column: u32,
    pub width: u32,
    pub kind: TokKind,
}

impl Tok {
    #[must_use]
    pub(crate) const fn is_token(&self) -> bool {
        matches!(self.kind, TokKind::Token | TokKind::Eof)
    }

    #[must_use]
    pub(crate) const fn is_comment(&self) -> bool {
        matches!(self.kind, TokKind::LineComment | TokKind::BlockComment)
    }

    #[must_use]
    pub(crate) fn text<'s>(&self, source: &'s str) -> &'s str {
        span(source, self.start, self.end)
    }

    #[must_use]
    pub(crate) fn is_javadoc(&self, source: &str) -> bool {
        let text = self.text(source);
        self.is_comment() && self.width > 4 && is_javadoc_opening(text)
    }
}

fn is_javadoc_opening(text: &str) -> bool {
    (text.starts_with("/**") && !text.starts_with("/***"))
        || (text.starts_with("///") && !text.starts_with("////"))
}

#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub tok: Tok,
    pub before: Range<u32>,
    pub after: Range<u32>,
}

#[derive(Debug)]
pub(crate) struct Input<'s> {
    pub source: &'s str,
    pub tokens: Arena<Token>,
    pub trivia: Arena<Tok>,
    pub line_ranges: Vec<(u32, u32)>,
    pub line_count: usize,
    pub last_index: u32,
}

#[must_use]
pub(crate) fn build_toks(source: &str, lexed: &Lexed) -> Vec<Tok> {
    ToksBuilder {
        source,
        ascii: source.is_ascii(),
        toks: Vec::with_capacity(lexed.tokens.len() * 2 + lexed.comments.len()),
        next_index: 0,
        column: 0,
    }
    .build(lexed)
}

struct ToksBuilder<'s> {
    source: &'s str,
    ascii: bool,
    toks: Vec<Tok>,
    next_index: u32,
    column: u32,
}

impl ToksBuilder<'_> {
    fn build(mut self, lexed: &Lexed) -> Vec<Tok> {
        let mut at = 0;
        let mut comments = lexed.comments.iter().peekable();
        for token in &lexed.tokens {
            while let Some(comment) = comments.next_if(|comment| comment.start < token.start) {
                self.whitespace(at, comment.start);
                self.comment(comment.start, comment.end);
                at = comment.end;
            }
            self.whitespace(at, token.start);
            at = token.end;
            if token.kind != TokenKind::Eof {
                self.token(token.start, token.end, token.kind);
            }
        }
        for comment in comments {
            self.whitespace(at, comment.start);
            self.comment(comment.start, comment.end);
            at = comment.end;
        }
        let end = u32::try_from(self.source.len()).unwrap_or(u32::MAX);
        self.whitespace(at, end);
        let index = self.next_index;
        self.push(Some(index), end, end, TokKind::Eof);
        self.toks
    }

    fn slice(&self, start: u32, end: u32) -> &str {
        span(self.source, start, end)
    }

    fn width(&self, start: u32, end: u32) -> u32 {
        if self.ascii {
            end - start
        } else {
            u32::try_from(width(self.slice(start, end))).unwrap_or(u32::MAX)
        }
    }

    fn push(&mut self, index: Option<u32>, start: u32, end: u32, kind: TokKind) {
        let width = self.width(start, end);
        self.toks.push(Tok {
            index,
            start,
            end,
            column: self.column,
            width,
            kind,
        });
    }

    fn advance_column(&mut self, start: u32, end: u32) {
        let text = self.slice(start, end).as_bytes();
        let last_break = text.iter().rposition(|b| matches!(b, b'\n' | b'\r'));
        self.column = match last_break.map(|at| at + 1) {
            Some(at) => self.width(start + u32::try_from(at).unwrap_or(0), end),
            None => self.column + self.width(start, end),
        };
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is shared with other callbacks"
    )]
    const fn numbered(&mut self) -> Option<u32> {
        let index = self.next_index;
        self.next_index += 1;
        Some(index)
    }

    fn whitespace(&mut self, start: u32, end: u32) {
        if start >= end {
            return;
        }
        let gap = span(self.source, start, end);
        let mut at = start;
        for line in lines(gap) {
            let blanks = line.trim_end_matches(['\n', '\r']);
            let split = at + u32::try_from(blanks.len()).unwrap_or(0);
            let line_end = at + u32::try_from(line.len()).unwrap_or(0);
            if split > at {
                self.push(None, at, split, TokKind::Spaces);
                self.advance_column(start, end);
            }
            if line_end > split {
                self.push(None, split, line_end, TokKind::Newline);
                self.advance_column(start, end);
            }
            at = line_end;
        }
    }

    fn comment(&mut self, start: u32, end: u32) {
        let text = span(self.source, start, end);
        if text.starts_with("//") {
            let body = text
                .strip_suffix("\r\n")
                .or_else(|| text.strip_suffix(['\n', '\r']))
                .unwrap_or(text);
            let body_end = start + u32::try_from(body.len()).unwrap_or(0);
            let index = self.numbered();
            self.push(index, start, body_end, TokKind::LineComment);
            self.advance_column(start, body_end);
            if body_end < end {
                self.push(None, body_end, end, TokKind::Newline);
                self.column = 0;
            }
        } else {
            let index = self.numbered();
            self.push(index, start, end, TokKind::BlockComment);
            self.advance_column(start, end);
        }
    }

    fn token(&mut self, start: u32, end: u32, kind: TokenKind) {
        let splits = matches!(
            kind,
            TokenKind::Operator
                | TokenKind::Ellipsis
                | TokenKind::DoubleColon
                | TokenKind::Arrow
                | TokenKind::Assign
        ) && end - start > 1;
        if splits {
            for at in start..end {
                let index = self.numbered();
                self.push(index, at, at + 1, TokKind::Token);
                self.advance_column(start, end);
            }
        } else {
            let index = self.numbered();
            self.push(index, start, end, TokKind::Token);
            self.advance_column(start, end);
        }
    }
}

fn is_parameter_name_comment(text: &str) -> bool {
    let Some(body) = text
        .strip_prefix("/*")
        .and_then(|rest| rest.strip_suffix("*/"))
    else {
        return false;
    };
    let space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r');
    let body = body.trim_end_matches(space);
    body.strip_suffix('=').is_some_and(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || space(c) || matches!(c, '_' | '-'))
    })
}

impl<'s> Input<'s> {
    #[must_use]
    pub(crate) fn new(source: &'s str, lexed: &Lexed) -> Self {
        let toks = build_toks(source, lexed);
        let mut input = Self {
            source,
            tokens: Vec::with_capacity(lexed.tokens.len() + 1).into(),
            trivia: Arena::default(),
            line_ranges: Vec::new(),
            line_count: lines(source).count(),
            last_index: toks.last().and_then(|tok| tok.index).unwrap_or(0),
        };
        input.compute_line_ranges(&toks);
        input.build_tokens(&toks);
        input
    }

    fn compute_line_ranges(&mut self, toks: &[Tok]) {
        let mut line = 0;
        for tok in toks {
            let first = line;
            if !matches!(tok.kind, TokKind::Token | TokKind::Spaces) || tok.width > 1 {
                let mut rest = tok.text(self.source);
                while let Some((_, after)) =
                    first_break(rest).and_then(|at| rest.split_at_checked(at))
                {
                    line += 1;
                    rest = after;
                }
            }
            let Some(index) = tok.index else { continue };
            if self.line_ranges.len() <= line {
                self.line_ranges.resize(line + 1, (0, 0));
            }
            for range in self.line_ranges.iter_mut().take(line + 1).skip(first) {
                if range.0 == range.1 {
                    range.0 = index;
                }
                range.1 = index + 1;
            }
        }
    }

    fn is_name_comment(&self, tok: &Tok) -> bool {
        tok.kind == TokKind::BlockComment && is_parameter_name_comment(tok.text(self.source))
    }

    fn trivia_len(&self) -> u32 {
        u32::try_from(self.trivia.len()).unwrap_or(u32::MAX)
    }

    fn build_tokens(&mut self, toks: &[Tok]) {
        let mut at = 0;
        let mut before_start = 0;
        while at < toks.len() {
            while let Some(leading) = toks.get(at).filter(|tok| !tok.is_token()) {
                self.trivia.push(*leading);
                at += 1;
                if self.is_name_comment(leading) {
                    at = skip_newlines(toks, at);
                }
            }
            let Some(&tok) = toks.get(at) else { break };
            at += 1;
            let before = before_start..self.trivia_len();
            let after_start = self.trivia_len();
            let mut parameter_comment = None;
            while let Some(trailing) = toks.get(at).filter(|tok| !tok.is_token()) {
                if self.belongs_to_next(&tok, trailing) {
                    break;
                }
                if self.is_name_comment(trailing) {
                    parameter_comment = Some(*trailing);
                    break;
                }
                self.trivia.push(*trailing);
                at += 1;
                if trailing.kind == TokKind::Newline
                    || (trailing.kind == TokKind::BlockComment
                        && first_break(trailing.text(self.source)).is_some())
                {
                    break;
                }
            }
            let after = after_start..self.trivia_len();
            self.tokens.push(Token { tok, before, after });
            before_start = self.trivia_len();
            if let Some(comment) = parameter_comment {
                self.trivia.push(comment);
                at = skip_newlines(toks, at + 1);
            }
        }
    }

    fn belongs_to_next(&self, tok: &Tok, trailing: &Tok) -> bool {
        match tok.text(self.source) {
            "(" | "<" | "." => trailing.kind == TokKind::BlockComment,
            ";" => trailing.is_javadoc(self.source),
            _ => false,
        }
    }

    #[must_use]
    pub(crate) fn before(&self, token: &Token) -> &[Tok] {
        self.trivia.part(token.before.clone())
    }

    #[must_use]
    pub(crate) fn after(&self, token: &Token) -> &[Tok] {
        self.trivia.part(token.after.clone())
    }

    #[must_use]
    pub(crate) fn first_numbered(&self, token: &Token) -> Tok {
        self.before(token)
            .iter()
            .find(|tok| tok.index.is_some())
            .copied()
            .unwrap_or(token.tok)
    }

    #[must_use]
    pub(crate) fn last_numbered(&self, token: &Token) -> Tok {
        self.after(token)
            .iter()
            .rfind(|tok| tok.index.is_some())
            .copied()
            .unwrap_or(token.tok)
    }

    #[must_use]
    pub(crate) fn token_at(&self, position: u32) -> Option<&Token> {
        let next = self
            .tokens
            .partition_point(|token| self.first_numbered(token).start <= position);
        let token = self.tokens.find(next.checked_sub(1)?)?;
        let last = self.last_numbered(token);
        (position < last.end.max(last.start + 1)).then_some(token)
    }

    #[must_use]
    pub(crate) fn width(&self, start: u32, end: u32) -> usize {
        width(span(self.source, start, end))
    }
}

fn skip_newlines(toks: &[Tok], mut at: usize) -> usize {
    while toks.get(at).is_some_and(|tok| tok.kind == TokKind::Newline) {
        at += 1;
    }
    at
}
