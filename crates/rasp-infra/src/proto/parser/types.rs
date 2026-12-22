/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::{Noun, Place};
use super::super::token::{Cursor, Span, TokenId, Tokens};
use super::super::tree::{GenericType, Path, PrefixedType, Type, TypeList};
use super::list::{List, Rules};
use super::{MAX_DEPTH, Parser, starts_path};

pub(super) struct Parameters(pub(super) Noun);

struct Arguments;

const RULES: Rules = Rules {
    within: Noun::TypeParams,
    delimiters: &[Keyword::Comma],
    required: true,
    exhaust: true,
    trailing: false,
};

fn describe(tokens: &Tokens<'_>, ty: &Type) -> (Span, Noun) {
    (ty.span(tokens), Noun::of_type(ty))
}

impl List for Parameters {
    type Element = Type;

    fn rules(&self) -> Rules {
        Rules {
            within: self.0,
            ..RULES
        }
    }

    fn parse(&mut self, parser: &mut Parser<'_>, cursor: &mut Cursor) -> Option<Type> {
        parser.ty(cursor, self.0.within())
    }

    fn describe(tokens: &Tokens<'_>, element: &Type) -> (Span, Noun) {
        describe(tokens, element)
    }

    fn starts(tokens: &Tokens<'_>, token: TokenId) -> bool {
        starts_path(tokens, token)
    }

    fn stops(&self, _tokens: &Tokens<'_>, _token: TokenId) -> bool {
        false
    }
}

impl List for Arguments {
    type Element = Type;

    fn rules(&self) -> Rules {
        Rules {
            exhaust: false,
            ..RULES
        }
    }

    fn parse(&mut self, parser: &mut Parser<'_>, cursor: &mut Cursor) -> Option<Type> {
        parser.ty(cursor, Noun::TypeParams.within())
    }

    fn describe(tokens: &Tokens<'_>, element: &Type) -> (Span, Noun) {
        describe(tokens, element)
    }

    fn starts(tokens: &Tokens<'_>, token: TokenId) -> bool {
        starts_path(tokens, token)
    }

    fn stops(&self, tokens: &Tokens<'_>, token: TokenId) -> bool {
        matches!(
            tokens.keyword(token),
            Some(Keyword::Greater | Keyword::Equals)
        )
    }
}

impl Parser<'_> {
    pub(super) fn ty(&mut self, cursor: &mut Cursor, place: Place) -> Option<Type> {
        self.type_and_path(cursor, place, false).0
    }

    pub(super) fn type_and_path(
        &mut self,
        cursor: &mut Cursor,
        place: Place,
        with_path: bool,
    ) -> (Option<Type>, Option<Path>) {
        let in_method = matches!(
            place.subject,
            Noun::MethodInputs | Noun::MethodOutputs | Noun::Keyword(Keyword::Returns)
        );
        let in_list = in_method || place.subject == Noun::TypeParams;
        let mut modifiers = Vec::new();
        let mut type_path = None;
        while let Some(next) = cursor.peek()
            && type_path.is_none()
            && starts_path(&self.tokens, next)
        {
            let Some(path) = self.path(cursor) else { break };
            type_path = Some(path);
            let (first, rest) = path.split_first(&self.tokens);
            let Some(ident) = first.ident(&self.tokens) else {
                break;
            };
            if !in_list
                && modifiers.is_empty()
                && let Some(rest) = rest
                && self.is_split_keyword(ident, *cursor)
            {
                return (Some(Type::Path(first)), Some(rest));
            }
            if self.is_modifier(ident, rest.is_none(), in_list, in_method) {
                modifiers.push(ident);
                type_path = rest;
            }
        }
        if modifiers.len() > MAX_DEPTH {
            let start = self
                .tokens
                .leaf_span(cursor.peek().unwrap_or(TokenId(0)))
                .start;
            self.too_deep.get_or_insert(start);
            modifiers.truncate(MAX_DEPTH);
        }
        let Some(type_path) = type_path.or_else(|| modifiers.pop().map(Path::token)) else {
            return (None, None);
        };
        let mut ty = self.generic(cursor, type_path);
        let mut path = None;
        if with_path {
            if cursor
                .peek()
                .is_some_and(|next| starts_path(&self.tokens, next))
            {
                path = self.path(cursor);
            } else if !in_list
                && matches!(ty, Type::Path(_))
                && let Some(last) = modifiers.pop()
            {
                path = Some(type_path);
                ty = Type::Path(Path::token(last));
            }
        }
        let ty = modifiers.into_iter().rev().fold(ty, |ty, prefix| {
            Type::Prefixed(Box::new(PrefixedType { prefix, ty }))
        });
        (Some(ty), path)
    }

    fn is_split_keyword(&self, ident: TokenId, cursor: Cursor) -> bool {
        matches!(
            self.tokens.keyword(ident),
            Some(Keyword::Package | Keyword::Extend | Keyword::Option)
        ) && !cursor
            .peek()
            .is_some_and(|next| starts_path(&self.tokens, next))
    }

    fn is_modifier(&self, ident: TokenId, alone: bool, in_list: bool, in_method: bool) -> bool {
        let Some(keyword) = self.tokens.keyword(ident) else {
            return false;
        };
        if keyword.is_field_modifier() {
            !in_list || alone
        } else if keyword.is_type_modifier() || keyword.is_import_modifier() {
            alone
        } else {
            keyword.is_method_modifier() && (in_method || alone)
        }
    }

    fn generic(&mut self, cursor: &mut Cursor, path: Path) -> Type {
        let Some(angles) = cursor
            .peek()
            .filter(|next| self.tokens.is(*next, Keyword::Less))
        else {
            return Type::Path(path);
        };
        cursor.next(&self.tokens);
        let types = if self.enter(angles) {
            self.list(cursor, Arguments)
        } else {
            Vec::new()
        };
        self.leave();
        self.close_angles(cursor, angles);
        let args = TypeList {
            brackets: Some(angles),
            types,
        };
        Type::Generic(Box::new(GenericType { path, args }))
    }

    pub(super) fn close_angles(&mut self, cursor: &mut Cursor, open: TokenId) {
        if self.peek_is(*cursor, Keyword::Greater)
            && let Some(close) = cursor.next(&self.tokens)
        {
            self.tokens.fuse(open, close);
        }
    }
}
