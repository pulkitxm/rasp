use std::collections::HashSet;

use super::ast::{
    Access, Attribute, Binary, Block, Body, Call, Expr, ExprKind, For, Item, Label, Link, Name,
    Operator, Part, Step, Template,
};
use super::lexer::{Kind, Token, escapes, first};
use crate::Error;
use crate::limit;
use crate::text::{Fault, Span};

const MAX_DEPTH: usize = 128;
const OUT_OF_TIME: &str = "the time limit is over";

struct Failed;

type Result<T> = std::result::Result<T, Failed>;

struct Stop<'a> {
    word: Name<'a>,
    span: Span,
}

struct Side<'a> {
    lowest: u8,
    first: Expr<'a>,
    rest: Vec<(Operator, Expr<'a>)>,
}

impl<'a> Side<'a> {
    const fn new(lowest: u8, first: Expr<'a>) -> Self {
        Self {
            lowest,
            first,
            rest: Vec::new(),
        }
    }

    fn with(mut self, operator: Operator, right: Self) -> Self {
        self.rest.push((operator, right.end()));
        self
    }

    fn end(self) -> Expr<'a> {
        let Self { first, rest, .. } = self;
        let Some((_, last)) = rest.last() else {
            return first;
        };
        Expr {
            span: first.span.to(last.span),
            kind: ExprKind::Binary(Box::new(Binary { first, rest })),
        }
    }
}

struct Parser<'a, 't> {
    source: &'a str,
    tokens: &'t [Token],
    at: usize,
    multiline: Vec<bool>,
    depth: usize,
    errors: usize,
    faults: Vec<Fault>,
    recovering: bool,
}

pub fn parse<'a>(source: &'a str, tokens: &[Token]) -> std::result::Result<Body<'a>, Error> {
    let (body, faults) = parse_all(source, tokens);
    first(source, &faults).map_or(Ok(body), Err)
}

pub(crate) fn parse_all<'a>(source: &'a str, tokens: &[Token]) -> (Body<'a>, Vec<Fault>) {
    let mut parser = Parser::new(source, tokens);
    let body = parser.body(None).unwrap_or_else(|Failed| Body {
        items: Vec::new(),
        end: source.len(),
    });
    (body, parser.faults)
}

pub fn parse_template<'a>(
    source: &'a str,
    tokens: &[Token],
) -> std::result::Result<Vec<Part<'a>>, Error> {
    let mut parser = Parser::new(source, tokens);
    let parts = parser.whole_parts(false);
    if parser.current().kind != Kind::End {
        _ = parser.wanted("the end of the string");
    }
    first(source, &parser.faults).map_or(Ok(parts), Err)
}

pub fn parse_expression<'a>(
    source: &'a str,
    tokens: &[Token],
) -> std::result::Result<Expr<'a>, Error> {
    let mut parser = Parser::new(source, tokens);
    let value = parser.expression();
    if value.is_ok() {
        _ = parser.expect(Kind::End, "the end of the value");
    }
    match (first(source, &parser.faults), value) {
        (None, Ok(value)) => Ok(value),
        (Some(error), _) => Err(error),
        (None, Err(Failed)) => Err(crate::text::error(source, 0, "this value is not valid")),
    }
}

const fn operator(kind: Kind) -> Option<(u8, Operator)> {
    Some(match kind {
        Kind::Or => (1, Operator::Or),
        Kind::And => (2, Operator::And),
        Kind::Equal => (3, Operator::Equal),
        Kind::NotEqual => (3, Operator::NotEqual),
        Kind::Less => (4, Operator::Less),
        Kind::LessEqual => (4, Operator::LessEqual),
        Kind::Greater => (4, Operator::Greater),
        Kind::GreaterEqual => (4, Operator::GreaterEqual),
        Kind::Plus => (5, Operator::Add),
        Kind::Minus => (5, Operator::Subtract),
        Kind::Star => (6, Operator::Multiply),
        Kind::Slash => (6, Operator::Divide),
        Kind::Percent => (6, Operator::Modulo),
        _ => return None,
    })
}

impl<'a, 't> Parser<'a, 't> {
    fn new(source: &'a str, tokens: &'t [Token]) -> Self {
        Self {
            source,
            tokens,
            at: 0,
            multiline: vec![false],
            depth: 0,
            errors: 0,
            faults: Vec::new(),
            recovering: false,
        }
    }

    fn skip_trivia(&mut self) {
        let newlines = self.multiline.last().copied().unwrap_or(false);
        while let Some(token) = self.tokens.get(self.at) {
            match token.kind {
                Kind::BlockComment | Kind::LineComment => self.at += 1,
                Kind::Newline if newlines => self.at += 1,
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Token {
        self.skip_trivia();
        self.current()
    }

    fn current(&self) -> Token {
        self.tokens.get(self.at).copied().unwrap_or_else(|| Token {
            kind: Kind::End,
            span: Span::new(self.source.len(), self.source.len()),
        })
    }

    fn current_span(&self) -> Span {
        let token = self.current();
        let comment = self
            .at
            .checked_sub(1)
            .and_then(|at| self.tokens.get(at))
            .filter(|before| token.kind == Kind::Newline && before.kind == Kind::LineComment);
        comment.map_or(token.span, |comment| comment.span.to(token.span))
    }

    fn next(&mut self) -> Token {
        let token = self.peek();
        self.at += 1;
        token
    }

    fn eat(&mut self, kind: Kind) -> Option<Token> {
        let token = self.peek();
        (token.kind == kind).then(|| {
            self.at += 1;
            token
        })
    }

    fn expect(&mut self, kind: Kind, wanted: &str) -> Result<Token> {
        self.eat(kind).ok_or_else(|| self.wanted(wanted))
    }

    fn found(&self, wanted: &str) -> String {
        let token = self.current();
        let found = match token.kind {
            Kind::End => "the end of the file".to_owned(),
            Kind::Newline => "the end of the line".to_owned(),
            _ => {
                let text = token.span.text(self.source);
                let line = text.lines().next().unwrap_or_default();
                format!("`{line}`")
            }
        };
        format!("expected {wanted}, found {found}")
    }

    fn wanted(&mut self, wanted: &str) -> Failed {
        let message = self.found(wanted);
        self.fail(self.current_span(), message)
    }

    fn report(&mut self, span: Span, message: impl Into<String>) {
        self.errors += 1;
        self.faults.push(Fault {
            span,
            message: message.into(),
        });
    }

    fn fail(&mut self, span: Span, message: impl Into<String>) -> Failed {
        if !self.recovering {
            self.report(span, message);
        }
        self.recovering = true;
        Failed
    }

    fn fail_always(&mut self, span: Span, message: impl Into<String>) -> Failed {
        self.recovering = false;
        self.fail(span, message)
    }

    fn unclosed(&mut self, open: Span, wanted: &str) -> Failed {
        if self.current().kind == Kind::End {
            let text = open.text(self.source);
            return self.fail(open, format!("`{text}` is never closed"));
        }
        self.wanted(wanted)
    }

    fn recover(&mut self, end: Kind) -> Token {
        let mut depth = 0_usize;
        loop {
            let token = self.current();
            if token.kind == Kind::End {
                return token;
            }
            self.at += 1;
            if depth == 0 && token.kind == end {
                return token;
            }
            if token.kind.opens() {
                depth += 1;
            } else if token.kind.closes() {
                depth = depth.saturating_sub(1);
            }
        }
    }

    fn closed<T>(&mut self, end: Kind, result: Result<T>) -> Result<T> {
        if result.is_err() {
            _ = self.recover(end);
        }
        result
    }

    fn name(&self, token: Token) -> Name<'a> {
        Name {
            text: token.span.text(self.source),
            span: token.span,
        }
    }

    fn keyword(&mut self, word: &str) -> bool {
        let token = self.peek();
        let found = token.kind == Kind::Ident && token.span.text(self.source) == word;
        self.at += usize::from(found);
        found
    }

    fn at_keyword(&mut self, word: &str) -> bool {
        let token = self.peek();
        token.kind == Kind::Ident && token.span.text(self.source) == word
    }

    fn nested<T>(
        &mut self,
        multiline: bool,
        parse: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        if self.depth >= MAX_DEPTH {
            let token = self.current();
            return Err(self.fail(token.span, "the code is nested too deeply"));
        }
        self.depth += 1;
        self.multiline.push(multiline);
        let result = parse(self);
        _ = self.multiline.pop();
        self.depth -= 1;
        result
    }

    fn skip_newlines(&mut self) {
        while self.eat(Kind::Newline).is_some() {}
    }

    fn body(&mut self, open: Option<Span>) -> Result<Body<'a>> {
        let end = if open.is_some() {
            Kind::CloseBrace
        } else {
            Kind::End
        };
        let mut items = Vec::new();
        let mut names = HashSet::new();
        loop {
            self.skip_newlines();
            let token = self.peek();
            if limit::step() {
                return Err(self.fail_always(token.span, OUT_OF_TIME));
            }
            if token.kind != end && token.kind != Kind::Ident {
                if let (Kind::End, Some(open)) = (token.kind, open) {
                    return Err(self.unclosed(open, "`}`"));
                }
                _ = self.wanted("an argument or a block");
                self.at += 1;
                if open.is_some() {
                    self.leave_block();
                } else {
                    _ = self.recover(end);
                }
            }
            if token.kind != Kind::Ident {
                return Ok(Body {
                    items,
                    end: self.current().span.start,
                });
            }
            let Ok(item) = self.item(&mut names) else {
                _ = self.recover(Kind::Newline);
                continue;
            };
            items.push(item);
            if !matches!(self.peek().kind, Kind::Newline | Kind::End) {
                _ = self.wanted("a new line");
                _ = self.recover(Kind::Newline);
            }
        }
    }

    fn item(&mut self, names: &mut HashSet<&'a str>) -> Result<Item<'a>> {
        let token = self.expect(Kind::Ident, "an argument or a block")?;
        let name = self.name(token);
        match self.peek().kind {
            Kind::Assign => self.attribute(name, names).map(Item::Attribute),
            Kind::OpenBrace | Kind::Ident | Kind::OpenQuote => self.block(name).map(Item::Block),
            _ => {
                let message = self.found("`=` or `{`");
                Err(self.fail_always(name.span, message))
            }
        }
    }

    fn attribute(&mut self, name: Name<'a>, names: &mut HashSet<&'a str>) -> Result<Attribute<'a>> {
        _ = self.expect(Kind::Assign, "`=`")?;
        if !names.insert(name.text) {
            self.report(
                name.span,
                format!("the argument `{}` is set more than once", name.text),
            );
        }
        let value = self.expression()?;
        Ok(Attribute { name, value })
    }

    fn label(&mut self) -> Result<Option<Label<'a>>> {
        let token = self.peek();
        match token.kind {
            Kind::Ident => {
                self.at += 1;
                Ok(Some(Label {
                    text: token.span.text(self.source),
                    span: token.span,
                    quoted: false,
                }))
            }
            Kind::OpenQuote => {
                self.at += 1;
                let mut text = "";
                loop {
                    let part = self.current();
                    self.at += 1;
                    match part.kind {
                        Kind::Literal => {
                            self.check_escapes(part.span);
                            text = part.span.text(self.source);
                        }
                        Kind::CloseQuote => {
                            return Ok(Some(Label {
                                text,
                                span: token.span.to(part.span),
                                quoted: true,
                            }));
                        }
                        Kind::End => {
                            self.at -= 1;
                            self.recovering &= text.contains('\n');
                            return Err(self.fail(part.span, "this block label is never closed"));
                        }
                        _ => {
                            let failed =
                                self.fail_always(part.span, "a block label must be a plain string");
                            if part.kind == Kind::Invalid {
                                return Err(failed);
                            }
                            _ = self.recover(Kind::TemplateEnd);
                        }
                    }
                }
            }
            _ => Ok(None),
        }
    }

    fn check_escapes(&mut self, span: Span) {
        let faults = escapes(self.source, span);
        let broken = span.text(self.source).contains('\n');
        self.recovering |= broken;
        self.errors += faults.len() + usize::from(broken);
        self.faults.extend(faults);
    }

    fn block(&mut self, name: Name<'a>) -> Result<Block<'a>> {
        let mut labels = Vec::new();
        while let Some(label) = self.label()? {
            labels.push(label);
        }
        let next = self.peek();
        if matches!(next.kind, Kind::Assign | Kind::Newline) {
            let message = self.found("`{`");
            return Err(self.fail_always(next.span, message));
        }
        let open = self.expect(Kind::OpenBrace, "`{`")?.span;
        let body = self.nested(false, |parser| parser.block_body(open))?;
        let close = self.expect(Kind::CloseBrace, "`}`")?.span;
        Ok(Block {
            name,
            labels,
            open,
            body,
            close,
        })
    }

    fn block_body(&mut self, open: Span) -> Result<Body<'a>> {
        if matches!(
            self.peek().kind,
            Kind::Newline | Kind::CloseBrace | Kind::End
        ) {
            return self.body(Some(open));
        }
        let mut items = Vec::new();
        if let Ok(attribute) = self.single() {
            items.push(Item::Attribute(attribute));
            let close = self.peek();
            if matches!(close.kind, Kind::Comma | Kind::Newline) {
                let message = self.found("`}` on the same line");
                _ = self.fail_always(close.span, message);
                self.leave_block();
            } else if close.kind != Kind::CloseBrace {
                _ = self.unclosed(open, "`}` on the same line");
                self.leave_block();
            }
        } else {
            _ = self.recover(Kind::Newline);
            self.leave_block();
        }
        Ok(Body {
            items,
            end: self.current().span.start,
        })
    }

    fn leave_block(&mut self) {
        if self.recover(Kind::CloseBrace).kind == Kind::CloseBrace {
            self.at -= 1;
        }
    }

    fn single(&mut self) -> Result<Attribute<'a>> {
        let token = self.peek();
        if token.kind != Kind::Ident {
            self.at += 1;
            let message = "expected an argument, `}` or a new line";
            return Err(self.fail_always(token.span, message));
        }
        self.at += 1;
        let name = self.name(token);
        if self.peek().kind != Kind::Assign {
            let message = self.found("`=`, because a block on one line holds one argument");
            return Err(self.fail_always(name.span, message));
        }
        self.attribute(name, &mut HashSet::new())
    }

    fn expression(&mut self) -> Result<Expr<'a>> {
        if self.depth >= MAX_DEPTH {
            let token = self.current();
            return Err(self.fail(token.span, "the code is nested too deeply"));
        }
        let before = self.errors;
        let span = self.current().span;
        if limit::step() {
            return Err(self.fail_always(span, OUT_OF_TIME));
        }
        self.depth += 1;
        let result = self.checked(Self::conditional);
        self.depth -= 1;
        if self.errors == before {
            return Ok(result.unwrap_or(unknown(span)));
        }
        result
    }

    fn checked<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let before = self.errors;
        let result = parse(self)?;
        if self.recovering && self.errors > before {
            return Err(Failed);
        }
        Ok(result)
    }

    fn conditional(&mut self) -> Result<Expr<'a>> {
        let condition = self.binary()?;
        if self.eat(Kind::Question).is_none() {
            return Ok(condition);
        }
        let then = self.expression()?;
        if self.eat(Kind::Colon).is_none() {
            let message = self.found("`:`");
            self.report(self.current_span(), message);
            return Ok(then);
        }
        let otherwise = self.expression()?;
        Ok(Expr {
            span: condition.span.to(otherwise.span),
            kind: ExprKind::Conditional(Box::new([condition, then, otherwise])),
        })
    }

    fn binary(&mut self) -> Result<Expr<'a>> {
        let mut inner = Side::new(1, self.checked(Self::unary)?);
        let mut outer: Vec<(Side<'a>, Operator)> = Vec::new();
        while let Some((precedence, operator)) = operator(self.peek().kind) {
            if limit::step() {
                return Err(self.fail(inner.first.span, OUT_OF_TIME));
            }
            while precedence < inner.lowest
                && let Some((side, operator)) = outer.pop()
            {
                inner = side.with(operator, inner);
            }
            self.at += 1;
            let first = self.checked(Self::unary)?;
            let side = std::mem::replace(&mut inner, Side::new(precedence + 1, first));
            outer.push((side, operator));
        }
        while let Some((side, operator)) = outer.pop() {
            inner = side.with(operator, inner);
        }
        Ok(inner.end())
    }

    fn unary(&mut self) -> Result<Expr<'a>> {
        let token = self.peek();
        let operator = match token.kind {
            Kind::Minus => Operator::Negate,
            Kind::Bang => Operator::Not,
            _ => return self.postfix(),
        };
        self.at += 1;
        let multiline = self.multiline.last().copied().unwrap_or(false);
        let operand = self.nested(multiline, Self::unary)?;
        Ok(Expr {
            span: token.span.to(operand.span),
            kind: ExprKind::Unary(operator, Box::new(operand)),
        })
    }

    fn postfix(&mut self) -> Result<Expr<'a>> {
        let base = self.term()?;
        let mut steps = Vec::new();
        let mut splat = None;
        loop {
            let (step, end) = match self.peek().kind {
                Kind::Dot => {
                    self.at += 1;
                    match self.dot_step(splat)? {
                        Some(step) => step,
                        None => continue,
                    }
                }
                Kind::OpenBracket => {
                    self.at += 1;
                    self.nested(true, Self::index_step)?
                }
                _ => break,
            };
            if matches!(step, Step::AttributeSplat) {
                splat = Some(end);
            } else if matches!(step, Step::Index(_) | Step::FullSplat) {
                splat = None;
            }
            steps.push(Link { step, end: end.end });
        }
        let Some(last) = steps.last() else {
            return Ok(base);
        };
        Ok(Expr {
            span: Span::new(base.span.start, last.end),
            kind: ExprKind::Access(Box::new(Access { base, steps })),
        })
    }

    fn dot_step(&mut self, splat: Option<Span>) -> Result<Option<(Step<'a>, Span)>> {
        let token = self.peek();
        let chain = token.kind == Kind::Number && token.span.text(self.source).contains('.');
        let step = match (token.kind, splat) {
            (Kind::Ident, _) => Step::Attribute(self.name(token)),
            (Kind::Star, Some(_)) => {
                return Err(self.fail(token.span, "a splat inside a splat is not allowed"));
            }
            (Kind::Star, None) => Step::AttributeSplat,
            (Kind::Number, _) if !chain => Step::LegacyIndex(self.name(token)),
            (Kind::Number, Some(splat)) => {
                self.report(splat, "write this chain of indexes with brackets");
                self.at += 1;
                return Ok(None);
            }
            (_, Some(splat)) => {
                return Err(self.fail(splat, "expected an attribute name after this splat"));
            }
            (Kind::Number, None) => {
                self.report(
                    token.span,
                    "write a chain of indexes with brackets, such as `[0][1]`",
                );
                self.at += 1;
                return Ok(None);
            }
            _ => {
                let message = self.found("an attribute name");
                _ = self.fail_always(token.span, message);
                return Ok(None);
            }
        };
        self.at += 1;
        Ok(Some((step, token.span)))
    }

    fn index_step(&mut self) -> Result<(Step<'a>, Span)> {
        let star = self.peek().kind == Kind::Star;
        let step = if star {
            self.at += 1;
            Step::FullSplat
        } else {
            let index = self.expression();
            Step::Index(Box::new(self.closed(Kind::CloseBracket, index)?))
        };
        if let Some(close) = self.eat(Kind::CloseBracket) {
            return Ok((step, close.span));
        }
        let close = self.recover(Kind::CloseBracket);
        Err(self.fail(close.span, "expected only one value between the brackets"))
    }

    fn term(&mut self) -> Result<Expr<'a>> {
        let token = self.next();
        let text = token.span.text(self.source);
        let kind = match token.kind {
            Kind::Number => {
                let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, ""));
                if mantissa.matches('.').count() > 1 || exponent.contains('.') {
                    self.report(token.span, "a number has at most one decimal point");
                }
                ExprKind::Number(text)
            }
            Kind::Ident => return self.ident(token),
            Kind::OpenQuote | Kind::OpenHeredoc => return self.template(token),
            Kind::OpenParen => {
                let inner = self.nested(true, Self::paren)?;
                return Ok(Expr {
                    span: token.span.to(inner.1.span),
                    kind: ExprKind::Paren(Box::new(inner.0)),
                });
            }
            Kind::OpenBracket => {
                let tuple = self.nested(true, |parser| parser.tuple(token));
                return self.closed(Kind::CloseBracket, tuple);
            }
            Kind::OpenBrace => {
                let object = self.object(token);
                return self.closed(Kind::CloseBrace, object);
            }
            _ => {
                self.at -= 1;
                if self.recovering {
                    return Ok(unknown(token.span));
                }
                let failed = self.wanted("a value");
                if token.kind == Kind::Dot {
                    return Ok(unknown(token.span));
                }
                return Err(failed);
            }
        };
        Ok(Expr {
            span: token.span,
            kind,
        })
    }

    fn paren(&mut self) -> Result<(Expr<'a>, Token)> {
        let before = self.errors;
        let inner = self.expression();
        self.recovering |= self.errors > before;
        let inner = self.closed(Kind::CloseParen, inner)?;
        self.close_paren("`)`").map(|close| (inner, close))
    }

    fn close_paren(&mut self, wanted: &str) -> Result<Token> {
        self.eat(Kind::CloseParen).ok_or_else(|| {
            let message = self.found(wanted);
            self.fail_always(self.current_span(), message)
        })
    }

    fn ident(&mut self, token: Token) -> Result<Expr<'a>> {
        let mut name = self.name(token);
        while self.peek().kind == Kind::DoubleColon {
            self.at += 1;
            for (kinds, wanted) in [
                ([Kind::Ident, Kind::Ident], "a function name"),
                ([Kind::DoubleColon, Kind::OpenParen], "`(`"),
            ] {
                let part = self.peek();
                if !kinds.contains(&part.kind) {
                    let message = self.found(wanted);
                    let failed = self.fail_always(part.span, message);
                    self.at += if part.kind == Kind::Ident || wanted == "`(`" {
                        1
                    } else {
                        2
                    };
                    _ = self.recover(Kind::CloseParen);
                    return Err(failed);
                }
                if part.kind == Kind::Ident {
                    self.at += 1;
                    name.span = name.span.to(part.span);
                    name.text = name.span.text(self.source);
                }
            }
        }
        if self.peek().kind == Kind::OpenParen {
            self.at += 1;
            let call = self.nested(true, |parser| parser.call(name));
            return self.closed(Kind::CloseParen, call);
        }
        let kind = match name.text {
            "true" => ExprKind::Bool(true),
            "false" => ExprKind::Bool(false),
            "null" => ExprKind::Null,
            text => ExprKind::Variable(text),
        };
        Ok(Expr {
            span: name.span,
            kind,
        })
    }

    fn call(&mut self, name: Name<'a>) -> Result<Expr<'a>> {
        let mut arguments = Vec::new();
        let mut expanded = false;
        let close = loop {
            if let Some(close) = self.eat(Kind::CloseParen) {
                break close;
            }
            if self.recovering && self.current().kind == Kind::End {
                return Err(self.fail_always(name.span, "this function call is never closed"));
            }
            arguments.push(self.expression()?);
            if let Some(ellipsis) = self.eat(Kind::Ellipsis) {
                expanded = true;
                if let Some(close) = self.eat(Kind::CloseParen) {
                    break close;
                }
                return Err(self.fail(ellipsis.span, "expected `)` after `...`"));
            }
            if self.eat(Kind::Comma).is_none() {
                if self.peek().kind == Kind::End {
                    return Err(self.fail_always(name.span, "this function call is never closed"));
                }
                break self.close_paren("`,` or `)`")?;
            }
        };
        Ok(Expr {
            span: name.span.to(close.span),
            kind: ExprKind::Call(Call {
                name,
                arguments,
                expanded,
            }),
        })
    }

    fn tuple(&mut self, open: Token) -> Result<Expr<'a>> {
        if self.at_keyword("for") {
            return self.for_expression(open, false);
        }
        let mut items = Vec::new();
        let close = loop {
            if let Some(close) = self.eat(Kind::CloseBracket) {
                break close;
            }
            items.push(self.expression()?);
            if self.eat(Kind::Comma).is_none() {
                let close = self.eat(Kind::CloseBracket);
                break close.ok_or_else(|| self.unclosed(open.span, "`,` or `]`"))?;
            }
        };
        Ok(Expr {
            span: open.span.to(close.span),
            kind: ExprKind::Tuple(items),
        })
    }

    fn object(&mut self, open: Token) -> Result<Expr<'a>> {
        let is_for = self.nested(true, |parser| {
            let start = parser.at;
            let found = parser.at_keyword("for");
            parser.at = start;
            Ok(found)
        })?;
        if is_for {
            return self.nested(true, |parser| parser.for_expression(open, true));
        }
        self.nested(false, |parser| parser.object_items(open))
    }

    fn object_items(&mut self, open: Token) -> Result<Expr<'a>> {
        let mut items = Vec::new();
        let close = loop {
            self.skip_newlines();
            if let Some(close) = self.eat(Kind::CloseBrace) {
                break close;
            }
            let key = self.expression()?;
            if !matches!(self.peek().kind, Kind::Assign | Kind::Colon) {
                return Err(self.unclosed(open.span, "`=` or `:`"));
            }
            self.at += 1;
            let value = self.expression()?;
            items.push((key, value));
            match self.peek().kind {
                Kind::Comma | Kind::Newline => self.at += 1,
                Kind::CloseBrace => {}
                _ => return Err(self.unclosed(open.span, "`,`, `}` or a new line")),
            }
        };
        Ok(Expr {
            span: open.span.to(close.span),
            kind: ExprKind::Object(items),
        })
    }

    fn for_names(&mut self) -> Result<(Option<Name<'a>>, Name<'a>)> {
        let first = self.expect(Kind::Ident, "a variable name")?;
        let mut names = (None, self.name(first));
        if self.eat(Kind::Comma).is_some() {
            let second = self.expect(Kind::Ident, "a variable name")?;
            names = (Some(names.1), self.name(second));
        }
        if self.keyword("in") {
            Ok(names)
        } else {
            Err(self.wanted("`in`"))
        }
    }

    fn for_expression(&mut self, open: Token, object: bool) -> Result<Expr<'a>> {
        _ = self.keyword("for");
        let (key_name, value_name) = self.for_names()?;
        let collection = self.expression()?;
        _ = self.expect(Kind::Colon, "`:`")?;
        let mut key = None;
        let mut value = self.expression()?;
        let arrow = self.eat(Kind::Arrow).is_some();
        if arrow != object {
            self.report(
                value.span,
                if object {
                    "a `for` in braces needs `key => value`"
                } else {
                    "a `for` in brackets has no key"
                },
            );
        }
        if arrow {
            key = Some(value);
            value = self.expression()?;
        }
        let grouped = self.eat(Kind::Ellipsis);
        if let Some(ellipsis) = grouped
            && !object
        {
            self.report(ellipsis.span, "a `for` in brackets has no grouping");
        }
        let condition = if self.keyword("if") {
            Some(self.expression()?)
        } else {
            None
        };
        let close = if object {
            self.expect(Kind::CloseBrace, "`if` or `}`")?
        } else {
            self.expect(Kind::CloseBracket, "`if` or `]`")?
        };
        Ok(Expr {
            span: open.span.to(close.span),
            kind: ExprKind::For(Box::new(For {
                object,
                key_name,
                value_name,
                collection,
                key,
                value,
                grouped: grouped.is_some(),
                condition,
            })),
        })
    }

    fn template(&mut self, open: Token) -> Result<Expr<'a>> {
        let heredoc = open.kind == Kind::OpenHeredoc;
        let parts = self.whole_parts(!heredoc);
        let close = self.current();
        if !matches!(close.kind, Kind::End | Kind::Invalid) {
            self.at += 1;
        } else if !self.recovering {
            return Err(self.wanted("the end of the string"));
        }
        Ok(Expr {
            span: open.span.to(close.span),
            kind: ExprKind::Template(Template { heredoc, parts }),
        })
    }

    fn whole_parts(&mut self, quoted: bool) -> Vec<Part<'a>> {
        let start = self.current().span;
        let mut whole = Vec::new();
        loop {
            let (parts, stop) = self.parts(start, quoted);
            whole.extend(parts);
            let Some(stop) = stop else {
                return whole;
            };
            let word = stop.word.text;
            self.report(stop.span, format!("this `{word}` closes nothing"));
        }
    }

    fn parts(&mut self, start: Span, quoted: bool) -> (Vec<Part<'a>>, Option<Stop<'a>>) {
        let mut parts = Vec::new();
        loop {
            let token = self.current();
            match token.kind {
                Kind::Literal => {
                    self.at += 1;
                    if quoted {
                        self.check_escapes(token.span);
                    }
                    parts.push(Part::Literal(self.name(token)));
                }
                Kind::Interpolation => {
                    self.at += 1;
                    let value = self.nested(true, |parser| parser.interpolation(start));
                    if let Ok(value) = self.closed(Kind::TemplateEnd, value) {
                        parts.push(Part::Interpolation(value));
                    }
                }
                Kind::Directive => {
                    self.at += 1;
                    let part =
                        self.nested(true, |parser| parser.directive(token.span, start, quoted));
                    match self.closed(Kind::TemplateEnd, part) {
                        Ok(Ok(part)) => parts.push(part),
                        Ok(Err(stop)) => return (parts, Some(stop)),
                        Err(Failed) => {}
                    }
                }
                _ => return (parts, None),
            }
        }
    }

    fn interpolation(&mut self, start: Span) -> Result<Expr<'a>> {
        let value = self.expression()?;
        if matches!(self.peek().kind, Kind::End | Kind::OpenQuote) {
            return Err(self.fail(start, "this string has an interpolation without `}`"));
        }
        _ = self.expect(Kind::TemplateEnd, "`}`")?;
        Ok(value)
    }

    fn header(&mut self) -> Option<Expr<'a>> {
        let value = self.expression();
        let ended = value.is_ok().then(|| self.end_directive());
        if ended.is_none() {
            _ = self.recover(Kind::TemplateEnd);
        }
        value.ok()
    }

    fn end_directive(&mut self) {
        let end = self.expect(Kind::TemplateEnd, "`}`");
        _ = self.closed(Kind::TemplateEnd, end);
    }

    fn directive(
        &mut self,
        open: Span,
        start: Span,
        quoted: bool,
    ) -> Result<std::result::Result<Part<'a>, Stop<'a>>> {
        let token = self.expect(Kind::Ident, "`if` or `for`")?;
        let word = self.name(token);
        match word.text {
            "if" => {
                let condition = self.header();
                let (then, stop) = self.parts(start, quoted);
                let mut otherwise = Vec::new();
                if stop.as_ref().is_some_and(|stop| stop.word.text == "else") {
                    let (parts, stop) = self.parts(start, quoted);
                    otherwise = parts;
                    self.closing(stop, "endif");
                } else {
                    self.closing(stop, "endif");
                }
                Ok(Ok(Part::If {
                    condition: condition.unwrap_or(unknown(open)),
                    then,
                    otherwise,
                }))
            }
            "for" => {
                let (key, value) = self.for_names()?;
                let collection = self.header();
                let (body, stop) = self.parts(start, quoted);
                self.closing(stop, "endfor");
                Ok(Ok(Part::For {
                    key,
                    value,
                    collection: collection.unwrap_or(unknown(open)),
                    body,
                }))
            }
            "else" | "endif" | "endfor" => {
                self.end_directive();
                Ok(Err(Stop { word, span: open }))
            }
            _ => Err(self.fail(word.span, "expected `if` or `for`")),
        }
    }

    fn closing(&mut self, stop: Option<Stop<'a>>, wanted: &str) {
        match stop {
            Some(stop) if stop.word.text == wanted => {}
            Some(stop) => self.report(stop.span, format!("expected `{wanted}`")),
            None => {
                let message = self.found(&format!("`%{{ {wanted} }}`"));
                self.report(self.current_span(), message);
            }
        }
    }
}

const fn unknown(span: Span) -> Expr<'static> {
    Expr {
        span,
        kind: ExprKind::Null,
    }
}
