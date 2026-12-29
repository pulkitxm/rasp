use memchr::memmem;

use crate::HandlebarsError;
use crate::text::is_js_space;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    End,
    Content,
    Comment,
    EndRawBlock,
    OpenRawBlock,
    CloseRawBlock,
    OpenPartial,
    OpenPartialBlock,
    OpenBlock,
    OpenEndBlock,
    Inverse,
    OpenInverse,
    OpenInverseChain,
    OpenUnescaped,
    Open,
    CloseUnescaped,
    Close,
    OpenSexpr,
    CloseSexpr,
    Equals,
    Id,
    PrivateSeparator,
    Separator,
    String,
    Data,
    Boolean,
    Undefined,
    Null,
    Number,
    OpenBlockParams,
    CloseBlockParams,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Lexeme<'a> {
    pub(crate) token: Token,
    pub(crate) text: &'a str,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Text,
    Mustache,
    Escaped,
    Raw,
}

pub(crate) struct Lexer<'a> {
    source: &'a str,
    at: usize,
    modes: Vec<Mode>,
}

const fn is_id(c: char) -> bool {
    !is_js_space(c)
        && !matches!(
            c,
            '!' | '"' | '#' | '%'..=',' | '.' | '/' | ';'..='>' | '@' | '['..='^' | '`' | '{'..='~'
        )
}

fn ends_id(rest: &str) -> bool {
    rest.starts_with(|c| {
        is_js_space(c) || matches!(c, '=' | '~' | '}' | '/' | '.' | ')' | ']' | '|')
    })
}

fn ends_literal(rest: &str) -> bool {
    rest.starts_with(|c| is_js_space(c) || matches!(c, '~' | '}' | ')' | ']'))
}

fn id_length(rest: &str) -> Option<usize> {
    let length = rest.find(|c| !is_id(c))?;
    let after = rest.get(length..)?;
    (length > 0 && ends_id(after)).then_some(length)
}

fn number_length(rest: &str) -> Option<usize> {
    let digits = |text: &str| {
        text.find(|c: char| !c.is_ascii_digit())
            .unwrap_or(text.len())
    };
    let sign = usize::from(rest.starts_with('-'));
    let whole = digits(rest.get(sign..)?);
    if whole == 0 {
        return None;
    }
    let mut length = sign + whole;
    if let Some(fraction) = rest.get(length..)?.strip_prefix('.') {
        let places = digits(fraction);
        if places > 0 {
            length += 1 + places;
        }
    }
    ends_literal(rest.get(length..)?).then_some(length)
}

fn string_length(rest: &str) -> Option<usize> {
    let quote = *rest.as_bytes().first()?;
    let inner = rest.as_bytes().get(1..)?;
    let mut last_escaped = None;
    for at in memchr::memchr_iter(quote, inner) {
        let is_escaped = at > 0 && inner.get(at - 1) == Some(&b'\\');
        if !is_escaped {
            return Some(at + 2);
        }
        last_escaped = Some(at + 2);
    }
    last_escaped
}

fn bracket_length(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    let mut last_escaped = None;
    for at in memchr::memchr_iter(b']', bytes) {
        let is_escaped = at > 1 && bytes.get(at - 1) == Some(&b'\\');
        if !is_escaped {
            return Some(at + 1);
        }
        last_escaped = Some(at + 1);
    }
    last_escaped
}

fn block_params_length(rest: &str) -> Option<usize> {
    let after = rest.strip_prefix("as")?;
    let pipe = after.trim_start_matches(is_js_space);
    (pipe.len() < after.len() && pipe.starts_with('|')).then(|| rest.len() - pipe.len() + 1)
}

fn closing(rest: &str) -> Option<usize> {
    let closed = rest.strip_prefix('~').unwrap_or(rest).strip_prefix("}}")?;
    Some(rest.len() - closed.len())
}

fn opening(rest: &str) -> Option<(Token, usize)> {
    let inner = rest.strip_prefix("{{")?;
    let inner = inner.strip_prefix('~').unwrap_or(inner);
    let length = rest.len() - inner.len();
    let spaced = |text: &str| {
        let text = text.trim_start_matches(is_js_space);
        closing(text).map(|end| rest.len() - text.len() + end)
    };
    if inner.starts_with('>') {
        return Some((Token::OpenPartial, length + 1));
    }
    if inner.starts_with("#>") {
        return Some((Token::OpenPartialBlock, length + 2));
    }
    if let Some(block) = inner.strip_prefix('#') {
        let star = usize::from(block.starts_with('*'));
        return Some((Token::OpenBlock, length + 1 + star));
    }
    if inner.starts_with('/') {
        return Some((Token::OpenEndBlock, length + 1));
    }
    if let Some(inverse) = inner.strip_prefix('^') {
        return Some(
            spaced(inverse).map_or((Token::OpenInverse, length + 1), |length| {
                (Token::Inverse, length)
            }),
        );
    }
    if let Some(chain) = inner.trim_start_matches(is_js_space).strip_prefix("else") {
        if let Some(length) = spaced(chain) {
            return Some((Token::Inverse, length));
        }
        if !chain.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            return Some((Token::OpenInverseChain, rest.len() - chain.len()));
        }
    }
    if inner.starts_with('{') {
        return Some((Token::OpenUnescaped, length + 1));
    }
    if inner.starts_with('&') {
        return Some((Token::Open, length + 1));
    }
    let star = usize::from(inner.starts_with('*'));
    Some((Token::Open, length + star))
}

impl<'a> Lexer<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            at: 0,
            modes: vec![Mode::Text],
        }
    }

    fn rest(&self) -> &'a str {
        self.source.get(self.at..).unwrap_or_default()
    }

    fn leave(&mut self) {
        if self.modes.len() > 1 {
            _ = self.modes.pop();
        }
    }

    fn take(&mut self, token: Token, length: usize) -> Lexeme<'a> {
        let start = self.at;
        self.at += length;
        Lexeme {
            token,
            text: self.source.get(start..self.at).unwrap_or_default(),
            start,
            end: self.at,
        }
    }

    fn fail<T>(&self, message: &str) -> Result<T, HandlebarsError> {
        Err(HandlebarsError::new(message, self.at))
    }

    pub(crate) fn next(&mut self) -> Result<Lexeme<'a>, HandlebarsError> {
        loop {
            if self.rest().is_empty() {
                return Ok(self.take(Token::End, 0));
            }
            let found = match self.modes.last().copied().unwrap_or(Mode::Text) {
                Mode::Text => self.text()?,
                Mode::Escaped => Some(self.escaped()?),
                Mode::Raw => Some(self.raw()?),
                Mode::Mustache => self.mustache()?,
            };
            if let Some(lexeme) = found {
                return Ok(lexeme);
            }
        }
    }

    fn content(&mut self, length: usize) -> Result<Lexeme<'a>, HandlebarsError> {
        let content = self.take(Token::Content, length);
        if let Some(at) = memchr::memchr(0, content.text.as_bytes()) {
            return Err(HandlebarsError::new(
                "Unrecognized text",
                content.start + at,
            ));
        }
        Ok(content)
    }

    fn text(&mut self) -> Result<Option<Lexeme<'a>>, HandlebarsError> {
        let rest = self.rest();
        let Some(length) = memmem::find(rest.as_bytes(), b"{{") else {
            return self.content(rest.len()).map(Some);
        };
        let mut content = self.content(length)?;
        let is_kept = content.text.ends_with("\\\\");
        let shorter = content.text.strip_suffix('\\');
        self.modes.push(if shorter.is_some() && !is_kept {
            Mode::Escaped
        } else {
            Mode::Mustache
        });
        content.text = shorter.unwrap_or(content.text);
        Ok((!content.text.is_empty()).then_some(content))
    }

    fn escaped(&mut self) -> Result<Lexeme<'a>, HandlebarsError> {
        self.leave();
        let rest = self.rest();
        let from = rest.char_indices().nth(2).map_or(rest.len(), |(at, _)| at);
        let found = memmem::find(rest.as_bytes().get(from..).unwrap_or_default(), b"{{");
        let length = found.map_or(rest.len(), |found| {
            let end = from + found;
            let before = rest.as_bytes().get(from..end).unwrap_or_default();
            let slashes = before
                .iter()
                .rev()
                .take_while(|byte| **byte == b'\\')
                .count();
            end - slashes.min(2)
        });
        self.content(length)
    }

    fn raw(&mut self) -> Result<Lexeme<'a>, HandlebarsError> {
        const FENCE: &str = "{{{{";
        let rest = self.rest();
        if let Some(inner) = rest.strip_prefix(FENCE) {
            let Some(name) = inner.strip_prefix('/') else {
                if inner.is_empty() {
                    return self.fail("Unrecognized text");
                }
                self.modes.push(Mode::Raw);
                return self.content(FENCE.len());
            };
            if let Some(length) = id_length(name)
                && name
                    .get(length..)
                    .is_some_and(|end| end.starts_with("}}}}"))
            {
                self.leave();
                let length = length + 9;
                if self.modes.last() == Some(&Mode::Raw) {
                    return self.content(length);
                }
                let mut end = self.take(Token::EndRawBlock, length);
                end.text = end.text.get(5..length - 4).unwrap_or_default();
                return Ok(end);
            }
        }
        let first = rest.chars().next().map_or(1, char::len_utf8);
        let after = rest.as_bytes().get(first..).unwrap_or_default();
        match memmem::find(after, FENCE.as_bytes()) {
            Some(found) => self.content(first + found),
            None => self.fail("Unclosed raw block"),
        }
    }

    fn comment(&mut self, rest: &str) -> Result<Option<Lexeme<'a>>, HandlebarsError> {
        let Some(inner) = rest.strip_prefix("{{") else {
            return Ok(None);
        };
        let inner = inner.strip_prefix('~').unwrap_or(inner);
        if !inner.starts_with('!') {
            return Ok(None);
        }
        let bytes = rest.as_bytes();
        let mut closes = memmem::find_iter(bytes, b"}}");
        let length = if inner.starts_with("!--") {
            closes.find(|at| {
                let before = bytes.get(..*at).unwrap_or_default();
                before.strip_suffix(b"~").unwrap_or(before).ends_with(b"--")
            })
        } else {
            closes.next()
        };
        let length = length.map(|at| at + 2);
        self.leave();
        match length {
            Some(length) => Ok(Some(self.take(Token::Comment, length))),
            None => self.fail("Unclosed comment"),
        }
    }

    fn mustache(&mut self) -> Result<Option<Lexeme<'a>>, HandlebarsError> {
        let rest = self.rest();
        let first = rest.chars().next().unwrap_or_default();
        if is_js_space(first) {
            self.at += rest.len() - rest.trim_start_matches(is_js_space).len();
            return Ok(None);
        }
        let (token, length) = match first {
            '(' => (Token::OpenSexpr, 1),
            ')' => (Token::CloseSexpr, 1),
            '[' => match bracket_length(rest) {
                Some(length) => (Token::Id, length),
                None => return self.fail("Unclosed `[`"),
            },
            '{' if rest.starts_with("{{{{") => (Token::OpenRawBlock, 4),
            '{' => {
                if let Some(comment) = self.comment(rest)? {
                    return Ok(Some(comment));
                }
                match opening(rest) {
                    Some(found) => found,
                    None => return self.fail("Unexpected `{`"),
                }
            }
            '}' if rest.starts_with("}}}}") => {
                self.leave();
                self.modes.push(Mode::Raw);
                return Ok(Some(self.take(Token::CloseRawBlock, 4)));
            }
            '=' => (Token::Equals, 1),
            '.' if rest.starts_with("..") => (Token::Id, 2),
            '.' if rest.get(1..).is_some_and(ends_id) => (Token::Id, 1),
            '.' if rest.starts_with(".#") => (Token::PrivateSeparator, 2),
            '.' | '/' => (Token::Separator, 1),
            '}' | '~' => {
                let inner = rest.strip_prefix('}');
                if let Some(length) = inner.and_then(closing) {
                    (Token::CloseUnescaped, length + 1)
                } else if let Some(length) = closing(rest) {
                    (Token::Close, length)
                } else {
                    return self.fail("Unexpected character in a mustache");
                }
            }
            '"' | '\'' => match string_length(rest) {
                Some(length) => (Token::String, length),
                None => return self.fail("Unclosed string"),
            },
            '@' => (Token::Data, 1),
            '|' => (Token::CloseBlockParams, 1),
            _ => match Self::word(rest) {
                Some(found) => found,
                None => return self.fail("Unexpected character in a mustache"),
            },
        };
        if matches!(token, Token::Close | Token::CloseUnescaped | Token::Inverse) {
            self.leave();
        }
        Ok(Some(self.take(token, length)))
    }

    fn word(rest: &str) -> Option<(Token, usize)> {
        let literals = [
            ("true", Token::Boolean),
            ("false", Token::Boolean),
            ("undefined", Token::Undefined),
            ("null", Token::Null),
        ];
        for (word, token) in literals {
            if rest.strip_prefix(word).is_some_and(ends_literal) {
                return Some((token, word.len()));
            }
        }
        if let Some(length) = number_length(rest) {
            return Some((Token::Number, length));
        }
        if let Some(length) = block_params_length(rest) {
            return Some((Token::OpenBlockParams, length));
        }
        id_length(rest).map(|length| (Token::Id, length))
    }
}
