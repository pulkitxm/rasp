/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::chars::{
    continues_ident, continues_number, is_digit, is_format, is_space, starts_ident,
};
use super::keyword::Keyword;
use super::noun::Noun;
use super::number::{Number, Problem};
use super::text::{Escape, scan_escape};
use super::token::{Span, TokenId, TokenKind, Tokens};
use super::tree::Diagnostic;
use crate::limit;
use crate::text::word_length;

struct Lexer<'a> {
    text: &'a str,
    cursor: usize,
    bad: Option<usize>,
    brackets: Vec<TokenId>,
    tokens: Tokens<'a>,
    errors: Vec<Diagnostic>,
}

pub(super) struct Lexed<'a> {
    pub(super) tokens: Tokens<'a>,
    pub(super) errors: Vec<Diagnostic>,
}

pub(super) fn lex(text: &str) -> Lexed<'_> {
    let mut lexer = Lexer {
        text,
        cursor: 0,
        bad: None,
        brackets: Vec::new(),
        tokens: Tokens::new(text),
        errors: Vec::new(),
    };
    if text.starts_with('\u{feff}') {
        lexer.push(3, TokenKind::Unrecognized, None);
    }
    while let Some(c) = lexer.peek() {
        if limit::step() {
            break;
        }
        lexer.token(c);
    }
    lexer.flush_bad();
    lexer.fuse_brackets();
    lexer.fuse_strings();
    Lexed {
        tokens: lexer.tokens,
        errors: lexer.errors,
    }
}

fn symbol(rest: &str) -> Option<Keyword> {
    let keyword = match rest.as_bytes().first()? {
        b';' => Keyword::Semicolon,
        b',' => Keyword::Comma,
        b'.' => Keyword::Dot,
        b':' => Keyword::Colon,
        b'@' => Keyword::At,
        b'#' => Keyword::Hash,
        b'$' => Keyword::Dollar,
        b'~' => Keyword::Tilde,
        b'+' => Keyword::Plus,
        b'-' => Keyword::Minus,
        b'*' => Keyword::Star,
        b'/' if rest.starts_with("//") => Keyword::LineComment,
        b'/' if rest.starts_with("/*") => Keyword::BlockComment,
        b'/' => Keyword::Slash,
        b'%' => Keyword::Percent,
        b'!' => Keyword::Bang,
        b'?' => Keyword::Question,
        b'&' if rest.starts_with("&&") => Keyword::And,
        b'|' if rest.starts_with("||") => Keyword::Or,
        b'=' => Keyword::Equals,
        b'(' => Keyword::LeftParen,
        b')' => Keyword::RightParen,
        b'[' => Keyword::LeftBracket,
        b']' => Keyword::RightBracket,
        b'{' => Keyword::LeftBrace,
        b'}' => Keyword::RightBrace,
        b'<' => Keyword::Less,
        b'>' => Keyword::Greater,
        _ => return None,
    };
    Some(keyword)
}

impl<'a> Lexer<'a> {
    fn rest(&self) -> &'a str {
        self.text.get(self.cursor..).unwrap_or_default()
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn error(&mut self, span: Span, message: impl Into<String>) {
        self.errors.push(Diagnostic {
            span,
            message: message.into(),
        });
    }

    fn flush_bad(&mut self) {
        if let Some(start) = self.bad.take() {
            self.tokens.push(self.cursor, TokenKind::Unrecognized, None);
            let span = Span {
                start,
                end: self.cursor,
            };
            self.error(span, "unrecognized token");
        }
    }

    fn push(&mut self, length: usize, kind: TokenKind, keyword: Option<Keyword>) -> TokenId {
        self.flush_bad();
        self.cursor += length;
        self.tokens.push(self.cursor, kind, keyword)
    }

    fn token(&mut self, first: char) {
        if is_space(first) {
            self.spaces();
        } else if starts_ident(first) {
            self.word();
        } else if first == '"' || first == '\'' {
            self.string(0);
        } else if is_digit(first) || self.starts_fraction() {
            self.number();
        } else if self.rest().starts_with("*/") {
            let token = self.push(2, TokenKind::Unrecognized, None);
            let span = self.tokens.leaf_span(token);
            self.error(span, "encountered unmatched `*/` delimiter");
        } else {
            self.symbol(first);
        }
    }

    fn starts_fraction(&self) -> bool {
        self.rest()
            .strip_prefix('.')
            .is_some_and(|rest| rest.starts_with(is_digit))
    }

    fn spaces(&mut self) {
        let rest = self.rest();
        let length = rest.find(|c| !is_space(c)).unwrap_or(rest.len());
        let run = rest.get(..length).unwrap_or_default();
        for line in run.split_inclusive('\n') {
            let blanks = line.trim_end_matches('\n').len();
            if blanks > 0 {
                self.push(blanks, TokenKind::Space, None);
            }
            if blanks < line.len() {
                self.push(1, TokenKind::Space, None);
            }
        }
    }

    fn symbol(&mut self, first: char) {
        match symbol(self.rest()) {
            None => {
                self.bad.get_or_insert(self.cursor);
                self.cursor += first.len_utf8();
            }
            Some(Keyword::LineComment) => {
                let rest = self.rest();
                let length = rest.find('\n').unwrap_or(rest.len());
                self.push(length, TokenKind::Comment, Some(Keyword::LineComment));
            }
            Some(Keyword::BlockComment) => self.block_comment(),
            Some(keyword) => {
                let token = self.push(keyword.as_str().len(), TokenKind::Symbol, Some(keyword));
                if keyword.is_open() || keyword.opening().is_some() {
                    self.brackets.push(token);
                }
            }
        }
    }

    fn block_comment(&mut self) {
        let start = self.cursor;
        let rest = self.rest();
        let end = rest.get(2..).and_then(|body| body.find("*/"));
        if end.is_none() {
            let span = Span {
                start,
                end: start + 2,
            };
            self.error(span, "encountered unmatched `/*` delimiter");
        }
        let length = end.map_or(rest.len(), |at| at + 4);
        self.push(length, TokenKind::Comment, Some(Keyword::BlockComment));
    }

    fn word(&mut self) {
        let rest = self.rest();
        let length = word_length(rest, false, continues_ident);
        let word = rest.get(..length).unwrap_or_default();
        if let Some(keyword) = Keyword::from_word(word) {
            self.push(length, TokenKind::Ident, Some(keyword));
            return;
        }
        let quote = rest.get(length..).and_then(|rest| rest.chars().next());
        if quote == Some('"') || (quote == Some('\'') && matches!(word, "r" | "b" | "rb")) {
            self.string(length);
            return;
        }
        let word = word.trim_end_matches(is_format);
        let token = self.push(word.len(), TokenKind::Ident, None);
        if !word.is_ascii() {
            let span = self.tokens.leaf_span(token);
            self.error(span, "non-ASCII identifiers are not allowed");
        }
    }

    fn number(&mut self) {
        let start = self.cursor;
        let rest = self.rest();
        let mut length = 0;
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next_if(|c| continues_number(*c)) {
            length += c.len_utf8();
            if matches!(c, 'e' | 'E') && chars.next_if(|c| matches!(c, '+' | '-')).is_some() {
                length += 1;
            }
        }
        let token = self.push(length, TokenKind::Number, None);
        let number = Number::parse(rest.get(..length).unwrap_or_default());
        let span = |from: usize, to: usize| Span {
            start: start + from,
            end: start + to,
        };
        let what = Noun::of_token(&self.tokens, token);
        let base = match number.base {
            2 => "binary",
            8 => "octal",
            16 => "hexadecimal",
            _ => "decimal",
        };
        let (span, message) = match number.problem {
            None => return,
            Some(Problem::MissingDigits) => (
                span(0, number.prefix),
                format!("missing digits in {base} {what}"),
            ),
            Some(Problem::ExtraPoint(at)) => {
                (span(at, at), format!("extra decimal point in {what}"))
            }
            Some(Problem::FractionalExponent(at)) => {
                (span(at, length), format!("non-integer exponent in {what}"))
            }
            Some(Problem::BadDigit(at)) => {
                (span(at, at), format!("invalid digit in {base} {what}"))
            }
            Some(Problem::Unexpected) => {
                (span(0, length), format!("unexpected characters in {what}"))
            }
        };
        self.error(span, message);
    }

    fn string(&mut self, prefix: usize) {
        self.flush_bad();
        let start = self.cursor;
        self.cursor += prefix;
        let rest = self.rest();
        let quote = if rest.starts_with("\"\"\"") || rest.starts_with("'''") {
            3
        } else {
            1
        };
        let quote = rest.get(..quote).unwrap_or_default();
        self.cursor += quote.len();
        let mut terminated = false;
        while let Some(c) = self.peek() {
            if self.rest().starts_with(quote) {
                self.cursor += quote.len();
                terminated = true;
                break;
            }
            let plain =
                |byte: &u8| byte.is_ascii() && !matches!(byte, 0 | b'\n' | b'\\' | b'"' | b'\'');
            let run = self.rest().bytes().position(|byte| !plain(&byte));
            match run.unwrap_or(self.rest().len()) {
                0 => self.string_content(c),
                run => self.cursor += run,
            }
        }
        let end = self.cursor;
        self.cursor = start;
        self.push(end.saturating_sub(start), TokenKind::String, None);
        if !terminated {
            self.error(Span { start, end }, "unterminated string literal");
        }
    }

    fn string_content(&mut self, c: char) {
        let start = self.cursor;
        self.cursor += c.len_utf8();
        let span = Span {
            start,
            end: self.cursor,
        };
        match c {
            '\0' => self.error(
                span,
                "unescaped NUL bytes are not permitted in string literals",
            ),
            '\n' => self.error(
                span,
                "unescaped newlines are not permitted in string literals",
            ),
            '\\' => {
                let Escape { length, valid, .. } = scan_escape(self.rest());
                self.cursor += length;
                if !valid {
                    let end = self.cursor;
                    self.error(Span { start, end }, "invalid escape sequence");
                }
            }
            _ => {}
        }
    }

    fn unmatched(&mut self, token: TokenId) {
        let span = self.tokens.leaf_span(token);
        let message = format!(
            "encountered unmatched `{}` delimiter",
            self.tokens.slice(span)
        );
        self.error(span, message);
    }

    fn fuse_brackets(&mut self) {
        let brackets = std::mem::take(&mut self.brackets);
        let mut opens: Vec<TokenId> = Vec::new();
        let mut index = 0;
        while let Some(&close) = brackets.get(index) {
            index += 1;
            let Some(open) = self.tokens.keyword(close).and_then(Keyword::opening) else {
                opens.push(close);
                continue;
            };
            let Some(inner) = opens.pop() else {
                self.unmatched(close);
                continue;
            };
            if self.tokens.is(inner, open) {
                self.tokens.fuse(inner, close);
                continue;
            }
            let outer = opens.last().copied().filter(|id| self.tokens.is(*id, open));
            let next = brackets.get(index).copied().filter(|id| {
                let closing = self.tokens.keyword(inner).and_then(Keyword::closing);
                self.tokens.keyword(*id) == closing
            });
            self.unmatched(if outer.is_some() || next.is_some() {
                inner
            } else {
                close
            });
            if let Some(outer) = outer {
                self.tokens.fuse(outer, close);
                opens.pop();
                index += usize::from(next.is_some());
            } else if let Some(next) = next {
                self.tokens.fuse(inner, next);
                index += 1;
            } else {
                opens.push(inner);
            }
        }
        for open in &opens {
            self.unmatched(*open);
        }
        for open in opens.into_iter().rev() {
            let empty = self.push(0, TokenKind::Unrecognized, None);
            self.tokens.fuse(open, empty);
        }
    }

    fn fuse_strings(&mut self) {
        let mut run: Option<(TokenId, TokenId)> = None;
        for token in self.tokens.ids() {
            match self.tokens.kind(token) {
                TokenKind::Space | TokenKind::Comment => {}
                TokenKind::String => {
                    if let Some((start, _)) = run {
                        self.check_prefix(start, token);
                        run = Some((start, token));
                    } else {
                        run = Some((token, token));
                    }
                }
                _ => {
                    if let Some((start, end)) = run.take()
                        && start != end
                    {
                        self.tokens.fuse(start, end);
                    }
                }
            }
        }
        if let Some((start, end)) = run
            && start != end
        {
            self.tokens.fuse(start, end);
        }
    }

    fn check_prefix(&mut self, first: TokenId, token: TokenId) {
        let prefix = |text: &'a str| {
            text.find(['"', '\''])
                .and_then(|at| text.get(..at))
                .unwrap_or_default()
        };
        let text = self.tokens.text(token);
        let own = prefix(text);
        let plain = own.is_empty() && !text.contains('\\') && !text.starts_with("\"\"\"");
        if !plain && own != prefix(self.tokens.text(first)) {
            let start = self.tokens.leaf_span(token).start;
            let span = Span {
                start,
                end: start + own.len(),
            };
            self.error(
                span,
                "implicitly-concatenated string has incompatible prefix",
            );
        }
    }
}
