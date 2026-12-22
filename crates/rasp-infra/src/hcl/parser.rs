use std::collections::HashSet;

use super::ast::{
    Attribute, Block, Body, Call, Expr, ExprKind, For, Item, Label, Name, Operator, Part, Step,
    Template,
};
use super::lexer::{Kind, Token};
use crate::Error;
use crate::text::{Span, error};

const MAX_DEPTH: usize = 128;
const MAX_OPERATORS: usize = 1000;

type Result<T> = std::result::Result<T, Error>;

struct Parser<'a, 't> {
    source: &'a str,
    tokens: &'t [Token],
    at: usize,
    multiline: Vec<bool>,
    depth: usize,
}

pub fn parse<'a>(source: &'a str, tokens: &[Token]) -> Result<Body<'a>> {
    Parser::new(source, tokens).body(Kind::End)
}

pub fn parse_template<'a>(source: &'a str, tokens: &[Token]) -> Result<Vec<Part<'a>>> {
    let mut parser = Parser::new(source, tokens);
    let (parts, stop) = parser.parts()?;
    if stop.is_some() || parser.current().kind != Kind::End {
        return Err(parser.wanted("the end of the string"));
    }
    Ok(parts)
}

pub fn parse_expression<'a>(source: &'a str, tokens: &[Token]) -> Result<Expr<'a>> {
    let mut parser = Parser::new(source, tokens);
    let value = parser.expression()?;
    _ = parser.expect(Kind::End, "the end of the value")?;
    Ok(value)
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

    fn wanted(&self, wanted: &str) -> Error {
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
        self.error(token.span, format!("expected {wanted}, found {found}"))
    }

    fn error(&self, span: Span, message: impl Into<String>) -> Error {
        error(self.source, span.start, message)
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
            return Err(self.error(token.span, "the code is nested too deeply"));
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

    fn body(&mut self, end: Kind) -> Result<Body<'a>> {
        let mut items = Vec::new();
        let mut names = HashSet::new();
        loop {
            self.skip_newlines();
            if let Some(token) = self.eat(end) {
                self.at -= 1;
                return Ok(Body {
                    items,
                    end: token.span.start,
                });
            }
            let item = self.item(&mut names)?;
            items.push(item);
            if !matches!(self.peek().kind, Kind::Newline | Kind::End) {
                return Err(self.wanted("a new line"));
            }
        }
    }

    fn item(&mut self, names: &mut HashSet<&'a str>) -> Result<Item<'a>> {
        let token = self.expect(Kind::Ident, "an argument or a block")?;
        let name = self.name(token);
        match self.peek().kind {
            Kind::Assign => self.attribute(name, names).map(Item::Attribute),
            Kind::OpenBrace | Kind::Ident | Kind::OpenQuote => self.block(name).map(Item::Block),
            _ => Err(self.wanted("`=` or `{`")),
        }
    }

    fn attribute(&mut self, name: Name<'a>, names: &mut HashSet<&'a str>) -> Result<Attribute<'a>> {
        _ = self.expect(Kind::Assign, "`=`")?;
        if !names.insert(name.text) {
            return Err(self.error(
                name.span,
                format!("the argument `{}` is set more than once", name.text),
            ));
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
                let literal = self.current();
                let mut text = "";
                if literal.kind == Kind::Literal {
                    self.at += 1;
                    text = literal.span.text(self.source);
                }
                let close = self.current();
                if close.kind != Kind::CloseQuote {
                    return Err(self.error(close.span, "a block label must be a plain string"));
                }
                self.at += 1;
                Ok(Some(Label {
                    text,
                    span: token.span.to(close.span),
                    quoted: true,
                }))
            }
            _ => Ok(None),
        }
    }

    fn block(&mut self, name: Name<'a>) -> Result<Block<'a>> {
        let mut labels = Vec::new();
        while let Some(label) = self.label()? {
            labels.push(label);
        }
        let open = self.expect(Kind::OpenBrace, "`{`")?.span;
        let body = self.nested(false, Self::block_body)?;
        let close = self.expect(Kind::CloseBrace, "`}`")?.span;
        Ok(Block {
            name,
            labels,
            open,
            body,
            close,
        })
    }

    fn block_body(&mut self) -> Result<Body<'a>> {
        let first = self.peek();
        if matches!(first.kind, Kind::Newline | Kind::CloseBrace) {
            return self.body(Kind::CloseBrace);
        }
        let token = self.expect(Kind::Ident, "an argument, `}` or a new line")?;
        let name = self.name(token);
        if self.peek().kind != Kind::Assign {
            return Err(self.wanted("`=`, because a block on one line holds one argument"));
        }
        let attribute = self.attribute(name, &mut HashSet::new())?;
        let close = self.peek();
        if close.kind != Kind::CloseBrace {
            return Err(self.wanted("`}` on the same line"));
        }
        Ok(Body {
            items: vec![Item::Attribute(attribute)],
            end: close.span.start,
        })
    }

    fn expression(&mut self) -> Result<Expr<'a>> {
        if self.depth >= MAX_DEPTH {
            let token = self.current();
            return Err(self.error(token.span, "the code is nested too deeply"));
        }
        self.depth += 1;
        let result = self.conditional();
        self.depth -= 1;
        result
    }

    fn conditional(&mut self) -> Result<Expr<'a>> {
        let condition = self.binary(1)?;
        if self.eat(Kind::Question).is_none() {
            return Ok(condition);
        }
        let then = self.expression()?;
        _ = self.expect(Kind::Colon, "`:`")?;
        let otherwise = self.expression()?;
        Ok(Expr {
            span: condition.span.to(otherwise.span),
            kind: ExprKind::Conditional(Box::new([condition, then, otherwise])),
        })
    }

    fn binary(&mut self, lowest: u8) -> Result<Expr<'a>> {
        let mut left = self.unary()?;
        let mut operators = 0;
        while let Some((precedence, operator)) = operator(self.peek().kind) {
            if precedence < lowest {
                break;
            }
            operators += 1;
            if operators > MAX_OPERATORS {
                return Err(self.error(left.span, "this expression has too many operators"));
            }
            self.at += 1;
            let right = self.binary(precedence + 1)?;
            left = Expr {
                span: left.span.to(right.span),
                kind: ExprKind::Binary(operator, Box::new([left, right])),
            };
        }
        Ok(left)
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
        let mut base = self.term()?;
        let mut steps = 0;
        let mut splat = false;
        loop {
            let (step, end) = match self.peek().kind {
                Kind::Dot => {
                    self.at += 1;
                    self.dot_step()?
                }
                Kind::OpenBracket => {
                    self.at += 1;
                    self.nested(true, Self::index_step)?
                }
                _ => return Ok(base),
            };
            if matches!(step, Step::AttributeSplat) {
                if splat {
                    return Err(self.error(end, "a splat inside a splat is not allowed"));
                }
                splat = true;
            } else if matches!(step, Step::Index(_) | Step::FullSplat) {
                splat = false;
            }
            steps += 1;
            if steps > MAX_DEPTH {
                return Err(self.error(base.span, "the code is nested too deeply"));
            }
            base = Expr {
                span: base.span.to(end),
                kind: ExprKind::Access(Box::new(base), step),
            };
        }
    }

    fn dot_step(&mut self) -> Result<(Step<'a>, Span)> {
        let token = self.peek();
        let step = match token.kind {
            Kind::Ident => Step::Attribute(self.name(token)),
            Kind::Star => Step::AttributeSplat,
            Kind::Number => {
                let text = token.span.text(self.source);
                if !text.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(self.error(
                        token.span,
                        "write a chain of indexes with brackets, such as `[0][1]`",
                    ));
                }
                Step::LegacyIndex(self.name(token))
            }
            _ => return Err(self.wanted("an attribute name")),
        };
        self.at += 1;
        Ok((step, token.span))
    }

    fn index_step(&mut self) -> Result<(Step<'a>, Span)> {
        let star = self.peek().kind == Kind::Star;
        let step = if star {
            self.at += 1;
            Step::FullSplat
        } else {
            Step::Index(Box::new(self.expression()?))
        };
        let close = self.expect(Kind::CloseBracket, "`]`")?;
        Ok((step, close.span))
    }

    fn term(&mut self) -> Result<Expr<'a>> {
        let token = self.next();
        let text = token.span.text(self.source);
        let kind = match token.kind {
            Kind::Number => ExprKind::Number(text),
            Kind::Ident => return self.ident(token),
            Kind::OpenQuote | Kind::OpenHeredoc => return self.template(token),
            Kind::OpenParen => {
                let inner = self.nested(true, |parser| {
                    let inner = parser.expression()?;
                    let close = parser.expect(Kind::CloseParen, "`)`")?;
                    Ok((inner, close))
                })?;
                return Ok(Expr {
                    span: token.span.to(inner.1.span),
                    kind: ExprKind::Paren(Box::new(inner.0)),
                });
            }
            Kind::OpenBracket => return self.nested(true, |parser| parser.tuple(token)),
            Kind::OpenBrace => return self.object(token),
            _ => {
                self.at -= 1;
                return Err(self.wanted("a value"));
            }
        };
        Ok(Expr {
            span: token.span,
            kind,
        })
    }

    fn ident(&mut self, token: Token) -> Result<Expr<'a>> {
        let mut name = self.name(token);
        while self.peek().kind == Kind::DoubleColon {
            self.at += 1;
            let part = self.expect(Kind::Ident, "a function name")?;
            name.span = name.span.to(part.span);
            name.text = name.span.text(self.source);
            if !matches!(self.peek().kind, Kind::DoubleColon | Kind::OpenParen) {
                return Err(self.wanted("`(`"));
            }
        }
        if self.peek().kind == Kind::OpenParen {
            self.at += 1;
            return self.nested(true, |parser| parser.call(name));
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
            arguments.push(self.expression()?);
            if self.eat(Kind::Ellipsis).is_some() {
                expanded = true;
                break self.expect(Kind::CloseParen, "`)`")?;
            }
            if self.eat(Kind::Comma).is_none() {
                break self.expect(Kind::CloseParen, "`,` or `)`")?;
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
                break self.expect(Kind::CloseBracket, "`,` or `]`")?;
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
                return Err(self.wanted("`=` or `:`"));
            }
            self.at += 1;
            let value = self.expression()?;
            items.push((key, value));
            match self.peek().kind {
                Kind::Comma | Kind::Newline => self.at += 1,
                Kind::CloseBrace => {}
                _ => return Err(self.wanted("`,`, `}` or a new line")),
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
        if object {
            _ = self.expect(Kind::Arrow, "`=>`")?;
            key = Some(value);
            value = self.expression()?;
        }
        let grouped = object && self.eat(Kind::Ellipsis).is_some();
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
                grouped,
                condition,
            })),
        })
    }

    fn template(&mut self, open: Token) -> Result<Expr<'a>> {
        let heredoc = open.kind == Kind::OpenHeredoc;
        let end = if heredoc {
            Kind::CloseHeredoc
        } else {
            Kind::CloseQuote
        };
        let (parts, stop) = self.parts()?;
        if stop.is_some() || self.current().kind != end {
            return Err(self.wanted("the end of the string"));
        }
        let close = self.current();
        self.at += 1;
        Ok(Expr {
            span: open.span.to(close.span),
            kind: ExprKind::Template(Template { heredoc, parts }),
        })
    }

    fn parts(&mut self) -> Result<(Vec<Part<'a>>, Option<Name<'a>>)> {
        let mut parts = Vec::new();
        loop {
            let token = self.current();
            match token.kind {
                Kind::Literal => {
                    self.at += 1;
                    parts.push(Part::Literal(self.name(token)));
                }
                Kind::Interpolation => {
                    self.at += 1;
                    let value = self.nested(true, |parser| {
                        let value = parser.expression()?;
                        _ = parser.expect(Kind::TemplateEnd, "`}`")?;
                        Ok(value)
                    })?;
                    parts.push(Part::Interpolation(value));
                }
                Kind::Directive => {
                    self.at += 1;
                    let part = self.nested(true, Self::directive)?;
                    match part {
                        Ok(part) => parts.push(part),
                        Err(word) => return Ok((parts, Some(word))),
                    }
                }
                _ => return Ok((parts, None)),
            }
        }
    }

    fn directive(&mut self) -> Result<std::result::Result<Part<'a>, Name<'a>>> {
        let token = self.expect(Kind::Ident, "`if` or `for`")?;
        let word = self.name(token);
        match word.text {
            "if" => {
                let condition = self.expression()?;
                _ = self.expect(Kind::TemplateEnd, "`}`")?;
                let (then, stop) = self.parts()?;
                let mut otherwise = Vec::new();
                let mut stop = self.stop(stop, "endif")?;
                if stop.text == "else" {
                    let (parts, next) = self.parts()?;
                    otherwise = parts;
                    stop = self.stop(next, "endif")?;
                }
                self.closing(stop, "endif")?;
                Ok(Ok(Part::If {
                    condition,
                    then,
                    otherwise,
                }))
            }
            "for" => {
                let (key, value) = self.for_names()?;
                let collection = self.expression()?;
                _ = self.expect(Kind::TemplateEnd, "`}`")?;
                let (body, stop) = self.parts()?;
                let stop = self.stop(stop, "endfor")?;
                self.closing(stop, "endfor")?;
                Ok(Ok(Part::For {
                    key,
                    value,
                    collection,
                    body,
                }))
            }
            "else" | "endif" | "endfor" => {
                _ = self.expect(Kind::TemplateEnd, "`}`")?;
                Ok(Err(word))
            }
            _ => Err(self.error(word.span, "expected `if` or `for`")),
        }
    }

    fn stop(&self, stop: Option<Name<'a>>, wanted: &str) -> Result<Name<'a>> {
        stop.ok_or_else(|| self.wanted(&format!("`%{{ {wanted} }}`")))
    }

    fn closing(&self, stop: Name<'a>, wanted: &str) -> Result<()> {
        if stop.text == wanted {
            Ok(())
        } else {
            Err(self.error(stop.span, format!("expected `{wanted}`")))
        }
    }
}
