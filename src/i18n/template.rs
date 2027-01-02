use super::extract::Syntax;
use super::formats::line_at;

const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

const MOST_LEVELS: usize = 1000;

const BEFORE_A_VALUE: [&str; 15] = [
    "return",
    "typeof",
    "case",
    "in",
    "of",
    "delete",
    "void",
    "throw",
    "new",
    "instanceof",
    "do",
    "else",
    "await",
    "yield",
    "if",
];

type Place = (usize, usize);

#[derive(Debug)]
pub(super) struct Attribute<'a> {
    pub(super) name: &'a str,
    pub(super) text: Option<&'a str>,
    pub(super) code: Vec<Place>,
    pub(super) start: usize,
    pub(super) end: usize,
}

#[derive(Debug)]
pub(super) struct Tag<'a> {
    pub(super) name: &'a str,
    pub(super) attributes: Vec<Attribute<'a>>,
    pub(super) has_content: bool,
}

#[derive(Debug)]
pub(super) enum Kind<'a> {
    Text,
    Comment,
    Raw,
    Block,
    Expression,
    Open(Tag<'a>),
    Close,
}

#[derive(Debug)]
pub(super) struct Token<'a> {
    pub(super) kind: Kind<'a>,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) depth: usize,
}

struct Scan<'a> {
    source: &'a str,
    syntax: Syntax,
    at: usize,
    open: Vec<&'a str>,
    plain_from: Option<usize>,
    tokens: Vec<Token<'a>>,
}

pub(super) fn tokens(source: &str, syntax: Syntax) -> Result<Vec<Token<'_>>, String> {
    let mut scan = Scan {
        source,
        syntax,
        at: 0,
        open: Vec::new(),
        plain_from: None,
        tokens: Vec::new(),
    };
    if syntax == Syntax::Vue {
        scan.component()?;
    } else {
        scan.content(0)?;
    }
    Ok(scan.tokens)
}

const fn is_a_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') || !byte.is_ascii()
}

impl<'a> Scan<'a> {
    fn byte(&self, at: usize) -> Option<u8> {
        self.source.as_bytes().get(at).copied()
    }

    fn slice(&self, start: usize, end: usize) -> &'a str {
        self.source.get(start..end).unwrap_or_default()
    }

    fn starts_with(&self, at: usize, part: &str) -> bool {
        let bytes = self.source.as_bytes();
        bytes
            .get(at..at + part.len())
            .is_some_and(|found| found.eq_ignore_ascii_case(part.as_bytes()))
    }

    fn find(&self, at: usize, part: &str) -> Option<usize> {
        let found = self.source.get(at..)?.find(part)?;
        Some(at + found)
    }

    fn without_end(&self, what: &str, at: usize) -> String {
        format!(
            "{what} in line {} has no end, so its template cannot be read",
            line_at(self.source, at)
        )
    }

    fn push(&mut self, kind: Kind<'a>, start: usize, end: usize) {
        self.tokens.push(Token {
            kind,
            start,
            end,
            depth: self.open.len(),
        });
        self.at = end;
    }

    fn past_blanks(&self, mut at: usize) -> usize {
        while self.byte(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
            at += 1;
        }
        at
    }

    fn comment(&mut self) -> Result<(), String> {
        let start = self.at;
        let end = self
            .find(start + 4, "-->")
            .ok_or_else(|| self.without_end("the comment", start))?;
        self.push(Kind::Comment, start, end + 3);
        Ok(())
    }

    fn component(&mut self) -> Result<(), String> {
        let mut is_first = true;
        while let Some(at) = self.find(self.at, "<") {
            self.at = at;
            if self.starts_with(at, "<!--") {
                self.comment()?;
                continue;
            }
            if !self.byte(at + 1).is_some_and(|b| b.is_ascii_alphabetic()) {
                self.at += 1;
                continue;
            }
            let (tag, end) = self.tag(at)?;
            let (name, has_content) = (tag.name, tag.has_content);
            let language = tag.attributes.iter().find(|a| a.name == "lang");
            let language = language.and_then(|lang| lang.text).unwrap_or("html");
            let is_the_template = name == "template" && std::mem::take(&mut is_first);
            self.push(Kind::Open(tag), at, end);
            if !has_content {
                continue;
            }
            if is_the_template && matches!(language, "html" | "") {
                self.open.push(name);
                self.content(1)?;
                if !self.open.is_empty() {
                    return Err(self.without_end("<template>", at));
                }
                continue;
            }
            self.raw(name, at)?;
            let raw = self.tokens.last().map(|raw| self.slice(raw.start, raw.end));
            if is_the_template && raw.is_some_and(|raw| !raw.trim().is_empty()) {
                return Err(format!(
                    "its template is written in {language}, which rasp i18n extract does not read"
                ));
            }
        }
        Ok(())
    }

    fn content(&mut self, outside: usize) -> Result<(), String> {
        while let Some(byte) = self.byte(self.at) {
            let start = self.at;
            let next = self.byte(start + 1).unwrap_or_default();
            match byte {
                b'<' if self.starts_with(start, "<!--") => self.comment()?,
                b'<' if matches!(next, b'!' | b'?') => {
                    let end = self.find(start, ">");
                    let end = end.ok_or_else(|| self.without_end("the tag", start))?;
                    self.push(Kind::Comment, start, end + 1);
                }
                b'<' if next == b'/' => {
                    self.close()?;
                    if self.open.len() < outside {
                        return Ok(());
                    }
                }
                b'<' if next.is_ascii_alphabetic() => self.element()?,
                b'{' if self.is_code(start) => self.expression()?,
                _ => self.text(None),
            }
        }
        Ok(())
    }

    fn is_code(&self, at: usize) -> bool {
        match self.syntax {
            Syntax::Svelte => true,
            _ => self.plain_from.is_none() && self.byte(at + 1) == Some(b'{'),
        }
    }

    fn text(&mut self, until: Option<&str>) {
        let start = self.at;
        let mut end = start + 1;
        while let Some(byte) = self.byte(end) {
            let next = self.byte(end + 1).unwrap_or_default();
            let is_over = match (byte, until) {
                (b'<', Some(close)) => self.starts_with(end, close),
                (b'<', None) => next.is_ascii_alphabetic() || matches!(next, b'/' | b'!' | b'?'),
                (b'{', _) => self.is_code(end),
                _ => false,
            };
            if is_over {
                break;
            }
            end += 1;
        }
        self.push(Kind::Text, start, end);
    }

    fn expression(&mut self) -> Result<(), String> {
        let start = self.at;
        if self.syntax == Syntax::Vue {
            let end = self
                .find(start + 2, "}}")
                .ok_or_else(|| self.without_end("the expression", start))?;
            self.push(Kind::Expression, start, end + 2);
            return Ok(());
        }
        let end = self.after_code(start)?;
        let inner = self.past_blanks(start + 1);
        let next = self.byte(inner + 1).unwrap_or_default();
        let is_a_block = match self.byte(inner) {
            Some(b'#' | b':' | b'@') => true,
            Some(b'/') => !matches!(next, b'/' | b'*'),
            _ => false,
        };
        let kind = if is_a_block {
            Kind::Block
        } else {
            Kind::Expression
        };
        self.push(kind, start, end);
        Ok(())
    }

    fn close(&mut self) -> Result<(), String> {
        let start = self.at;
        let end = self
            .find(start, ">")
            .ok_or_else(|| self.without_end("the tag", start))?;
        let name = self.slice(start + 2, end).trim();
        let is_it = |open: &&str| open.eq_ignore_ascii_case(name);
        let above = self.open.len().saturating_sub(MOST_LEVELS);
        let near = self.open.get(above..).unwrap_or_default();
        if let Some(at) = near.iter().rposition(is_it) {
            self.open.truncate(above + at);
        }
        if self.plain_from.is_some_and(|from| self.open.len() <= from) {
            self.plain_from = None;
        }
        self.push(Kind::Close, start, end + 1);
        Ok(())
    }

    fn element(&mut self) -> Result<(), String> {
        let start = self.at;
        let (tag, end) = self.tag(start)?;
        let (name, has_content) = (tag.name, tag.has_content);
        let is_vue = self.syntax == Syntax::Vue;
        let is_plain = is_vue && tag.attributes.iter().any(|a| a.name == "v-pre");
        self.push(Kind::Open(tag), start, end);
        if !has_content {
            return Ok(());
        }
        if matches!(name, "script" | "style") {
            return self.raw(name, start);
        }
        if is_plain && self.plain_from.is_none() {
            self.plain_from = Some(self.open.len());
        }
        self.open.push(name);
        if name == "textarea" || is_vue && name == "title" {
            let close = format!("</{name}");
            while !self.starts_with(self.at, &close) {
                match self.byte(self.at) {
                    None => return Err(self.without_end(&format!("<{name}>"), start)),
                    Some(b'{') if self.is_code(self.at) => self.expression()?,
                    Some(_) => self.text(Some(&close)),
                }
            }
        }
        Ok(())
    }

    fn raw(&mut self, name: &str, tag: usize) -> Result<(), String> {
        let start = self.at;
        let close = format!("</{name}");
        let mut end = start;
        loop {
            end = self
                .find(end, "</")
                .ok_or_else(|| self.without_end(&format!("<{name}>"), tag))?;
            let after = self.byte(end + close.len());
            let is_over = after.is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'));
            if is_over && self.starts_with(end, &close) {
                break;
            }
            end += 2;
        }
        self.push(Kind::Raw, start, end);
        let after = self.find(end, ">").map_or(self.source.len(), |at| at + 1);
        self.push(Kind::Close, end, after);
        Ok(())
    }

    fn tag(&self, start: usize) -> Result<(Tag<'a>, usize), String> {
        let mut at = start + 1;
        while self
            .byte(at)
            .is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b'/' | b'>'))
        {
            at += 1;
        }
        let name = self.slice(start + 1, at);
        let has_code = self.syntax == Syntax::Svelte && !matches!(name, "script" | "style");
        let mut attributes = Vec::new();
        loop {
            at = self.past_blanks(at);
            let next = self.byte(at + 1);
            match self.byte(at) {
                None => return Err(self.without_end(&format!("<{name}>"), start)),
                Some(b'>') => {
                    let tag = Tag {
                        name,
                        attributes,
                        has_content: !VOID.contains(&name),
                    };
                    return Ok((tag, at + 1));
                }
                Some(b'/') if next == Some(b'>') => {
                    let tag = Tag {
                        name,
                        attributes,
                        has_content: false,
                    };
                    return Ok((tag, at + 2));
                }
                Some(b'/') if has_code && matches!(next, Some(b'/' | b'*')) => {
                    let (end, skipped) = if next == Some(b'/') {
                        ("\n", 1)
                    } else {
                        ("*/", 2)
                    };
                    let end = self.find(at + 2, end);
                    at = end.ok_or_else(|| self.without_end("the comment", at))? + skipped;
                }
                Some(b'/') => at += 1,
                Some(_) => {
                    let attribute = self.attribute(at, has_code)?;
                    at = attribute.end;
                    attributes.push(attribute);
                }
            }
        }
    }

    fn attribute(&self, start: usize, has_code: bool) -> Result<Attribute<'a>, String> {
        if has_code && self.byte(start) == Some(b'{') {
            let end = self.after_code(start)?;
            return Ok(Attribute {
                name: "",
                text: None,
                code: vec![(start, end)],
                start,
                end,
            });
        }
        let mut at = start + 1;
        while self.byte(at).is_some_and(|b| {
            let is_a_quote = matches!(b, b'"' | b'\'');
            let is_over = b.is_ascii_whitespace() || matches!(b, b'/' | b'>' | b'=');
            !(is_over || has_code && is_a_quote)
        }) {
            at += 1;
        }
        let mut attribute = Attribute {
            name: self.slice(start, at),
            text: None,
            code: Vec::new(),
            start,
            end: at,
        };
        let equals = self.past_blanks(at);
        if self.byte(equals) != Some(b'=') {
            return Ok(attribute);
        }
        let value = self.past_blanks(equals + 1);
        let quote = self.byte(value).filter(|b| matches!(b, b'"' | b'\''));
        let from = value + usize::from(quote.is_some());
        at = from;
        loop {
            let Some(byte) = self.byte(at) else {
                return Err(self.without_end("the attribute", start));
            };
            let is_over = quote.map_or_else(
                || {
                    byte.is_ascii_whitespace()
                        || byte == b'>'
                        || has_code && at > from && self.starts_with(at, "/>")
                },
                |quote| byte == quote,
            );
            if is_over {
                break;
            }
            if has_code && byte == b'{' {
                let end = self.after_code(at)?;
                attribute.code.push((at, end));
                at = end;
            } else {
                at += 1;
            }
        }
        attribute.end = at + usize::from(quote.is_some());
        attribute.text =
            (quote.is_some() && attribute.code.is_empty()).then(|| self.slice(from, at));
        Ok(attribute)
    }

    fn after_code(&self, start: usize) -> Result<usize, String> {
        code_end(self.source, start + 1)
            .map(|end| end + 1)
            .ok_or_else(|| self.without_end("the expression", start))
    }
}

fn after_a_string(bytes: &[u8], mut at: usize, quote: u8) -> Option<usize> {
    loop {
        match *bytes.get(at)? {
            b'\\' => at += 1,
            b'\n' => return None,
            byte if byte == quote => return Some(at + 1),
            _ => {}
        }
        at += 1;
    }
}

fn after_a_pattern(bytes: &[u8], mut at: usize) -> Option<usize> {
    let mut is_in_a_class = false;
    loop {
        match *bytes.get(at)? {
            b'\\' => at += 1,
            b'\n' => return None,
            b'[' => is_in_a_class = true,
            b']' => is_in_a_class = false,
            b'/' if !is_in_a_class => return Some(at + 1),
            _ => {}
        }
        at += 1;
    }
}

fn after_a_template(bytes: &[u8], mut at: usize) -> Option<(usize, bool)> {
    loop {
        match *bytes.get(at)? {
            b'\\' => at += 1,
            b'`' => return Some((at + 1, false)),
            b'$' if bytes.get(at + 1) == Some(&b'{') => return Some((at + 2, true)),
            _ => {}
        }
        at += 1;
    }
}

fn past(bytes: &[u8], from: usize, part: &[u8]) -> Option<usize> {
    let found = memchr::memmem::find(bytes.get(from..)?, part)?;
    Some(from + found + part.len())
}

fn code_end(source: &str, from: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let first = source.get(from..)?;
    let mut at = from + first.len() - first.trim_start().len();
    let next = bytes.get(at + 1);
    let is_an_end = bytes.get(at) == Some(&b'/') && !matches!(next, Some(b'/' | b'*'));
    let mut wants_a_value = !is_an_end;
    if matches!(bytes.get(at), Some(b'#' | b':' | b'@')) {
        at += 1;
        while bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
            at += 1;
        }
    }
    let mut open: Vec<u8> = Vec::new();
    loop {
        let byte = *bytes.get(at)?;
        let next = bytes.get(at + 1).copied();
        match byte {
            b'"' | b'\'' => {
                at = after_a_string(bytes, at + 1, byte)?;
                wants_a_value = false;
            }
            b'`' => {
                let (end, has_code) = after_a_template(bytes, at + 1)?;
                at = end;
                wants_a_value = has_code;
                if has_code {
                    open.push(b'`');
                }
            }
            b'/' if next == Some(b'/') => at = past(bytes, at, b"\n")?,
            b'/' if next == Some(b'*') => at = past(bytes, at + 2, b"*/")?,
            b'/' if wants_a_value && let Some(end) = after_a_pattern(bytes, at + 1) => {
                at = end;
                wants_a_value = false;
            }
            b'(' | b'[' | b'{' => {
                open.push(byte);
                wants_a_value = true;
                at += 1;
            }
            b'}' if open.is_empty() => return Some(at),
            b'}' if open.last() == Some(&b'`') => {
                let (end, has_code) = after_a_template(bytes, at + 1)?;
                at = end;
                wants_a_value = has_code;
                if !has_code {
                    _ = open.pop();
                }
            }
            b')' | b']' | b'}' => {
                let opened = open.pop()?;
                let fits = matches!((opened, byte), (b'(', b')') | (b'[', b']') | (b'{', b'}'));
                if !fits {
                    return None;
                }
                wants_a_value = false;
                at += 1;
            }
            b'+' | b'-' if next == Some(byte) => at += 2,
            b'!' if !wants_a_value && next != Some(b'=') => at += 1,
            _ if byte.is_ascii_whitespace() => at += 1,
            _ if is_a_name(byte) => {
                let before = at.checked_sub(1).and_then(|before| bytes.get(before));
                let is_a_property = before == Some(&b'.');
                let start = at;
                while bytes.get(at).copied().is_some_and(is_a_name) {
                    at += 1;
                }
                let word = source.get(start..at).unwrap_or_default();
                wants_a_value = !is_a_property && BEFORE_A_VALUE.contains(&word);
            }
            _ => {
                wants_a_value = true;
                at += 1;
            }
        }
    }
}
