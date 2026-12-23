use crate::text::span;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    Closed,
    Unclosed,
    Void,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Event {
    Text,
    Newline,
    NameNewline,
    Asterisk,
    Stars,
    Comment,
    Element(Shape),
    TagEnd,
    ClosingTag,
    Inline,
    InlineEnd,
    Block,
    Argument,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Item {
    pub event: Event,
    pub start: usize,
    pub end: usize,
}

struct Container {
    inline: bool,
    balanced: bool,
    depth: u32,
}

impl Container {
    const fn new(inline: bool, balanced: bool) -> Self {
        Self {
            inline,
            balanced,
            depth: 0,
        }
    }
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
pub(super) struct Scanner<'s> {
    source: &'s str,
    at: usize,
    end: usize,
    pub items: Vec<Item>,
    pub missing: Vec<usize>,
    dropped: Option<usize>,
    containers: Vec<Container>,
    open: HashMap<String, Vec<usize>>,
    unquoted: [bool; 2],
}

type Scan = Result<(), usize>;

const VOID: [&str; 13] = [
    "area", "base", "basefont", "br", "col", "frame", "hr", "img", "input", "isindex", "link",
    "meta", "param",
];

pub(super) const fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')
}

const fn is_name_start(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

fn takes_argument(tag: &str) -> bool {
    matches!(
        tag,
        "param" | "throws" | "exception" | "uses" | "provides" | "serialField" | "see"
    )
}

fn is_strict(inline: &str) -> bool {
    matches!(
        inline,
        "link" | "linkplain" | "value" | "systemProperty" | "inheritDoc" | "snippet"
    )
}

fn is_reserved(name: &str) -> bool {
    matches!(name, "super" | "extends")
}

const fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.') || !c.is_ascii()
}

const fn is_unknown(c: char) -> bool {
    !is_word(c) && !is_blank(c) && !matches!(c, '#' | '(' | '<' | '}' | '>' | ',' | '?' | '/')
}

const fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{c}')
}

impl<'s> Scanner<'s> {
    pub(super) fn new(source: &'s str, start: usize, end: usize) -> Self {
        Self {
            source,
            at: start,
            end,
            items: Vec::new(),
            missing: Vec::new(),
            dropped: None,
            containers: vec![Container::new(false, false)],
            open: HashMap::new(),
            unquoted: [false; 2],
        }
    }

    pub(super) fn run(&mut self) -> Scan {
        let result = self.scan();
        self.balance()?;
        result?;
        self.dropped.map_or(Ok(()), Err)
    }

    fn scan(&mut self) -> Scan {
        self.line_start(true)?;
        while self.at < self.end {
            self.content()?;
        }
        if self.containers.last().is_some_and(|top| top.inline) {
            return Err(self.end);
        }
        Ok(())
    }

    fn balance(&self) -> Scan {
        let mut containers: Vec<Vec<bool>> = vec![Vec::new()];
        for item in &self.items {
            let Some(open) = containers.last_mut() else {
                return Ok(());
            };
            match item.event {
                Event::Element(shape) => {
                    if let Some(filled) = open.last_mut() {
                        *filled = true;
                    }
                    if shape == Shape::Closed {
                        open.push(false);
                    }
                }
                Event::Comment => {
                    if let Some(filled) = open.last_mut() {
                        *filled = true;
                    }
                }
                Event::ClosingTag => {
                    _ = open.pop().ok_or(item.start)?;
                }
                Event::Inline => containers.push(Vec::new()),
                Event::InlineEnd | Event::Block => {
                    if open.contains(&true) {
                        return Err(item.start);
                    }
                    if item.event == Event::Block {
                        open.clear();
                    } else {
                        drop(containers.pop());
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn rest(&self) -> &'s str {
        span(self.source, self.at, self.end)
    }

    fn tail(&self, skip: usize) -> &'s str {
        span(self.source, self.at + skip, self.end)
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn step(&mut self) {
        self.at += self.peek().map_or(0, char::len_utf8);
    }

    fn drop(&mut self) {
        self.dropped = Some(self.at);
        self.step();
    }

    fn push(&mut self, event: Event, start: usize) {
        self.items.push(Item {
            event,
            start,
            end: self.at,
        });
    }

    fn take(&mut self, accept: impl Fn(char) -> bool) -> usize {
        let start = self.at;
        let rest = self.rest();
        self.at += rest.find(|c| !accept(c)).unwrap_or(rest.len());
        start
    }

    fn newline(&mut self, event: Event) -> bool {
        let start = self.at;
        let rest = self.rest();
        let width = if rest.starts_with("\r\n") {
            2
        } else {
            usize::from(rest.starts_with(['\n', '\r']))
        };
        if width == 0 {
            return false;
        }
        self.at += width;
        self.push(event, start);
        self.asterisks(true);
        true
    }

    fn asterisks(&mut self, report: bool) {
        let line = self.at;
        let rest = self.rest();
        let after = rest.trim_start_matches([' ', '\t', '\u{c}']);
        let indent = rest.len() - after.len();
        if after.starts_with('*') {
            let start = self.at + indent;
            self.at = start;
            _ = self.take(|c| c == '*');
            let single = self.at == start + 1;
            self.push(
                if single {
                    Event::Asterisk
                } else {
                    Event::Stars
                },
                start,
            );
        } else if report && indent < rest.len() && !matches!(rest, "\n" | "\r\n" | "\r") {
            self.missing.push(line);
        }
    }

    fn line_start(&mut self, first: bool) -> Scan {
        if first {
            self.asterisks(false);
        }
        if self.containers.last().is_some_and(|top| top.inline) {
            return Ok(());
        }
        let rest = self.rest();
        let after = rest.trim_start_matches([' ', '\t', '\u{c}']);
        let indent = rest.len() - after.len();
        if after.starts_with('@') && !after.starts_with("@@") {
            if indent > 0 {
                let start = self.at;
                self.at += indent;
                self.push(Event::Text, start);
            }
            return self.block();
        }
        Ok(())
    }

    fn content(&mut self) -> Scan {
        if self.newline(Event::Newline) {
            return self.line_start(false);
        }
        let rest = self.rest();
        if rest.starts_with("{@") {
            return self.inline();
        }
        let inline = self.containers.last().is_some_and(|top| top.inline);
        if rest.starts_with("<!--") && !inline {
            return self.comment();
        }
        let mut chars = rest.chars();
        if chars.next() == Some('<')
            && let Some(next) = chars.next()
            && (next == '/' || next == '!' || next.is_alphabetic())
        {
            return if next == '/' {
                self.closing_tag()
            } else {
                self.opening_tag()
            };
        }
        if inline && rest.starts_with('}') && self.close_brace() {
            return Ok(());
        }
        self.text(inline);
        Ok(())
    }

    fn close_brace(&mut self) -> bool {
        if let Some(top) = self.containers.last_mut()
            && top.depth > 0
        {
            top.depth -= 1;
            return false;
        }
        let start = self.at;
        self.at += 1;
        self.push(Event::InlineEnd, start);
        _ = self.containers.pop();
        true
    }

    fn text(&mut self, inline: bool) {
        let start = self.at;
        let rest = self.rest();
        let mut chars = rest.char_indices().peekable();
        let mut length = rest.len();
        while let Some((at, c)) = chars.next() {
            let next = chars.peek().map(|(_, c)| *c);
            let stops = match c {
                '\n' | '\r' => true,
                '{' if next == Some('@') => true,
                '{' => {
                    if let Some(top) = self.containers.last_mut()
                        && top.balanced
                    {
                        top.depth += 1;
                    }
                    false
                }
                '}' => at > 0 && inline,
                '<' => next.is_some_and(|c| c == '/' || c == '!' || c.is_alphabetic()),
                _ => false,
            };
            if stops {
                length = at;
                break;
            }
        }
        self.at += length;
        self.push(Event::Text, start);
    }

    fn comment(&mut self) -> Scan {
        let start = self.at;
        let length = self.tail(4).find("-->").ok_or(self.end)?;
        self.at += 4 + length + 3;
        self.push(Event::Comment, start);
        Ok(())
    }

    fn opening_tag(&mut self) -> Scan {
        let index = self.items.len();
        let start = self.at;
        self.at += 1;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                break;
            }
            if matches!(c, '>' | '/' | '=') {
                return Err(self.at);
            }
            if !self.blank(Event::Newline) {
                self.drop();
            }
        }
        let name = self.take(is_name);
        let name = span(self.source, name, self.at).to_ascii_lowercase();
        self.push(Event::Element(Shape::Unclosed), start);
        let empty = self.attributes()?;
        self.push(Event::TagEnd, self.at);
        let shape = if VOID.contains(&name.as_str()) {
            Shape::Void
        } else {
            self.open.entry(name).or_default().push(index);
            if !empty {
                return Ok(());
            }
            Shape::Empty
        };
        if let Some(item) = self.items.get_mut(index) {
            item.event = Event::Element(shape);
        }
        Ok(())
    }

    fn blank(&mut self, newline: Event) -> bool {
        self.newline(newline) || {
            let start = self.take(|c| matches!(c, ' ' | '\t' | '\u{c}'));
            start < self.at
        }
    }

    fn attributes(&mut self) -> Result<bool, usize> {
        let mut named = false;
        while let Some(c) = self.peek() {
            if self.blank(Event::Newline) {
                continue;
            }
            match c {
                '>' => {
                    self.at += 1;
                    return Ok(false);
                }
                '/' => {
                    if self.rest().starts_with("/>") {
                        self.at += 2;
                        return Ok(true);
                    }
                    return Err(self.at);
                }
                '=' if named => {
                    self.at += 1;
                    named = false;
                    self.value();
                }
                '=' => return Err(self.at),
                c if c.is_ascii_alphabetic() => {
                    _ = self.take(is_name);
                    named = true;
                }
                _ => self.drop(),
            }
        }
        Err(self.end)
    }

    fn value(&mut self) {
        while self.blank(Event::Newline) {}
        let rest = self.rest();
        let quote = if rest.starts_with('"') { '"' } else { '\'' };
        let mut quoted = 0;
        let [double, single] = &mut self.unquoted;
        let unquoted = if quote == '"' { double } else { single };
        if let Some(value) = rest.strip_prefix(quote)
            && !*unquoted
        {
            match value.find(quote) {
                Some(end) if !span(value, 0, end).contains("</") => quoted = end + 2,
                Some(_) => {}
                None => *unquoted = true,
            }
        }
        let is_end = |c| matches!(c, '>' | '}') || is_blank(c);
        let mut bare = rest.find(is_end).unwrap_or(rest.len());
        let (head, tail) = rest.split_at_checked(bare).unwrap_or((rest, ""));
        if head.contains(['"', '\'']) && head.ends_with('/') {
            bare -= usize::from(tail.starts_with('>'));
        }
        self.at += quoted.max(bare);
        if self.peek() == Some('}') {
            self.drop();
        }
    }

    fn closing_tag(&mut self) -> Scan {
        let start = self.at;
        self.at += 2;
        let name = self.take(is_name);
        let name = span(self.source, name, self.at).to_ascii_lowercase();
        if let Some(index) = self.open.get_mut(&name).and_then(Vec::pop)
            && let Some(item) = self.items.get_mut(index)
            && item.event == Event::Element(Shape::Unclosed)
        {
            item.event = Event::Element(Shape::Closed);
        }
        self.push(Event::ClosingTag, start);
        while let Some(c) = self.peek() {
            if self.blank(Event::NameNewline) {
                continue;
            }
            if c == '>' {
                self.at += 1;
                self.push(Event::TagEnd, self.at);
                return Ok(());
            }
            if matches!(c, '/' | '=') || c.is_ascii_alphabetic() {
                return Err(self.at);
            }
            self.drop();
        }
        Err(self.end)
    }

    fn inline(&mut self) -> Scan {
        let start = self.at;
        self.at += 2;
        while self.peek().is_some_and(|c| !is_name_start(c) && c != '}') {
            self.drop();
        }
        if self.peek() == Some('}') {
            return Err(self.end);
        }
        let from = self.take(is_name);
        if !is_strict(span(self.source, from, self.at)) {
            _ = self.take(|c| !is_blank(c) && !matches!(c, '{' | '}' | '<'));
        }
        let name = span(self.source, from, self.at);
        self.push(Event::Inline, start);
        match name {
            "code" => self.raw(false),
            "literal" => self.raw(true),
            "link" | "linkplain" => {
                self.gap()?;
                self.reference(true)?;
                self.containers.push(Container::new(true, true));
                Ok(())
            }
            "value" => self.value_tag(),
            "index" => {
                self.gap()?;
                self.step();
                self.plain(None)
            }
            "systemProperty" => {
                self.gap()?;
                let start = self.take(|c| is_word(c) || c == '-');
                let rest = self.rest();
                if start == self.at && rest.starts_with("*}") {
                    return Err(self.end);
                }
                if rest.starts_with("*}") || rest.starts_with("*\n") || rest.starts_with("*\r") {
                    self.at += if rest.starts_with("*}") { 2 } else { 1 };
                    self.gap()?;
                    return Err(self.at);
                }
                self.gap()?;
                self.finish()
            }
            "inheritDoc" => {
                self.gap()?;
                if self.peek() != Some('}') {
                    self.reference(true)?;
                    self.gap()?;
                }
                self.finish()
            }
            "snippet" => self.snippet(),
            _ => {
                self.containers.push(Container::new(true, false));
                Ok(())
            }
        }
    }

    fn gap(&mut self) -> Scan {
        while self.blank(Event::NameNewline) {}
        if self.at < self.end {
            Ok(())
        } else {
            Err(self.end)
        }
    }

    fn finish(&mut self) -> Scan {
        if self.peek() != Some('}') {
            return Err(self.at);
        }
        let start = self.at;
        self.at += 1;
        self.push(Event::InlineEnd, start);
        Ok(())
    }

    fn raw(&mut self, needs_text: bool) -> Scan {
        if needs_text && self.peek() == Some('}') {
            return Err(self.at);
        }
        let mut depth = 0_u32;
        while let Some(c) = self.peek() {
            match c {
                '\n' | '\r' => {
                    _ = self.newline(Event::NameNewline);
                    continue;
                }
                '{' => depth += 1,
                '}' if depth == 0 => return self.finish(),
                '}' => depth -= 1,
                _ => {}
            }
            self.step();
        }
        Err(self.end)
    }

    fn plain(&mut self, refused: Option<&[char]>) -> Scan {
        while let Some(c) = self.peek() {
            if refused.is_some_and(|refused| refused.contains(&c)) {
                return Err(self.at);
            }
            match c {
                '\n' | '\r' => {
                    _ = self.newline(Event::NameNewline);
                }
                '}' => return self.finish(),
                _ => self.step(),
            }
        }
        Err(self.end)
    }

    fn value_tag(&mut self) -> Scan {
        loop {
            self.gap()?;
            match self.peek() {
                Some('}') => return self.finish(),
                Some('#') => {
                    self.at += 1;
                    self.gap()?;
                    if self.take(|c| is_word(c) || c == '-') == self.at {
                        return Err(self.at);
                    }
                    self.gap()?;
                    return self.finish();
                }
                Some('"') => {
                    let length = self.tail(1).find('"').ok_or(self.end)?;
                    if !self.tail(1).starts_with('%') {
                        self.dropped = Some(self.at);
                    }
                    self.at += length + 2;
                }
                Some(c) if is_word(c) || matches!(c, '%' | '-') => self.step(),
                Some('*') if self.rest().starts_with("*}") => return Err(self.end),
                _ => self.drop(),
            }
        }
    }

    fn snippet(&mut self) -> Scan {
        loop {
            self.gap()?;
            match self.peek() {
                Some('}') => return self.finish(),
                Some(':') => {
                    self.at += 1;
                    self.raw(true)?;
                    let close = self.at.saturating_sub(1);
                    let alone = |line: &usize| {
                        let before = self.source.get(*line..close);
                        before.is_some_and(|before| before.chars().all(is_blank))
                    };
                    if self.missing.last().is_some_and(alone) {
                        _ = self.missing.pop();
                    }
                    return Ok(());
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    _ = self.take(is_name);
                    self.gap()?;
                    if self.peek() != Some('=') {
                        return Err(self.at);
                    }
                    self.at += 1;
                    self.gap()?;
                    match self.peek() {
                        Some(quote @ ('"' | '\'')) => {
                            let length = self.tail(1).find(quote).ok_or(self.end)?;
                            self.at += length + 2;
                        }
                        Some('}') => return Err(self.end),
                        _ => {
                            _ = self.take(|c| !is_blank(c) && !matches!(c, '}' | ':'));
                        }
                    }
                }
                _ => return Err(self.at),
            }
        }
    }

    fn reference(&mut self, inline: bool) -> Scan {
        let start = self.at;
        let mut open = false;
        self.word()?;
        if is_reserved(span(self.source, start, self.at)) {
            return Err(start);
        }
        if self.at > start && self.dropped == self.at.checked_sub(1) {
            self.skipped();
            _ = self.take(is_word);
            return Ok(());
        }
        if self.at > start && self.peek() == Some('/') {
            self.at += 1;
            let name = self.take(is_word);
            if name == self.at {
                return Err(self.at);
            }
        }
        while self.at > start && self.peek() == Some('<') {
            self.generics()?;
            _ = self.take(is_word);
            if self
                .peek()
                .is_some_and(|c| !is_blank(c) && !matches!(c, '#' | '}' | '<'))
            {
                return Err(self.at);
            }
            open = true;
        }
        let mut simple = !span(self.source, start, self.at).contains('.');
        if self.peek() == Some('#') {
            self.at += 1;
            simple = true;
            if self.peek() == Some('#') {
                self.at += 1;
                _ = self.take(|c| !is_blank(c) && c != '}');
                return Ok(());
            }
            self.gap()?;
            if self.peek() == Some('*') {
                self.word()?;
            }
            let name = self.take(is_word);
            if name == self.at || is_reserved(span(self.source, name, self.at)) {
                return Err(name);
            }
            if self.peek() == Some('*') {
                self.word()?;
            }
            open = false;
        } else if self.at == start {
            return Err(self.at);
        }
        if self.peek() == Some('(') {
            if !simple {
                return Err(self.at);
            }
            self.parameters()?;
            open = true;
        }
        match self.peek() {
            None => Ok(()),
            Some(c) if open || is_blank(c) || (inline && c == '}') => Ok(()),
            Some(c) if is_unknown(c) => {
                self.skipped();
                match self.peek() {
                    None => Ok(()),
                    Some('}') if inline => Ok(()),
                    Some(_) => Err(self.at),
                }
            }
            Some(_) => Err(self.at),
        }
    }

    fn skipped(&mut self) {
        while let Some(c) = self.peek() {
            if self.blank(Event::NameNewline) {
                continue;
            }
            if !is_unknown(c) {
                break;
            }
            self.drop();
        }
    }

    fn word(&mut self) -> Scan {
        while let Some(c) = self.peek() {
            let rest = self.tail(c.len_utf8());
            match c {
                '*' if rest.starts_with('}') => return Err(self.end),
                '*' if rest.starts_with(['\n', '\r']) => {
                    self.at += 1;
                    self.gap()?;
                    return Err(self.at);
                }
                '"' => {
                    let length = rest.find('"').ok_or(self.end)?;
                    self.at += length + 1;
                    self.drop();
                }
                c if is_word(c) => self.step(),
                '#' | '(' | '<' | '}' | '>' | ',' | '?' | '/' => break,
                c if is_blank(c) => break,
                _ => self.drop(),
            }
        }
        Ok(())
    }

    fn generics(&mut self) -> Scan {
        let mut depth = 0_u32;
        while let Some(c) = self.peek() {
            match c {
                '<' | ',' => {
                    depth += u32::from(c == '<');
                    self.at += 1;
                    self.type_argument()?;
                }
                '>' => {
                    depth -= 1;
                    self.at += 1;
                    if depth == 0 {
                        return Ok(());
                    }
                    self.word()?;
                }
                _ => {
                    self.gap()?;
                    return Err(self.at);
                }
            }
        }
        Err(self.end)
    }

    fn type_argument(&mut self) -> Scan {
        self.gap()?;
        if self.peek() == Some('?') {
            self.at += 1;
            self.gap()?;
            if matches!(self.peek(), Some('>' | ',')) {
                return Ok(());
            }
            let bound = self.take(is_word);
            if !matches!(span(self.source, bound, self.at), "extends" | "super") {
                return Err(bound);
            }
            self.gap()?;
        }
        let name = self.at;
        self.word()?;
        if name == self.at || is_reserved(span(self.source, name, self.at)) {
            return Err(name);
        }
        Ok(())
    }

    fn parameters(&mut self) -> Scan {
        self.at += 1;
        let (mut some, mut comma) = (false, false);
        while let Some(c) = self.peek() {
            if self.blank(Event::NameNewline) {
                continue;
            }
            match c {
                ')' if comma && !some => return Err(self.at),
                ')' => {
                    self.at += 1;
                    return Ok(());
                }
                ',' if !some => return Err(self.at),
                ',' => (some, comma) = (false, true),
                '<' | '>' | '?' => some = true,
                '[' | ']' if some => {}
                c if is_word(c) => some = true,
                '[' | ']' => return Err(self.at),
                _ => self.dropped = Some(self.at),
            }
            self.at += c.len_utf8();
        }
        Err(self.end)
    }

    fn block(&mut self) -> Scan {
        self.containers.clear();
        self.containers.push(Container::new(false, false));
        let start = self.at;
        self.at += 1;
        while self.peek().is_some_and(|c| !is_name_start(c) && c != '@') {
            self.drop();
        }
        if self.at == self.end {
            return Err(self.end);
        }
        let from = self.take(is_name);
        let name = span(self.source, from, self.at);
        self.push(Event::Block, start);
        if !takes_argument(name) {
            let glued = self.take(|c| !is_blank(c) && !matches!(c, '{' | '}' | '<'));
            if glued < self.at {
                self.push(Event::Text, glued);
            }
        }
        match name {
            "param" => {
                self.name_start(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '<' | '>')
                })?;
                self.argument(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '<' | '>'));
                Ok(())
            }
            "throws" | "exception" => {
                self.name_start(|c| is_word(c) || c == '<')?;
                if self.peek() == Some('<') {
                    return Err(self.at);
                }
                self.argument(is_word);
                Ok(())
            }
            "uses" | "provides" => {
                self.name_start(is_word)?;
                self.required(is_word)
            }
            "serialField" => {
                self.name_start(is_word)?;
                if self.at < self.end {
                    self.required(is_word)?;
                    let after = self.at;
                    self.name_start(is_word)?;
                    let gap = span(self.source, after, self.at);
                    if let Some(line) = gap.rfind(['\n', '\r']) {
                        let blank = self.at == self.end;
                        return Err(if blank { after + line } else { self.at });
                    }
                    self.required(is_word)?;
                }
                Ok(())
            }
            "see" => self.see(),
            _ => Ok(()),
        }
    }

    fn name_start(&mut self, accept: impl Fn(char) -> bool) -> Scan {
        while let Some(c) = self.peek() {
            if self.blank(Event::NameNewline) {
                continue;
            }
            if accept(c) {
                return Ok(());
            }
            if self.rest().starts_with("*\n") || self.rest().starts_with("*\r") {
                self.at += 1;
                self.gap()?;
                return Err(self.at);
            }
            self.drop();
        }
        Ok(())
    }

    fn argument(&mut self, accept: impl Fn(char) -> bool) {
        let start = self.take(accept);
        if start < self.at {
            self.push(Event::Argument, start);
        }
    }

    fn required(&mut self, accept: impl Fn(char) -> bool) -> Scan {
        let start = self.at;
        self.argument(accept);
        if start < self.at {
            Ok(())
        } else {
            Err(self.at)
        }
    }

    fn see(&mut self) -> Scan {
        let before = self.items.len();
        self.name_start(|c| is_word(c) || matches!(c, '#' | '(' | '<' | '"'))?;
        match self.peek() {
            None => Err(self.end),
            Some('"') => {
                let length = self.tail(1).find('"').ok_or(self.end)?;
                self.at += length + 2;
                let mut rest = self.rest();
                loop {
                    let next = rest.trim_start_matches(is_blank);
                    let skipped = rest.strip_suffix(next).unwrap_or_default();
                    let lines = skipped.contains(['\n', '\r']);
                    let next = if lines {
                        next.trim_start_matches('*')
                    } else {
                        next
                    };
                    if next.len() == rest.len() {
                        break;
                    }
                    rest = next;
                }
                if rest.is_empty() || rest.starts_with('@') {
                    Ok(())
                } else {
                    Err(self.end - rest.len())
                }
            }
            Some('<') => {
                if self.tail(1).starts_with(|c: char| c.is_ascii_alphabetic()) {
                    for item in self.items.iter_mut().skip(before) {
                        if item.event == Event::NameNewline {
                            item.event = Event::Newline;
                        }
                    }
                    Ok(())
                } else {
                    Err(self.at)
                }
            }
            _ => self.reference(false),
        }
    }
}
