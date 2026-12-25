use std::borrow::Cow;

use super::ast::{Attribute, Block, Body, Expr, ExprKind, Item, Part};
use super::label::canonical_label;
use super::layout::{Piece, layout};
use super::lexer::{Kind, Token, lex, mark};
use super::parser::parse;
use super::same::same_body;
use crate::Error;
use crate::text::{Span, error};

const MAX_PASSES: usize = 16;

pub fn format(source: &str) -> Result<String, Error> {
    let (mut formatted, mut nested) = pass(source)?;
    for _ in 1..MAX_PASSES {
        if !nested {
            break;
        }
        (formatted, nested) = pass(&formatted)?;
    }
    Ok(formatted)
}

fn pass(source: &str) -> Result<(String, bool), Error> {
    let tokens = lex(source)?;
    let body = parse(source, &tokens)?;
    let mut normalizer = Normalizer {
        source,
        tokens: &tokens,
        at: 0,
        pieces: Vec::with_capacity(tokens.len() + 16),
        nested: false,
    };
    normalizer.body(&body, true);
    normalizer.copy_to(source.len());
    let Some(mut formatted) = layout(&normalizer.pieces) else {
        return Err(error(
            source,
            0,
            "one line is so long that aligning the lines beside it needs too much space",
        ));
    };
    let written = tokens
        .iter()
        .rev()
        .find(|token| token.kind != Kind::End)
        .map_or_else(|| mark(source), |token| token.span.end);
    formatted.extend(std::iter::repeat_n(' ', source.len() - written));
    if formatted != source {
        verify(source, &tokens, &body, &normalizer.pieces, &formatted)?;
    }
    Ok((formatted, normalizer.nested))
}

struct Normalizer<'a, 't> {
    source: &'a str,
    tokens: &'t [Token],
    at: usize,
    pieces: Vec<Piece<'a>>,
    nested: bool,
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
            if !label.text.is_empty() {
                self.pieces.push(Piece {
                    kind: Kind::Literal,
                    text: canonical_label(label.text),
                });
            }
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
            self.nested |= wrapped(inner).is_some();
            self.copy_to(value.span.start);
            self.unwrap(value.span);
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

    fn unwrap(&mut self, outer: Span) {
        let start = self.at;
        self.skip_to(outer.end);
        let inside = self
            .tokens
            .get(start + 2..self.at.saturating_sub(2))
            .unwrap_or_default();
        let inside = trim_newlines(inside);
        let parens = needs_parens(inside);
        let ends_line = self
            .tokens
            .get(self.at)
            .is_some_and(|token| token.kind == Kind::Newline);
        let heredoc_end = inside
            .last()
            .is_some_and(|token| token.kind == Kind::CloseHeredoc)
            && (parens || !ends_line);
        if heredoc_end || has_unquoted_sequence(inside) {
            self.at = start;
            return;
        }
        if parens {
            self.insert(Kind::OpenParen, "(");
        }
        self.pieces
            .extend(inside.iter().map(|token| piece(self.source, *token)));
        if parens {
            self.insert(Kind::CloseParen, ")");
        }
    }
}

fn trim_newlines(mut tokens: &[Token]) -> &[Token] {
    while let [head, tail @ ..] = tokens
        && head.kind == Kind::Newline
    {
        tokens = tail;
    }
    while let [head @ .., tail] = tokens
        && tail.kind == Kind::Newline
        && head
            .last()
            .is_none_or(|token| token.kind != Kind::LineComment)
    {
        tokens = head;
    }
    tokens
}

fn has_unquoted_sequence(tokens: &[Token]) -> bool {
    let mut open = 0_usize;
    tokens.iter().any(|token| {
        match token.kind {
            Kind::OpenQuote => open += 1,
            Kind::CloseQuote => open = open.saturating_sub(1),
            _ => {}
        }
        open == 0 && matches!(token.kind, Kind::Interpolation | Kind::Directive)
    })
}

fn needs_parens(tokens: &[Token]) -> bool {
    let mut depth = 0_usize;
    let mut previous = None;
    let mut newline = false;
    let mut unsafe_newline = false;
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            Kind::Newline => {
                newline |= previous != Some(Kind::LineComment);
                unsafe_newline |= depth == 0 && index + 1 < tokens.len();
            }
            kind if kind.opens() => depth += 1,
            kind if kind.closes() => depth = depth.saturating_sub(1),
            _ => {}
        }
        previous = Some(token.kind);
    }
    let enclosed = matches!(
        tokens,
        [first, .., last] if first.kind == Kind::OpenParen && last.kind == Kind::CloseParen
    );
    unsafe_newline || (newline && !enclosed)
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

pub(super) fn wrapped<'e, 'a>(value: &'e Expr<'a>) -> Option<&'e Expr<'a>> {
    let ExprKind::Template(template) = &value.kind else {
        return None;
    };
    match template.parts.as_slice() {
        [Part::Interpolation(inner)] if !template.heredoc => Some(inner),
        _ => None,
    }
}

pub(super) fn legacy_type(value: &Expr<'_>) -> Option<&'static str> {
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

fn verify(
    source: &str,
    tokens: &[Token],
    body: &Body<'_>,
    pieces: &[Piece<'_>],
    formatted: &str,
) -> Result<(), Error> {
    let refuse = |reason: &str| {
        error(
            source,
            0,
            format!(
                "the formatted code would not mean the same, so the file is left as it was: {reason}"
            ),
        )
    };
    let after = lex(formatted).map_err(|problem| refuse(&problem.to_string()))?;
    let kept = after.len() == pieces.len() + 1
        && after.iter().zip(pieces).all(|(token, piece)| {
            let same_kind =
                token.kind == piece.kind || (token.kind == Kind::Ident && piece.kind == Kind::In);
            same_kind && token.span.text(formatted) == piece.text
        });
    if !kept || comments(source, tokens) != comments(formatted, &after) {
        return Err(refuse("its tokens differ"));
    }
    let parsed = parse(formatted, &after).map_err(|problem| refuse(&problem.to_string()))?;
    if same_body(body, &parsed, true) {
        Ok(())
    } else {
        Err(refuse("its syntax tree differs"))
    }
}

fn comments<'a>(source: &'a str, tokens: &[Token]) -> Vec<&'a str> {
    tokens
        .iter()
        .filter(|token| matches!(token.kind, Kind::BlockComment | Kind::LineComment))
        .map(|token| token.span.text(source))
        .collect()
}
