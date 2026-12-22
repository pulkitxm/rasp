/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::Noun;
use super::super::token::{Cursor, Span, TokenId, TokenKind, Tokens};
use super::super::tree::{
    Body, CompactOption, CompactOptions, Decl, Expr, Import, Package, Path, Range, Syntax, Type,
};
use super::def::DefParser;
use super::list::{List, Rules};
use super::{Parser, starts_expr, starts_path};
use crate::limit;

struct Options;

struct Ranges {
    within: Noun,
    last: Option<TokenId>,
    failed: bool,
}

impl List for Options {
    type Element = CompactOption;

    fn rules(&self) -> Rules {
        Rules {
            within: Noun::CompactOptions,
            delimiters: &[Keyword::Comma],
            required: true,
            exhaust: true,
            trailing: false,
        }
    }

    fn parse(&mut self, parser: &mut Parser<'_>, cursor: &mut Cursor) -> Option<CompactOption> {
        let place = Noun::CompactOptions.within();
        let path = parser.path(cursor)?;
        let next = cursor.peek();
        let mut equals = None;
        match next.map(|token| parser.tokens.text(token)) {
            Some(":") => {
                let span = next.map(|token| parser.tokens.span(token));
                parser.error(span, "unexpected `:` in compact option");
                equals = cursor.next(&parser.tokens);
            }
            Some("=") => equals = cursor.next(&parser.tokens),
            _ => {
                if let Some(token) = next {
                    parser.unexpected(token, place);
                }
            }
        }
        let value = parser.expr(cursor, place)?;
        Some(CompactOption {
            path,
            equals,
            value,
        })
    }

    fn describe(tokens: &Tokens<'_>, element: &CompactOption) -> (Span, Noun) {
        (element.span(tokens), Noun::Tokens)
    }

    fn starts(tokens: &Tokens<'_>, token: TokenId) -> bool {
        starts_path(tokens, token)
    }

    fn stops(&self, _tokens: &Tokens<'_>, _token: TokenId) -> bool {
        false
    }
}

impl List for &mut Ranges {
    type Element = Expr;

    fn rules(&self) -> Rules {
        Rules {
            within: self.within,
            delimiters: &[Keyword::Comma],
            required: true,
            exhaust: false,
            trailing: false,
        }
    }

    fn parse(&mut self, parser: &mut Parser<'_>, cursor: &mut Cursor) -> Option<Expr> {
        self.last = cursor.peek();
        let expr = parser.expr(cursor, self.within.within());
        self.failed = expr.is_none();
        expr
    }

    fn describe(tokens: &Tokens<'_>, element: &Expr) -> (Span, Noun) {
        (element.span(tokens), Noun::of_expr(tokens, element))
    }

    fn starts(tokens: &Tokens<'_>, token: TokenId) -> bool {
        starts_expr(tokens, token)
    }

    fn stops(&self, tokens: &Tokens<'_>, token: TokenId) -> bool {
        if matches!(
            tokens.keyword(token),
            Some(Keyword::Semicolon | Keyword::Brackets)
        ) {
            return true;
        }
        let Some(last) = self.last else { return false };
        tokens.kind(token) == TokenKind::Ident
            && tokens
                .slice(Span {
                    start: tokens.span(last).end,
                    end: tokens.span(token).start,
                })
                .contains('\n')
    }
}

fn starts_decl(tokens: &Tokens<'_>, token: TokenId) -> bool {
    starts_path(tokens, token)
        || matches!(
            tokens.keyword(token),
            Some(Keyword::Semicolon | Keyword::Braces)
        )
}

impl Parser<'_> {
    pub(super) fn decl(&mut self, cursor: &mut Cursor, within: Noun) -> Option<Decl> {
        let first = self.first_of_decl(cursor, within)?;
        if self.tokens.is(first, Keyword::Semicolon) {
            cursor.next(&self.tokens);
            return Some(Decl::Empty(first));
        }
        if self.tokens.is(first, Keyword::Braces) {
            cursor.next(&self.tokens);
            return Some(Decl::Body(self.body(first, within)));
        }
        let mark = *cursor;
        let (ty, path) = self.type_and_path(cursor, within.within(), true);
        let keyword = match ty.as_ref().map(Type::without_prefixes) {
            Some(Type::Path(path)) => path.ident(&self.tokens),
            _ => None,
        };
        let assigned = self.peek_is(*cursor, Keyword::Equals);
        if let Some(token) = keyword {
            let top = within == Noun::TopLevel;
            match self.tokens.keyword(token) {
                Some(Keyword::Syntax | Keyword::Edition) if top => {
                    return Some(Decl::Syntax(self.syntax(cursor, token)));
                }
                Some(Keyword::Package) if top => {
                    return Some(Decl::Package(self.package(cursor, token, path)));
                }
                Some(Keyword::Import) if !assigned && (top || !self.names(*cursor, path)) => {
                    return Some(Decl::Import(self.import(cursor, token, path)));
                }
                Some(Keyword::Reserved | Keyword::Extensions) if !assigned => {
                    *cursor = mark;
                    return self.range(cursor).map(Decl::Range);
                }
                _ => {}
            }
        }
        let keyword = keyword.map(|token| self.tokens.text(token));
        let def = DefParser::new(self, keyword, within, ty, path).parse(cursor);
        Some(Decl::Def(Box::new(def)))
    }

    fn names(&self, cursor: Cursor, path: Option<Path>) -> bool {
        let quoted = cursor
            .peek()
            .is_some_and(|next| self.tokens.kind(next) == TokenKind::String);
        !quoted && path.is_some_and(|path| path.ident(&self.tokens).is_some())
    }

    fn first_of_decl(&mut self, cursor: &mut Cursor, within: Noun) -> Option<TokenId> {
        let start = cursor.peek()?;
        let mut last = start;
        let mut count = 0;
        while let Some(token) = cursor.peek() {
            if starts_decl(&self.tokens, token) {
                break;
            }
            last = token;
            count += 1;
            cursor.next(&self.tokens);
        }
        if count == 1 {
            self.unexpected(start, within.within());
        } else if count == 2 {
            let span = self.tokens.span(start).join(self.tokens.span(last));
            let place = within.within();
            self.error(Some(span), format!("unexpected tokens {place}"));
        }
        cursor.peek()
    }

    pub(super) fn body(&mut self, braces: TokenId, within: Noun) -> Body {
        let mut decls = Vec::new();
        if self.enter(braces) {
            let mut cursor = self.tokens.children(braces);
            while !cursor.is_done() && !limit::step() {
                decls.extend(self.decl(&mut cursor, within));
            }
        }
        self.leave();
        Body { braces, decls }
    }

    fn syntax(&mut self, cursor: &mut Cursor, keyword: TokenId) -> Syntax {
        let what = if self.tokens.is(keyword, Keyword::Edition) {
            Noun::Edition
        } else {
            Noun::Syntax
        };
        let mut syntax = Syntax {
            keyword,
            equals: None,
            value: None,
            options: None,
            semicolon: None,
        };
        if cursor.is_done() {
            self.unexpected_end(*cursor, what.within());
            return syntax;
        }
        match self.expect(cursor, Keyword::Equals, what.within()) {
            Ok(token) => syntax.equals = Some(token),
            Err(diagnostic) => self.errors.push(diagnostic),
        }
        let has_value = cursor
            .peek()
            .is_some_and(|next| starts_expr(&self.tokens, next));
        if syntax.equals.is_some() || has_value {
            syntax.value = self.expr(cursor, what.within());
        }
        syntax.options = self.options(cursor);
        syntax.semicolon = self.semicolon(cursor, what, syntax.value.is_some());
        syntax
    }

    fn package(&mut self, cursor: &mut Cursor, keyword: TokenId, path: Option<Path>) -> Package {
        let mut package = Package {
            keyword,
            path,
            options: None,
            semicolon: None,
        };
        if cursor.is_done() && path.is_none() {
            self.unexpected_end(*cursor, Noun::Package.within());
            return package;
        }
        package.options = self.options(cursor);
        package.semicolon = self.semicolon(cursor, Noun::Package, true);
        package
    }

    fn import(&mut self, cursor: &mut Cursor, keyword: TokenId, path: Option<Path>) -> Import {
        let next = cursor.peek();
        let mut path = path;
        let mut modifiers = Vec::new();
        while let Some(ident) = path.and_then(|path| path.ident(&self.tokens))
            && self.tokens.keyword(ident).is_some_and(Keyword::is_modifier)
        {
            modifiers.push(ident);
            path = None;
            if cursor
                .peek()
                .is_some_and(|next| starts_path(&self.tokens, next))
            {
                path = self.path(cursor);
            }
        }
        let mut target = path.map(Expr::Path);
        if target.is_none() && next.is_some_and(|next| starts_expr(&self.tokens, next)) {
            target = self.expr(cursor, Noun::Import.within());
        }
        let options = self.options(cursor);
        let semicolon = if target.is_none() && cursor.is_done() {
            self.unexpected_after_import(*cursor);
            None
        } else {
            self.semicolon(cursor, Noun::Import, true)
        };
        Import {
            keyword,
            modifiers,
            path: target,
            options,
            semicolon,
        }
    }

    fn unexpected_after_import(&mut self, cursor: Cursor) {
        let place = Noun::Import.within();
        match cursor.end(&self.tokens) {
            Some(end) => self.unexpected(end, place),
            None => self.unexpected_end(cursor, place),
        }
    }

    fn range(&mut self, cursor: &mut Cursor) -> Option<Range> {
        let keyword = cursor.next(&self.tokens)?;
        let mut list = Ranges {
            within: if self.tokens.is(keyword, Keyword::Reserved) {
                Noun::Reserved
            } else {
                Noun::Extensions
            },
            last: None,
            failed: false,
        };
        let ranges = if self.peek_is(*cursor, Keyword::Brackets) {
            Vec::new()
        } else {
            self.list(cursor, &mut list)
        };
        let options = self.options(cursor);
        let report = options.is_some() || !list.failed;
        let semicolon = self.semicolon(cursor, list.within, report);
        Some(Range {
            keyword,
            ranges,
            options,
            semicolon,
        })
    }

    pub(super) fn options(&mut self, cursor: &mut Cursor) -> Option<CompactOptions> {
        let brackets = cursor
            .peek()
            .filter(|next| self.tokens.is(*next, Keyword::Brackets))?;
        cursor.next(&self.tokens);
        Some(self.compact_options(brackets))
    }

    pub(super) fn compact_options(&mut self, brackets: TokenId) -> CompactOptions {
        let mut children = self.tokens.children(brackets);
        CompactOptions {
            brackets,
            entries: self.list(&mut children, Options),
        }
    }
}
