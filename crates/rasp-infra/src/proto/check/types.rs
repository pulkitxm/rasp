/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::Noun;
use super::super::token::TokenId;
use super::super::tree::{GenericType, Type, TypeList};
use super::path::Limits;
use super::{Checker, Syntax};

#[derive(Clone, Copy)]
pub(super) struct FieldPlace {
    pub(super) what: Noun,
    pub(super) in_oneof: bool,
}

impl Checker<'_> {
    pub(super) fn method_types(&mut self, list: &TypeList, what: Noun) {
        let [item] = list.types.as_slice() else {
            let count = list.types.len();
            let message = format!("expected exactly one type in {what}, got {count}");
            self.error(list.span(self.tokens), message);
            return;
        };
        let mut streamed = false;
        for prefix in item.value.prefixes() {
            if !self
                .tokens
                .keyword(prefix)
                .is_some_and(Keyword::is_method_modifier)
            {
                self.unexpected_modifier(prefix, Noun::Signature.within());
            } else if streamed {
                let span = self.tokens.span(prefix);
                self.error(span, "encountered more than one `stream`");
            } else {
                streamed = true;
            }
        }
        match &item.value {
            Type::Path(path) => {
                self.path(what.within(), *path, Limits::ABSOLUTE);
            }
            ty => {
                let ty = ty.without_prefixes();
                if !matches!(ty, Type::Path(_)) {
                    let got = Noun::of_type(ty);
                    self.unexpected(ty.span(self.tokens), got, what.within());
                }
            }
        }
    }

    pub(super) fn field_type(&mut self, place: FieldPlace, ty: &Type) {
        let mut prefixes = ty.prefixes();
        if let Some(first) = prefixes.next() {
            self.field_modifier(place, first);
            for prefix in prefixes {
                let what = Noun::Field;
                let span = self.tokens.span(prefix);
                self.error(span, format!("multiple modifiers on {what} type"));
            }
            let inner = ty.without_prefixes();
            if let (Type::Generic(_), Some(last)) = (inner, ty.prefixes().last()) {
                let after = Noun::of_token(self.tokens, last).after();
                self.unexpected(inner.span(self.tokens), Noun::Type, after);
            }
        } else if self.syntax() == Syntax::Proto2 && !place.in_oneof && matches!(ty, Type::Path(_))
        {
            let got = Noun::of_type(ty);
            self.other(ty.span(self.tokens), format!("unexpected {got}"));
        }
        match ty {
            Type::Generic(generic) => self.map(place, generic),
            _ => self.plain_type(place, ty.without_prefixes()),
        }
    }

    fn plain_type(&mut self, place: FieldPlace, ty: &Type) {
        if let Type::Path(path) = ty {
            self.path(place.what.within(), *path, Limits::ABSOLUTE);
        }
    }

    fn field_modifier(&mut self, place: FieldPlace, prefix: TokenId) {
        let text = self.tokens.text(prefix);
        let span = self.tokens.span(prefix);
        if place.in_oneof {
            self.error(span, format!("unexpected `{text}`"));
            return;
        }
        let allowed = match self.tokens.keyword(prefix) {
            Some(Keyword::Required) => self.syntax() == Syntax::Proto2,
            Some(Keyword::Optional) => !self.syntax().is_edition(),
            Some(Keyword::Repeated) => true,
            _ => {
                self.unexpected_modifier(prefix, place.what.on());
                true
            }
        };
        if !allowed {
            self.other(span, format!("unexpected `{text}`"));
        }
    }

    fn map(&mut self, place: FieldPlace, generic: &GenericType) {
        let span = generic.span(self.tokens);
        if !generic.is_map(self.tokens) {
            let message = "generic types other than `map` are not supported";
            self.error(generic.path.span(self.tokens), message);
            return;
        }
        if place.in_oneof {
            let what = Noun::Oneof;
            self.error(
                span,
                format!("map fields are not allowed inside of a {what}"),
            );
            return;
        }
        let [key, value] = generic.args.types.as_slice() else {
            let count = generic.args.types.len();
            let message = format!("expected exactly two type arguments, got {count}");
            self.error(generic.args.span(self.tokens), message);
            return;
        };
        for (item, within) in [(key, Noun::MapKey), (value, Noun::MapValue)] {
            match &item.value {
                ty @ Type::Path(_) => self.plain_type(place, ty),
                Type::Prefixed(prefixed) => {
                    let got = Noun::of_token(self.tokens, prefixed.prefix);
                    let span = self.tokens.span(prefixed.prefix);
                    self.unexpected(span, got, within.within());
                }
                ty @ Type::Generic(_) => {
                    self.unexpected(ty.span(self.tokens), Noun::Type, within.within());
                }
            }
        }
    }
}
