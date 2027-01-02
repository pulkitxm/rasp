use std::borrow::Cow;

use crate::HandlebarsError;
use crate::lexer::{Lexeme, Lexer, Token};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Strip {
    pub(crate) open: bool,
    pub(crate) close: bool,
}

impl Strip {
    pub(crate) const fn any(self) -> bool {
        self.open || self.close
    }

    fn of(open: &str, close: &str) -> Self {
        Self {
            open: open.as_bytes().get(2) == Some(&b'~'),
            close: close.len() >= 3 && close.as_bytes().get(close.len() - 3) == Some(&b'~'),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Path<'a> {
    pub(crate) parts: Vec<Cow<'a, str>>,
    pub(crate) original: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Expression<'a> {
    Path(Path<'a>),
    Call(Box<Call<'a>>),
    String(Cow<'a, str>),
    Number(String),
    Boolean(bool),
    Undefined,
    Null,
}

impl Expression<'_> {
    pub(crate) const fn is_literal(&self) -> bool {
        !matches!(self, Self::Path(_) | Self::Call(_))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Call<'a> {
    pub(crate) path: Expression<'a>,
    pub(crate) params: Vec<Expression<'a>>,
    pub(crate) hash: Vec<(&'a str, Expression<'a>)>,
}

#[derive(Debug)]
pub(crate) struct Mustache<'a> {
    pub(crate) call: Call<'a>,
    pub(crate) trusting: bool,
    pub(crate) strip: Strip,
}

#[derive(Debug)]
pub(crate) struct Program<'a> {
    pub(crate) body: Vec<Statement<'a>>,
    pub(crate) block_params: Vec<&'a str>,
}

#[derive(Debug)]
pub(crate) struct Block<'a> {
    pub(crate) call: Call<'a>,
    pub(crate) program: Program<'a>,
    pub(crate) inverse: Option<Program<'a>>,
    pub(crate) open_strip: Strip,
    pub(crate) inverse_strip: Strip,
    pub(crate) close_strip: Strip,
}

#[derive(Debug)]
pub(crate) enum StatementKind<'a> {
    Content(&'a str),
    Comment { value: &'a str, strip: Strip },
    Mustache(Mustache<'a>),
    Block(Box<Block<'a>>),
}

#[derive(Debug)]
pub(crate) struct Statement<'a> {
    pub(crate) kind: StatementKind<'a>,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

struct Opened<'a> {
    call: Call<'a>,
    block_params: Vec<&'a str>,
    strip: Strip,
}

struct Closed<'a> {
    inverse: Option<(Program<'a>, Strip)>,
    strip: Strip,
    end: usize,
}

type Parsed<T> = Result<T, HandlebarsError>;

struct Parser<'a> {
    lexer: Lexer<'a>,
    next: Lexeme<'a>,
    after: Option<Lexeme<'a>>,
    depth: usize,
    max_depth: usize,
}

pub(crate) fn parse(source: &str, max_depth: usize) -> Parsed<Vec<Statement<'_>>> {
    let mut lexer = Lexer::new(source);
    let next = lexer.next()?;
    let mut parser = Parser {
        lexer,
        next,
        after: None,
        depth: 0,
        max_depth,
    };
    let body = parser.statements()?;
    if parser.next.token != Token::End {
        return parser.unexpected();
    }
    Ok(body)
}

fn without_brackets(token: &str) -> Option<&str> {
    let breaks = |c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    let inner = token.strip_prefix('[')?.strip_suffix(']')?;
    (!inner.contains(breaks)).then_some(inner)
}

fn unescaped(part: &str) -> Cow<'_, str> {
    if !part.contains('\\') {
        return Cow::Borrowed(part);
    }
    let mut out = String::with_capacity(part.len());
    let mut rest = part.chars().peekable();
    while let Some(c) = rest.next() {
        let escaped = if c == '\\' {
            rest.next_if(|c| matches!(c, '\\' | ']'))
        } else {
            None
        };
        out.push(escaped.unwrap_or(c));
    }
    Cow::Owned(out)
}

fn comment_value(text: &str) -> &str {
    let value = text.strip_prefix("{{").unwrap_or(text);
    let value = value.strip_prefix('~').unwrap_or(value);
    let value = value.strip_prefix('!').unwrap_or(value);
    let dash = |value| -> &str { str::strip_prefix(value, '-').unwrap_or(value) };
    let value = dash(dash(value));
    let value = value.strip_suffix("}}").unwrap_or(value);
    let value = value.strip_suffix('~').unwrap_or(value);
    let dash = |value| -> &str { str::strip_suffix(value, '-').unwrap_or(value) };
    dash(dash(value))
}

impl<'a> Parser<'a> {
    fn advance(&mut self) -> Parsed<Lexeme<'a>> {
        let next = match self.after.take() {
            Some(after) => after,
            None => self.lexer.next()?,
        };
        Ok(std::mem::replace(&mut self.next, next))
    }

    fn after(&mut self) -> Parsed<Token> {
        if let Some(after) = &self.after {
            return Ok(after.token);
        }
        let after = self.lexer.next()?;
        self.after = Some(after);
        Ok(after.token)
    }

    fn fail<T>(&self, message: impl Into<String>) -> Parsed<T> {
        Err(HandlebarsError::new(message, self.next.start))
    }

    fn unexpected<T>(&self) -> Parsed<T> {
        if self.next.token == Token::End {
            return self.fail("Unexpected end of the file");
        }
        let shown: String = self.next.text.chars().take(20).collect();
        self.fail(format!("Unexpected `{shown}`"))
    }

    fn expect(&mut self, token: Token) -> Parsed<Lexeme<'a>> {
        if self.next.token == token {
            self.advance()
        } else {
            self.unexpected()
        }
    }

    fn deeper<T>(&mut self, work: impl FnOnce(&mut Self) -> Parsed<T>) -> Parsed<T> {
        if self.depth >= self.max_depth {
            return Err(HandlebarsError::too_deep(self.next.start));
        }
        self.depth += 1;
        let result = work(self);
        self.depth -= 1;
        result
    }

    fn statements(&mut self) -> Parsed<Vec<Statement<'a>>> {
        let mut body = Vec::new();
        while let Some(statement) = self.statement()? {
            body.push(statement);
        }
        Ok(body)
    }

    fn program(&mut self) -> Parsed<Program<'a>> {
        Ok(Program {
            body: self.statements()?,
            block_params: Vec::new(),
        })
    }

    fn statement(&mut self) -> Parsed<Option<Statement<'a>>> {
        let start = self.next.start;
        let (kind, end) = match self.next.token {
            Token::Content => {
                let content = self.advance()?;
                (StatementKind::Content(content.text), content.end)
            }
            Token::Comment => {
                let comment = self.advance()?;
                let kind = StatementKind::Comment {
                    value: comment_value(comment.text),
                    strip: Strip::of(comment.text, comment.text),
                };
                (kind, comment.end)
            }
            Token::Open | Token::OpenUnescaped => {
                let (mustache, end) = self.mustache()?;
                (StatementKind::Mustache(mustache), end)
            }
            Token::OpenBlock | Token::OpenInverse => {
                let (block, end) = self.deeper(Self::block)?;
                (StatementKind::Block(Box::new(block)), end)
            }
            Token::OpenRawBlock => {
                return self.fail("Raw blocks (`{{{{raw}}}}`) are not supported");
            }
            Token::OpenPartial => return self.fail("Handlebars partials are not supported"),
            Token::OpenPartialBlock => {
                return self.fail("Handlebars partial blocks are not supported");
            }
            _ => return Ok(None),
        };
        Ok(Some(Statement { kind, start, end }))
    }

    fn mustache(&mut self) -> Parsed<(Mustache<'a>, usize)> {
        let open = self.advance()?;
        if open.text.ends_with('*') {
            return Err(HandlebarsError::new(
                "Handlebars decorators are not supported",
                open.start,
            ));
        }
        let (close, trusting) = if open.token == Token::OpenUnescaped {
            (Token::CloseUnescaped, true)
        } else {
            (Token::Close, open.text.ends_with('&'))
        };
        let call = self.call(true)?;
        if call.path.is_literal() && !(call.params.is_empty() && call.hash.is_empty()) {
            return Err(HandlebarsError::new(
                "A literal cannot be called with arguments",
                open.start,
            ));
        }
        let close = self.expect(close)?;
        let mustache = Mustache {
            call,
            trusting,
            strip: Strip::of(open.text, close.text),
        };
        Ok((mustache, close.end))
    }

    fn call(&mut self, may_be_literal: bool) -> Parsed<Call<'a>> {
        if self.next.token == Token::Id && self.after()? == Token::Equals {
            return self.fail("Hash literals are not supported");
        }
        let start = self.next.start;
        let Some(path) = self.expression()? else {
            return self.unexpected();
        };
        if !may_be_literal && path.is_literal() {
            return Err(HandlebarsError::new("A literal cannot be called", start));
        }
        let mut params = Vec::new();
        let mut hash = Vec::new();
        loop {
            if self.next.token == Token::Id && self.after()? == Token::Equals {
                break;
            }
            let Some(param) = self.expression()? else {
                return Ok(Call { path, params, hash });
            };
            params.push(param);
        }
        while self.next.token == Token::Id {
            let key = self.advance()?;
            _ = self.expect(Token::Equals)?;
            let Some(value) = self.expression()? else {
                return self.unexpected();
            };
            hash.push((without_brackets(key.text).unwrap_or(key.text), value));
        }
        Ok(Call { path, params, hash })
    }

    fn expression(&mut self) -> Parsed<Option<Expression<'a>>> {
        let simple = match self.next.token {
            Token::Id | Token::Data => return self.path().map(Expression::Path).map(Some),
            Token::OpenSexpr => return self.deeper(Self::sub_expression).map(Some),
            Token::String => Expression::String(string_value(self.next.text)),
            Token::Number => Expression::Number(crate::text::number(self.next.text)),
            Token::Boolean => Expression::Boolean(self.next.text == "true"),
            Token::Undefined => Expression::Undefined,
            Token::Null => Expression::Null,
            _ => return Ok(None),
        };
        _ = self.advance()?;
        Ok(Some(simple))
    }

    fn sub_expression(&mut self) -> Parsed<Expression<'a>> {
        _ = self.expect(Token::OpenSexpr)?;
        let call = self.call(false)?;
        _ = self.expect(Token::CloseSexpr)?;
        if matches!(self.next.token, Token::Separator | Token::PrivateSeparator) {
            return self.fail("A path cannot start with a sub-expression");
        }
        Ok(Expression::Call(Box::new(call)))
    }

    fn path(&mut self) -> Parsed<Path<'a>> {
        let start = self.next.start;
        let fail = |message: &str| Err(HandlebarsError::new(message, start));
        let is_data = self.next.token == Token::Data;
        let mut original = String::new();
        if is_data {
            _ = self.advance()?;
            original.push('@');
        }
        let mut parts: Vec<Cow<'a, str>> = Vec::new();
        let mut drops_a_part = false;
        let mut has_slash = false;
        let mut is_first = true;
        loop {
            let token = self.expect(Token::Id)?.text;
            let literal = without_brackets(token).map(unescaped);
            let is_literal = literal.is_some();
            let part = literal.unwrap_or(Cow::Borrowed(token));
            original.push_str(&part);
            if !is_literal && matches!(part.as_ref(), "." | ".." | "this") {
                if !parts.is_empty() {
                    return fail("Invalid path");
                }
                if part.starts_with('.') {
                    return fail("Paths that start with `.` or `..` are not supported");
                }
                drops_a_part |= is_data || !is_first;
            } else {
                parts.push(part);
            }
            is_first = false;
            match self.next.token {
                Token::Separator => {
                    let separator = self.advance()?.text;
                    has_slash |= separator == "/";
                    original.push_str(separator);
                }
                Token::PrivateSeparator => return fail("Private paths are not supported"),
                _ => break,
            }
        }
        let starts_with_this = original == "this" || original.starts_with("this.");
        if original.contains('/') || has_slash {
            if !has_slash {
                return fail("A name with `/` in brackets is not supported");
            }
            if original.contains('.') {
                return fail("Mixing `.` and `/` in paths is not supported");
            }
            if original.starts_with("this/") {
                return fail("A path cannot start with `this/`");
            }
            let sign = if is_data { "@" } else { "" };
            parts = vec![Cow::Owned(format!("{sign}{}", parts.join("/")))];
        } else if starts_with_this && !is_data {
            parts.insert(0, Cow::Borrowed("this"));
        } else if is_data && let Some(head) = parts.first_mut() {
            *head = Cow::Owned(format!("@{head}"));
        }
        if parts.is_empty() || drops_a_part {
            return fail("Invalid path");
        }
        let original = parts.join(".");
        Ok(Path { parts, original })
    }

    fn block_params(&mut self) -> Parsed<Vec<&'a str>> {
        let mut names = Vec::new();
        if self.next.token != Token::OpenBlockParams {
            return Ok(names);
        }
        _ = self.advance()?;
        while self.next.token == Token::Id {
            if self.next.text.starts_with('[') {
                return self.unexpected();
            }
            names.push(self.advance()?.text);
        }
        if names.is_empty() {
            return self.unexpected();
        }
        _ = self.expect(Token::CloseBlockParams)?;
        Ok(names)
    }

    fn opened(&mut self) -> Parsed<Opened<'a>> {
        let open = self.advance()?;
        if open.text.ends_with('*') {
            return Err(HandlebarsError::new(
                "Handlebars decorator blocks are not supported",
                open.start,
            ));
        }
        if self.next.token == Token::OpenSexpr {
            return self.unexpected();
        }
        let call = self.call(false)?;
        let block_params = self.block_params()?;
        let close = self.expect(Token::Close)?;
        Ok(Opened {
            call,
            block_params,
            strip: Strip::of(open.text, close.text),
        })
    }

    fn block(&mut self) -> Parsed<(Block<'a>, usize)> {
        let start = self.next.start;
        let is_inverted = self.next.token == Token::OpenInverse;
        let opened = self.opened()?;
        let mut program = self.program()?;
        program.block_params = opened.block_params;
        let closed = self.closed(&opened.call, is_inverted)?;
        let (mut inverse, inverse_strip) = closed.inverse.unzip();
        let inverse_strip = inverse_strip.unwrap_or_default();
        if is_inverted {
            let Some(other) = inverse.take() else {
                return Err(HandlebarsError::new(
                    "Inverse sections (`{{^foo}}...{{/foo}}`) are not supported",
                    start,
                ));
            };
            if opened.strip.any() || inverse_strip.any() || closed.strip.any() {
                return Err(HandlebarsError::new(
                    "An inverse section with `~` cannot be turned around",
                    start,
                ));
            }
            if !program.block_params.is_empty() {
                return Err(HandlebarsError::new(
                    "An inverse section cannot have block parameters",
                    start,
                ));
            }
            inverse = Some(std::mem::replace(&mut program, other));
        }
        let block = Block {
            call: opened.call,
            program,
            inverse,
            open_strip: opened.strip,
            inverse_strip,
            close_strip: closed.strip,
        };
        Ok((block, closed.end))
    }

    fn closed(&mut self, call: &Call<'a>, is_inverted: bool) -> Parsed<Closed<'a>> {
        let mut inverse = None;
        if self.next.token == Token::OpenInverseChain && !is_inverted {
            let (program, strip, closed) = self.deeper(|parser| parser.chained(call))?;
            return Ok(Closed {
                inverse: Some((program, strip)),
                strip: closed.0,
                end: closed.1,
            });
        }
        if self.next.token == Token::Inverse {
            let token = self.advance()?;
            let program = self.program()?;
            inverse = Some((program, Strip::of(token.text, token.text)));
        }
        let open = self.expect(Token::OpenEndBlock)?;
        let at = self.next.start;
        let Some(Expression::Path(closing)) = self.expression()? else {
            return self.unexpected();
        };
        let Expression::Path(path) = &call.path else {
            return self.unexpected();
        };
        if *path != closing {
            let message = format!("{} doesn't match {}", path.original, closing.original);
            return Err(HandlebarsError::new(message, at));
        }
        let close = self.expect(Token::Close)?;
        Ok(Closed {
            inverse,
            strip: Strip::of(open.text, close.text),
            end: close.end,
        })
    }

    fn chained(&mut self, call: &Call<'a>) -> Parsed<(Program<'a>, Strip, (Strip, usize))> {
        let start = self.next.start;
        let opened = self.opened()?;
        let mut program = self.program()?;
        program.block_params = opened.block_params;
        let closed = self.closed(call, false)?;
        let (inverse, inverse_strip) = closed.inverse.unzip();
        let block = Block {
            call: opened.call,
            program,
            inverse,
            open_strip: opened.strip,
            inverse_strip: inverse_strip.unwrap_or_default(),
            close_strip: closed.strip,
        };
        let statement = Statement {
            kind: StatementKind::Block(Box::new(block)),
            start,
            end: closed.end,
        };
        let program = Program {
            body: vec![statement],
            block_params: Vec::new(),
        };
        Ok((program, opened.strip, (closed.strip, closed.end)))
    }
}

fn string_value(text: &str) -> Cow<'_, str> {
    let inner = text
        .get(1..text.len().saturating_sub(1))
        .unwrap_or_default();
    let escaped = if text.starts_with('"') { "\\\"" } else { "\\'" };
    if inner.contains(escaped) {
        Cow::Owned(inner.replace(escaped, escaped.trim_start_matches('\\')))
    } else {
        Cow::Borrowed(inner)
    }
}
