use std::borrow::Cow;

use super::ast::{Attribute, Block, Body, Expr, ExprKind, Item, Part};
use super::label::canonical_label;
use super::layout::{Piece, layout};
use super::lexer::{Kind, Token, lex};
use super::parser::parse;
use crate::Error;
use crate::text::{Span, error};

pub fn format(source: &str) -> Result<String, Error> {
    let tokens = lex(source)?;
    let body = parse(source, &tokens)?;
    let mut normalizer = Normalizer {
        source,
        tokens: &tokens,
        at: 0,
        pieces: Vec::with_capacity(tokens.len() + 16),
    };
    normalizer.body(&body, true);
    normalizer.copy_to(source.len());
    let mut formatted = layout(&normalizer.pieces);
    let written = tokens
        .iter()
        .rev()
        .find(|token| token.kind != Kind::End)
        .map_or(source.len(), |token| token.span.end);
    formatted.extend(std::iter::repeat_n(' ', source.len() - written));
    verify(source, &tokens, &formatted)?;
    Ok(formatted)
}

struct Normalizer<'a, 't> {
    source: &'a str,
    tokens: &'t [Token],
    at: usize,
    pieces: Vec<Piece<'a>>,
}

impl<'a> Normalizer<'a, '_> {
    fn copy_to(&mut self, offset: usize) {
        while let Some(token) = self.tokens.get(self.at) {
            if token.span.start >= offset {
                break;
            }
            self.pieces.push(piece(self.source, *token));
            self.at += 1;
        }
    }

    fn skip_to(&mut self, offset: usize) {
        while self
            .tokens
            .get(self.at)
            .is_some_and(|token| token.span.start < offset)
        {
            self.at += 1;
        }
    }

    fn insert(&mut self, kind: Kind, text: &'static str) {
        self.pieces.push(Piece {
            kind,
            text: Cow::Borrowed(text),
        });
    }

    fn body(&mut self, body: &Body<'a>, top: bool) {
        for item in &body.items {
            match item {
                Item::Attribute(attribute) => self.attribute(attribute, false),
                Item::Block(block) => self.block(block, top),
            }
        }
    }

    fn block(&mut self, block: &Block<'a>, top: bool) {
        for label in &block.labels {
            self.copy_to(label.span.start);
            self.insert(Kind::OpenQuote, "\"");
            self.pieces.push(Piece {
                kind: Kind::Literal,
                text: canonical_label(label.text),
            });
            self.insert(Kind::CloseQuote, "\"");
            self.skip_to(label.span.end);
        }
        let variable = top && block.name.text == "variable";
        if !variable {
            return self.body(&block.body, false);
        }
        for item in &block.body.items {
            match item {
                Item::Attribute(attribute) => {
                    self.attribute(attribute, attribute.name.text == "type");
                }
                Item::Block(block) => self.block(block, false),
            }
        }
    }

    fn attribute(&mut self, attribute: &Attribute<'a>, is_type: bool) {
        let value = &attribute.value;
        if is_type {
            if let Some(name) = legacy_type(value) {
                self.copy_to(value.span.start);
                self.type_name(name);
                self.skip_to(value.span.end);
            }
        } else if let Some(inner) = wrapped(value) {
            self.copy_to(value.span.start);
            self.unwrap(value.span, inner);
        }
    }

    fn type_name(&mut self, name: &'static str) {
        let (outer, inner) = name.split_once('(').unwrap_or((name, ""));
        self.insert(Kind::Ident, outer);
        if let Some(inner) = inner.strip_suffix(')') {
            self.insert(Kind::OpenParen, "(");
            self.insert(Kind::Ident, inner);
            self.insert(Kind::CloseParen, ")");
        }
    }

    fn unwrap(&mut self, outer: Span, inner: &Expr<'a>) {
        let first = self.at + 2;
        self.skip_to(outer.end);
        let last = self.at.saturating_sub(2);
        let mut range = self.tokens.get(first..last).unwrap_or_default();
        while let [head, tail @ ..] = range
            && head.kind == Kind::Newline
        {
            range = tail;
        }
        while let [head @ .., tail] = range
            && tail.kind == Kind::Newline
        {
            range = head;
        }
        let parens = !matches!(inner.kind, ExprKind::Paren(_))
            && range.iter().any(|token| token.kind == Kind::Newline);
        if parens {
            self.insert(Kind::OpenParen, "(");
        }
        self.pieces
            .extend(range.iter().map(|token| piece(self.source, *token)));
        if parens {
            self.insert(Kind::CloseParen, ")");
        }
    }
}

fn piece(source: &str, token: Token) -> Piece<'_> {
    let text = token.span.text(source);
    Piece {
        kind: if token.kind == Kind::Ident && text == "in" {
            Kind::In
        } else {
            token.kind
        },
        text: Cow::Borrowed(text),
    }
}

fn wrapped<'e, 'a>(value: &'e Expr<'a>) -> Option<&'e Expr<'a>> {
    let ExprKind::Template(template) = &value.kind else {
        return None;
    };
    match template.parts.as_slice() {
        [Part::Interpolation(inner)] if !template.heredoc => Some(inner),
        _ => None,
    }
}

fn legacy_type(value: &Expr<'_>) -> Option<&'static str> {
    match &value.kind {
        ExprKind::Template(template) if !template.heredoc => match template.parts.as_slice() {
            [Part::Literal(literal)] => match literal.text {
                "string" => Some("string"),
                "list" => Some("list(string)"),
                "map" => Some("map(string)"),
                _ => None,
            },
            _ => None,
        },
        ExprKind::Variable("list") => Some("list(any)"),
        ExprKind::Variable("map") => Some("map(any)"),
        ExprKind::Variable("set") => Some("set(any)"),
        _ => None,
    }
}

fn verify(source: &str, _tokens: &[Token], formatted: &str) -> Result<(), Error> {
    let tokens = lex(formatted).map_err(|problem| unsafe_change(source, &problem))?;
    _ = parse(formatted, &tokens).map_err(|problem| unsafe_change(source, &problem))?;
    Ok(())
}

fn unsafe_change(source: &str, problem: &Error) -> Error {
    error(
        source,
        0,
        format!("the formatted file would not mean the same, so it is left as it was ({problem})"),
    )
}
