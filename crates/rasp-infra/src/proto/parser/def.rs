/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::{Noun, Place};
use super::super::token::{Cursor, Span, TokenId};
use super::super::tree::{Def, DefKind, Item, Path, Signature, Type, TypeList};
use super::types::Parameters;
use super::{Parser, starts_expr, starts_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Inputs,
    Outputs,
    Value,
    Options,
    Body,
}

pub(super) struct DefParser<'p, 'a> {
    parser: &'p mut Parser<'a>,
    keyword: Option<&'a str>,
    within: Noun,
    def: Def,
    inputs: Option<TokenId>,
    returns: Option<TokenId>,
    outputs: Option<TokenId>,
    bare_output: Option<Type>,
    braces: Option<TokenId>,
}

impl<'p, 'a> DefParser<'p, 'a> {
    pub(super) fn new(
        parser: &'p mut Parser<'a>,
        keyword: Option<&'a str>,
        within: Noun,
        ty: Option<Type>,
        name: Option<Path>,
    ) -> Self {
        Self {
            parser,
            keyword,
            within,
            def: Def {
                ty,
                name,
                signature: None,
                equals: None,
                value: None,
                options: None,
                body: None,
                semicolon: None,
                kind: DefKind::Invalid,
            },
            inputs: None,
            returns: None,
            outputs: None,
            bare_output: None,
            braces: None,
        }
    }

    pub(super) fn parse(mut self, cursor: &mut Cursor) -> Def {
        let mut latest: Option<Part> = None;
        while let Some(part) = self.next_part(*cursor) {
            let Some(span) = self.part(cursor, part) else {
                continue;
            };
            match latest {
                Some(latest) if part < latest => {
                    let what = self.describe(part);
                    let place = self.describe(latest).after();
                    self.parser
                        .error(Some(span), format!("unexpected {what} {place}"));
                }
                Some(latest) if part == latest => {
                    let what = self.describe(part);
                    self.parser
                        .error(Some(span), format!("encountered more than one {what}"));
                }
                _ => latest = Some(part),
            }
            if latest == Some(Part::Body) {
                break;
            }
        }
        if latest != Some(Part::Body) {
            self.def.semicolon = self.parser.semicolon(cursor, Noun::Def, true);
        }
        if self.within == Noun::Enum
            && self.def.name.is_none()
            && self.braces.is_none()
            && let Some(Type::Path(path)) = self.def.ty
        {
            self.def.name = Some(path);
            self.def.ty = None;
        }
        self.finish()
    }

    fn finish(mut self) -> Def {
        self.signature();
        if let Some(braces) = self.braces {
            let within = match self.keyword {
                Some("message") => Noun::Message,
                Some("enum") => Noun::Enum,
                Some("service") => Noun::Service,
                Some("extend") => Noun::Extend,
                Some("group") => Noun::Field,
                Some("oneof") => Noun::Oneof,
                Some("rpc") => Noun::Method,
                _ => Noun::Def,
            };
            self.def.body = Some(self.parser.body(braces, within));
        }
        self.def.kind = self.kind();
        self.def
    }

    fn signature(&mut self) {
        let mut signature = Signature {
            returns: self.returns,
            ..Signature::default()
        };
        if let Some(brackets) = self.inputs {
            signature.inputs = Some(self.type_list(brackets, Noun::MethodInputs));
        }
        if let Some(brackets) = self.outputs {
            signature.outputs = Some(self.type_list(brackets, Noun::MethodOutputs));
        } else if let Some(ty) = self.bare_output.take() {
            let span = ty.span(&self.parser.tokens);
            self.parser
                .error(Some(span), "missing `(...)` around method return type");
            signature.outputs = Some(TypeList {
                brackets: None,
                types: vec![Item {
                    value: ty,
                    delimiter: None,
                }],
            });
        }
        if signature.returns.is_some() || signature.inputs.is_some() || signature.outputs.is_some()
        {
            self.def.signature = Some(signature);
        }
    }

    fn type_list(&mut self, brackets: TokenId, what: Noun) -> TypeList {
        let mut children = self.parser.tokens.children(brackets);
        TypeList {
            brackets: Some(brackets),
            types: self.parser.list(&mut children, Parameters(what)),
        }
    }

    fn kind(&self) -> DefKind {
        let tokens = &self.parser.tokens;
        let kind = self.def.classify(tokens);
        let named = self
            .def
            .name
            .is_some_and(|name| name.ident(tokens).is_some());
        let valid = match kind {
            DefKind::Extend => self.def.name.is_some(),
            DefKind::Method => {
                named
                    && self
                        .def
                        .signature
                        .as_ref()
                        .is_some_and(|sig| sig.inputs.is_some() && sig.outputs.is_some())
            }
            DefKind::Option | DefKind::Invalid => true,
            _ => named,
        };
        if valid { kind } else { DefKind::Invalid }
    }

    fn describe(&self, part: Part) -> Noun {
        match part {
            Part::Inputs => Noun::MethodInputs,
            Part::Outputs => Noun::MethodOutputs,
            Part::Value if self.keyword == Some("option") => Noun::OptionValue,
            Part::Value if self.def.ty.is_none() => Noun::EnumValue,
            Part::Value => Noun::FieldTag,
            Part::Options => Noun::CompactOptions,
            Part::Body => Noun::Body,
        }
    }

    fn next_part(&self, cursor: Cursor) -> Option<Part> {
        let next = cursor.peek()?;
        let tokens = &self.parser.tokens;
        match tokens.keyword(next) {
            Some(Keyword::Parens) => return Some(Part::Inputs),
            Some(Keyword::Returns) => return Some(Part::Outputs),
            Some(Keyword::Equals) => return Some(Part::Value),
            Some(Keyword::Brackets) => return Some(Part::Options),
            Some(Keyword::Braces) => return Some(Part::Body),
            _ => {}
        }
        let bare_value = !starts_path(tokens, next)
            && starts_expr(tokens, next)
            && self.def.value.is_none()
            && self.def.options.is_none()
            && self.braces.is_none();
        bare_value.then_some(Part::Value)
    }

    fn part(&mut self, cursor: &mut Cursor, part: Part) -> Option<Span> {
        match part {
            Part::Inputs => {
                let parens = cursor.next(&self.parser.tokens)?;
                self.inputs.get_or_insert(parens);
                Some(self.parser.tokens.span(parens))
            }
            Part::Outputs => self.outputs(cursor),
            Part::Value => self.value(cursor),
            Part::Options => {
                let brackets = cursor.next(&self.parser.tokens)?;
                if self.def.options.is_none() {
                    self.def.options = Some(self.parser.compact_options(brackets));
                }
                Some(self.parser.tokens.span(brackets))
            }
            Part::Body => {
                let braces = cursor.next(&self.parser.tokens)?;
                self.braces.get_or_insert(braces);
                Some(self.parser.tokens.span(braces))
            }
        }
    }

    fn outputs(&mut self, cursor: &mut Cursor) -> Option<Span> {
        let returns = cursor.next(&self.parser.tokens)?;
        self.returns.get_or_insert(returns);
        let span = self.parser.tokens.span(returns);
        let place: Place = Noun::Keyword(Keyword::Returns).after();
        let vacant = self.outputs.is_none() && self.bare_output.is_none();
        match self.parser.expect(cursor, Keyword::Parens, place) {
            Ok(list) => {
                if vacant {
                    self.outputs = Some(list);
                }
                Some(span.join(self.parser.tokens.span(list)))
            }
            Err(diagnostic) => {
                let typed = cursor
                    .peek()
                    .is_some_and(|next| starts_path(&self.parser.tokens, next));
                if !typed {
                    self.parser.errors.push(diagnostic);
                    return None;
                }
                let Some(ty) = self.parser.ty(cursor, place) else {
                    return Some(span);
                };
                let span = span.join(ty.span(&self.parser.tokens));
                if vacant {
                    self.bare_output = Some(ty);
                }
                Some(span)
            }
        }
    }

    fn value(&mut self, cursor: &mut Cursor) -> Option<Span> {
        let place = Noun::Def.within();
        let equals = match self.parser.expect(cursor, Keyword::Equals, place) {
            Ok(token) => Some(token),
            Err(diagnostic) => {
                self.parser.errors.push(diagnostic);
                None
            }
        };
        let expr = self.parser.expr(cursor, place)?;
        let span = expr.span(&self.parser.tokens);
        let span = equals.map_or(span, |equals| self.parser.tokens.span(equals).join(span));
        if self.def.value.is_none() {
            self.def.equals = equals;
            self.def.value = Some(expr);
        }
        Some(span)
    }
}
