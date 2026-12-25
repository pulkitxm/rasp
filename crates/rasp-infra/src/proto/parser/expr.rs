/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::{Noun, Place};
use super::super::token::{Cursor, Span, TokenId, TokenKind, Tokens};
use super::super::tree::{Array, Dict, Expr, FieldExpr, Item, PrefixedExpr, RangeExpr};
use super::list::{List, Rules};
use super::{Parser, starts_expr, starts_path};

const MAX_EXPR_DEPTH: usize = 100;

struct Elements {
    within: Noun,
    angles: bool,
}

impl List for Elements {
    type Element = Expr;

    fn rules(&self) -> Rules {
        let array = self.within == Noun::Array;
        Rules {
            within: self.within,
            delimiters: if array {
                &[Keyword::Comma]
            } else {
                &[Keyword::Comma, Keyword::Semicolon]
            },
            required: array,
            exhaust: !self.angles,
            trailing: !array,
        }
    }

    fn parse(&mut self, parser: &mut Parser<'_>, cursor: &mut Cursor) -> Option<Expr> {
        parser.expr(cursor, self.within.within())
    }

    fn describe(tokens: &Tokens<'_>, element: &Expr) -> (Span, Noun) {
        (element.span(tokens), Noun::of_expr(tokens, element))
    }

    fn starts(tokens: &Tokens<'_>, token: TokenId) -> bool {
        starts_expr(tokens, token)
    }

    fn stops(&self, tokens: &Tokens<'_>, token: TokenId) -> bool {
        self.angles && tokens.is(token, Keyword::Greater)
    }
}

impl Parser<'_> {
    pub(super) fn expr(&mut self, cursor: &mut Cursor, place: Place) -> Option<Expr> {
        let first = self.prefixed(cursor, place)?;
        let Some(next) = cursor.peek() else {
            return Some(first);
        };
        if self.starts_next_field(*cursor, next) {
            return Some(first);
        }
        if matches!(place.subject, Noun::Array | Noun::Dict) {
            match self.tokens.keyword(next) {
                Some(keyword @ (Keyword::Equals | Keyword::Colon)) => {
                    if keyword == Keyword::Equals {
                        let span = self.tokens.span(next);
                        self.error(Some(span), "unexpected `=` in expression");
                    }
                    cursor.next(&self.tokens);
                    return Some(Expr::Field(Box::new(FieldExpr {
                        key: Some(first),
                        colon: Some(next),
                        value: self.ranged(cursor, place),
                    })));
                }
                Some(Keyword::Braces | Keyword::Less | Keyword::Brackets)
                    if place.subject == Noun::Dict =>
                {
                    return Some(Expr::Field(Box::new(FieldExpr {
                        key: Some(first),
                        colon: None,
                        value: self.ranged(cursor, place),
                    })));
                }
                _ => {}
            }
        }
        Some(self.range_after(cursor, first))
    }

    fn ranged(&mut self, cursor: &mut Cursor, place: Place) -> Option<Expr> {
        let first = self.prefixed(cursor, place)?;
        if let Some(next) = cursor.peek()
            && self.starts_next_field(*cursor, next)
        {
            return Some(first);
        }
        Some(self.range_after(cursor, first))
    }

    fn range_after(&mut self, cursor: &mut Cursor, first: Expr) -> Expr {
        let Some(to) = cursor
            .peek()
            .filter(|next| self.tokens.is(*next, Keyword::To))
        else {
            return first;
        };
        cursor.next(&self.tokens);
        let end = if self.enter(to) {
            self.ranged(cursor, Noun::Keyword(Keyword::To).after())
        } else {
            None
        };
        self.leave();
        Expr::Range(Box::new(RangeExpr {
            start: first,
            to,
            end,
        }))
    }

    fn starts_next_field(&self, mut cursor: Cursor, next: TokenId) -> bool {
        if self.tokens.kind(next) != TokenKind::Ident {
            return false;
        }
        cursor.next(&self.tokens);
        cursor.peek().is_some_and(|after| {
            matches!(
                self.tokens.keyword(after),
                Some(
                    Keyword::Equals
                        | Keyword::Colon
                        | Keyword::Braces
                        | Keyword::Less
                        | Keyword::Brackets
                )
            )
        })
    }

    fn prefixed(&mut self, cursor: &mut Cursor, place: Place) -> Option<Expr> {
        let Some(prefix) = cursor
            .peek()
            .filter(|next| self.tokens.is(*next, Keyword::Minus))
        else {
            return self.solo(cursor, place);
        };
        cursor.next(&self.tokens);
        let place = Noun::Keyword(Keyword::Minus).after();
        let expr = if self.enter_expr(prefix) {
            self.prefixed(cursor, place)
        } else {
            while self.peek_is(*cursor, Keyword::Minus) {
                cursor.next(&self.tokens);
            }
            self.solo(cursor, place)
        };
        self.expr_depth = self.expr_depth.saturating_sub(1);
        Some(Expr::Prefixed(Box::new(PrefixedExpr { prefix, expr })))
    }

    fn solo(&mut self, cursor: &mut Cursor, place: Place) -> Option<Expr> {
        let Some(next) = cursor.peek() else {
            self.unexpected_end(*cursor, Noun::Expr.within());
            return None;
        };
        if matches!(
            self.tokens.kind(next),
            TokenKind::String | TokenKind::Number
        ) {
            cursor.next(&self.tokens);
            return Some(Expr::Literal(next));
        }
        if starts_path(&self.tokens, next) {
            return self.path(cursor).map(Expr::Path);
        }
        match self.tokens.keyword(next) {
            Some(Keyword::Brackets) => {
                cursor.next(&self.tokens);
                Some(self.array(next))
            }
            Some(Keyword::Braces | Keyword::Less) => {
                cursor.next(&self.tokens);
                Some(self.dict(cursor, next))
            }
            _ => {
                self.unexpected(next, place);
                None
            }
        }
    }

    fn enter_expr(&mut self, token: TokenId) -> bool {
        self.expr_depth += 1;
        if self.expr_depth == MAX_EXPR_DEPTH + 1 {
            let span = self.tokens.leaf_span(token);
            let message = format!("expression nesting depth must be at most {MAX_EXPR_DEPTH}");
            self.error(Some(span), message);
        }
        self.expr_depth <= MAX_EXPR_DEPTH
    }

    fn array(&mut self, brackets: TokenId) -> Expr {
        let mut elements = Vec::new();
        if self.enter_expr(brackets) {
            let mut children = self.tokens.children(brackets);
            let list = Elements {
                within: Noun::Array,
                angles: false,
            };
            elements = self.list(&mut children, list);
        }
        self.expr_depth = self.expr_depth.saturating_sub(1);
        Expr::Array(Array { brackets, elements })
    }

    fn dict(&mut self, cursor: &mut Cursor, braces: TokenId) -> Expr {
        let angles = self.tokens.is(braces, Keyword::Less);
        let mut fields = Vec::new();
        if self.enter_expr(braces) {
            let list = Elements {
                within: Noun::Dict,
                angles,
            };
            let elements = if angles {
                self.list(cursor, list)
            } else {
                let mut children = self.tokens.children(braces);
                self.list(&mut children, list)
            };
            fields = elements
                .into_iter()
                .map(|item| self.dict_field(item))
                .collect();
            if angles {
                self.close_angles(cursor, braces);
            }
        } else if angles {
            self.skip_angles(cursor, braces);
        }
        self.expr_depth = self.expr_depth.saturating_sub(1);
        Expr::Dict(Dict { braces, fields })
    }

    fn dict_field(&mut self, item: Item<Expr>) -> Item<FieldExpr> {
        let value = match item.value {
            Expr::Field(field) => *field,
            other => {
                let got = Noun::of_expr(&self.tokens, &other);
                let span = other.span(&self.tokens);
                let place = Noun::Dict.within();
                self.error(Some(span), format!("unexpected {got} {place}"));
                FieldExpr {
                    key: None,
                    colon: None,
                    value: Some(other),
                }
            }
        };
        Item {
            value,
            delimiter: item.delimiter,
        }
    }

    fn skip_angles(&mut self, cursor: &mut Cursor, open: TokenId) {
        let mut depth = 1;
        while let Some(token) = cursor.next(&self.tokens) {
            match self.tokens.keyword(token) {
                Some(Keyword::Less) => depth += 1,
                Some(Keyword::Greater) => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                self.tokens.fuse(open, token);
                return;
            }
        }
    }
}
