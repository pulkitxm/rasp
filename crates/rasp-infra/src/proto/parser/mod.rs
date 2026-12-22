/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod decl;
mod def;
mod expr;
mod list;
mod path;
mod types;

use super::keyword::Keyword;
use super::lexer::{Lexed, lex};
use super::noun::{Noun, Place};
use super::token::{Cursor, Span, TokenId, TokenKind, Tokens};
use super::tree::{Diagnostic, File};
use crate::Error;
use crate::limit;

const MAX_DEPTH: usize = 100;

struct Parser<'a> {
    tokens: Tokens<'a>,
    errors: Vec<Diagnostic>,
    depth: usize,
    expr_depth: usize,
    too_deep: Option<usize>,
}

pub fn parse(text: &str) -> Result<File<'_>, Error> {
    let Lexed { tokens, errors } = lex(text);
    let mut parser = Parser {
        tokens,
        errors,
        depth: 0,
        expr_depth: 0,
        too_deep: None,
    };
    let mut cursor = parser.tokens.cursor();
    let mut decls = Vec::new();
    while !cursor.is_done() && !limit::step() {
        decls.extend(parser.decl(&mut cursor, Noun::TopLevel));
    }
    let too_deep = parser.too_deep.or_else(|| find_too_deep(&parser.tokens));
    let file = File {
        tokens: parser.tokens,
        decls,
        errors: parser.errors,
    };
    match too_deep {
        Some(offset) => {
            let message = format!("nesting is deeper than {MAX_DEPTH} levels");
            Err(file.error_at(offset, message))
        }
        None => Ok(file),
    }
}

fn find_too_deep(tokens: &Tokens<'_>) -> Option<usize> {
    let mut depth = 0_usize;
    let deep = tokens.ids().find(|id| {
        let (open, close) = tokens.ends(*id);
        if open != close {
            depth = if *id == open {
                depth.saturating_add(1)
            } else {
                depth.saturating_sub(1)
            };
        }
        depth > 2 * MAX_DEPTH
    });
    deep.map(|id| tokens.leaf_span(id).start)
}

impl Parser<'_> {
    fn error(&mut self, span: Option<Span>, message: impl Into<String>) {
        if let Some(span) = span {
            self.errors.push(Diagnostic {
                span,
                message: message.into(),
            });
        }
    }

    fn unexpected(&mut self, token: TokenId, place: Place) {
        let got = Noun::of_token(&self.tokens, token);
        self.error(
            Some(self.tokens.span(token)),
            format!("unexpected {got} {place}"),
        );
    }

    fn unexpected_end(&mut self, cursor: Cursor, place: Place) {
        if let Some(end) = cursor.end(&self.tokens) {
            let got = Noun::of_token(&self.tokens, end);
            self.error(
                Some(self.tokens.leaf_span(end)),
                format!("unexpected {got} {place}"),
            );
        } else {
            let span = self.end_of_file();
            self.error(Some(span), format!("unexpected {} {place}", Noun::Eof));
        }
    }

    fn end_of_file(&self) -> Span {
        let text = self.tokens.source();
        let end = text
            .char_indices()
            .rev()
            .find(|(_, c)| !super::chars::is_space(*c))
            .map_or(1, |(at, _)| at + 1);
        Span::at(end)
    }

    fn enter(&mut self, token: TokenId) -> bool {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            let start = self.tokens.leaf_span(token).start;
            self.too_deep.get_or_insert(start);
        }
        self.depth <= MAX_DEPTH
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn peek_is(&self, cursor: Cursor, keyword: Keyword) -> bool {
        cursor
            .peek()
            .is_some_and(|token| self.tokens.is(token, keyword))
    }

    fn expect(
        &mut self,
        cursor: &mut Cursor,
        want: Keyword,
        place: Place,
    ) -> Result<TokenId, Diagnostic> {
        let next = cursor.peek();
        if let Some(token) = next {
            if self.tokens.is(token, want) {
                cursor.next(&self.tokens);
                return Ok(token);
            }
            let got = Noun::of_token(&self.tokens, token);
            return Err(Diagnostic {
                span: self.tokens.span(token),
                message: format!("unexpected {got} {place}"),
            });
        }
        let Some(end) = cursor.end(&self.tokens) else {
            return Err(Diagnostic {
                span: self.end_of_file(),
                message: format!("unexpected {} {place}", Noun::Eof),
            });
        };
        let got = match self.tokens.keyword(end) {
            Some(_) => format!("`{}`", self.tokens.text(end)),
            None => Noun::of_token(&self.tokens, end).to_string(),
        };
        Err(Diagnostic {
            span: self.tokens.leaf_span(end),
            message: format!("unexpected {got} {place}"),
        })
    }

    fn semicolon(&mut self, cursor: &mut Cursor, after: Noun, report: bool) -> Option<TokenId> {
        match self.expect(cursor, Keyword::Semicolon, after.after()) {
            Ok(token) => Some(token),
            Err(diagnostic) => {
                if report {
                    self.errors.push(diagnostic);
                }
                None
            }
        }
    }
}

fn starts_path(tokens: &Tokens<'_>, token: TokenId) -> bool {
    tokens.kind(token) == TokenKind::Ident
        || matches!(
            tokens.keyword(token),
            Some(Keyword::Dot | Keyword::Slash | Keyword::Parens)
        )
}

fn starts_expr(tokens: &Tokens<'_>, token: TokenId) -> bool {
    starts_path(tokens, token)
        || matches!(tokens.kind(token), TokenKind::Number | TokenKind::String)
        || matches!(
            tokens.keyword(token),
            Some(Keyword::Minus | Keyword::Braces | Keyword::Brackets | Keyword::Less)
        )
}
