/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::Noun;
use super::super::token::Span;
use super::super::tree::{Def, DefKind, Signature, Type};
use super::path::Limits;
use super::types::FieldPlace;
use super::value::Container;
use super::{Checker, Parent, Syntax};

const MAX_MESSAGE_DEPTH: usize = 32;

fn may_contain(parent: Noun, kind: DefKind) -> bool {
    let message = matches!(parent, Noun::Message | Noun::Group);
    match kind {
        DefKind::Invalid => false,
        DefKind::Message | DefKind::Enum | DefKind::Extend => message || parent == Noun::TopLevel,
        DefKind::Service => parent == Noun::TopLevel,
        DefKind::Field | DefKind::Group => message || matches!(parent, Noun::Extend | Noun::Oneof),
        DefKind::Oneof => message,
        DefKind::EnumValue => parent == Noun::Enum,
        DefKind::Method => parent == Noun::Service,
        DefKind::Option => {
            message
                || matches!(
                    parent,
                    Noun::TopLevel | Noun::Enum | Noun::Service | Noun::Oneof | Noun::Method
                )
        }
    }
}

impl<'f> Checker<'f> {
    pub(super) fn def(&mut self, parent: Parent<'f>, def: &'f Def, noun: Noun) {
        let kind = def.classify(self.tokens);
        let span = def.span(self.tokens);
        if !may_contain(parent.noun, kind) {
            self.bad_nest(span, noun, parent.noun);
        }
        if def.signature.is_some() && kind != DefKind::Method {
            let signature = def.signature.as_ref().and_then(|sig| sig.span(self.tokens));
            let what = Noun::Signature;
            let noun = self.sound_noun(def, noun);
            self.error(signature, format!("{noun} appears to have {what}"));
        }
        match kind {
            DefKind::Invalid => {}
            DefKind::Message
            | DefKind::Enum
            | DefKind::Service
            | DefKind::Oneof
            | DefKind::Extend => self.type_def(def, noun, span),
            DefKind::Field | DefKind::EnumValue | DefKind::Group => {
                self.field(parent, def, noun, span);
            }
            DefKind::Option => self.option(def, noun, span),
            DefKind::Method => self.method(def, span),
        }
    }

    fn sound_noun(&self, def: &Def, noun: Noun) -> Noun {
        let is_named = match (noun, &def.signature) {
            (Noun::Option | Noun::CustomOption, _) => true,
            (Noun::Extend, _) => def.name.is_some(),
            (Noun::Method, None) => false,
            (Noun::Method, Some(signature))
                if signature.inputs.is_none() || signature.outputs.is_none() =>
            {
                false
            }
            _ => def
                .name
                .is_some_and(|name| name.ident(self.tokens).is_some()),
        };
        if is_named { noun } else { Noun::Def }
    }

    fn value_span(&self, def: &Def) -> Option<Span> {
        Span::cover([
            def.equals.map(|equals| self.tokens.span(equals)),
            def.value.as_ref().map(|value| value.span(self.tokens)),
        ])
    }

    fn unexpected_value(&mut self, def: &Def, noun: Noun) {
        let got = def
            .value
            .as_ref()
            .map_or(Noun::Expr, |value| Noun::of_expr(self.tokens, value));
        self.unexpected(self.value_span(def), got, noun.within());
    }

    fn def_options(&mut self, def: &Def, noun: Noun) {
        if let Some(options) = &def.options {
            let noun = self.sound_noun(def, noun);
            self.has_options(noun, options.span(self.tokens));
        }
    }

    fn type_def(&mut self, def: &Def, noun: Noun, span: Span) {
        let after = def
            .keyword(self.tokens)
            .map_or(noun, |keyword| Noun::of_token(self.tokens, keyword))
            .after();
        match def.name {
            None => self.error(span, format!("missing name {after}")),
            Some(name) if noun == Noun::Extend => {
                self.path(noun.within(), name, Limits::ABSOLUTE);
            }
            Some(name) if name.ident(self.tokens).is_none() => {
                let separator = name
                    .components(self.tokens)
                    .find_map(|component| component.separator);
                if let Some(separator) = separator {
                    let got = Noun::of_token(self.tokens, separator);
                    let span = self.tokens.span(separator);
                    self.unexpected(span, got, Noun::Ident.within());
                } else {
                    let got = Noun::of_path(self.tokens, name);
                    self.unexpected(name.span(self.tokens), got, after);
                }
            }
            Some(_) => {}
        }
        for prefix in def.ty.iter().flat_map(Type::prefixes) {
            let modifies = matches!(noun, Noun::Message | Noun::Enum)
                && self
                    .tokens
                    .keyword(prefix)
                    .is_some_and(Keyword::is_type_modifier);
            if !modifies {
                self.unexpected_modifier(prefix, noun.on());
            } else if self.syntax() < Syntax::Edition2024 {
                let text = self.tokens.text(prefix);
                let name = self.syntax().name();
                let message = format!("`{text}` is not supported in {name}");
                self.other(self.tokens.span(prefix), message);
            }
        }
        self.unexpected_value(def, noun);
        self.def_options(def, noun);
    }

    fn field_name(&mut self, def: &Def, noun: Noun, span: Span) {
        match def.name {
            None => self.error(span, format!("missing name {}", noun.within())),
            Some(name) if name.ident(self.tokens).is_none() => {
                let got = Noun::of_path(self.tokens, name);
                self.unexpected(name.span(self.tokens), got, noun.within());
            }
            Some(_) => {}
        }
    }

    fn field(&mut self, parent: Parent<'f>, def: &Def, noun: Noun, span: Span) {
        self.field_name(def, noun, span);
        let tag = if self.sound_noun(def, noun) == Noun::EnumValue {
            Noun::EnumValue
        } else {
            Noun::FieldTag
        };
        if let Some(value) = &def.value {
            self.value(value, Container::None, tag.within());
        } else {
            self.error(span, format!("missing {tag} in declaration"));
        }
        if noun == Noun::Group {
            self.group(def);
        } else if let Some(body) = &def.body {
            let body = self.tokens.span(body.braces);
            self.unexpected(body, Noun::Body, noun.within());
        }
        if let Some(options) = &def.options {
            self.compact_options(options);
        }
        if noun != Noun::EnumValue
            && let Some(ty) = &def.ty
        {
            let place = FieldPlace {
                what: noun,
                in_oneof: parent.noun == Noun::Oneof && parent.def.is_some(),
            };
            self.field_type(place, ty);
        }
    }

    fn group(&mut self, def: &Def) {
        let ident = def.name.and_then(|name| name.ident(self.tokens));
        let capitalized = ident
            .and_then(|ident| self.tokens.text(ident).chars().next())
            .is_some_and(char::is_uppercase);
        if !capitalized {
            let span = def.name.map(|name| name.span(self.tokens));
            self.other(span, "group names must start with an uppercase letter");
        }
        if self.syntax() != Syntax::Proto2 {
            let ty = def.ty.as_ref().map(Type::without_prefixes);
            let span = ty.map(|ty| ty.span(self.tokens));
            self.other(span, "group syntax is not supported");
        }
    }

    fn option(&mut self, def: &Def, noun: Noun, span: Span) {
        if let Some(body) = &def.body {
            let body = self.tokens.span(body.braces);
            self.unexpected(body, Noun::Body, Noun::Option.within());
        }
        self.def_options(def, noun);
        let Some(path) = def.name else {
            self.error(span, format!("missing {} path", Noun::Option));
            return;
        };
        if def.value.is_none() {
            self.error(span, format!("missing {}", Noun::OptionValue));
        }
        self.option_entry(path, def.value.as_ref());
    }

    fn method(&mut self, def: &Def, span: Span) {
        self.field_name(def, Noun::Method, span);
        self.unexpected_value(def, Noun::Method);
        let empty = Signature::default();
        let signature = def.signature.as_ref().unwrap_or(&empty);
        let name = def.name.map(|name| name.span(self.tokens));
        if let Some(inputs) = &signature.inputs {
            self.method_types(inputs, Noun::MethodInputs);
        } else {
            let (inputs, method) = (Noun::MethodInputs, Noun::Method);
            self.error(name, format!("missing {inputs} in {method}"));
        }
        if let Some(outputs) = &signature.outputs {
            self.method_types(outputs, Noun::MethodOutputs);
        } else {
            let returns = signature.returns.map(|returns| self.tokens.span(returns));
            let inputs = signature
                .inputs
                .as_ref()
                .and_then(|list| list.span(self.tokens));
            let (outputs, method) = (Noun::MethodOutputs, Noun::Method);
            let after = returns.or(inputs).or(name);
            self.error(after, format!("missing {outputs} in {method}"));
        }
        for prefix in def.ty.iter().flat_map(Type::prefixes) {
            self.unexpected_modifier(prefix, Noun::Method.on());
        }
        self.def_options(def, Noun::Method);
    }

    pub(super) fn message_depth(&mut self, noun: Noun, def: &Def) {
        let mut depth = self.messages;
        let span = match noun {
            Noun::Message | Noun::Group => def.name.map(|name| name.span(self.tokens)),
            Noun::Field => {
                let Some(Type::Generic(generic)) = def.ty.as_ref().map(Type::without_prefixes)
                else {
                    return;
                };
                if !generic.is_map(self.tokens) || generic.args.types.len() != 2 {
                    return;
                }
                depth += 1;
                Some(generic.span(self.tokens))
            }
            _ => return,
        };
        if depth == MAX_MESSAGE_DEPTH {
            let message = format!("message nesting depth must be less than {MAX_MESSAGE_DEPTH}");
            self.other(span, message);
        }
    }
}
