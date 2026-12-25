use std::collections::{HashMap, VecDeque};

use super::reader::Reader;

const MAX_LEVEL: usize = 10_000;
const MAX_LOOKAHEAD: usize = 512;
const MAX_SIMPLE_KEY: usize = 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Mark {
    pub(super) index: usize,
    pub(super) line: usize,
    pub(super) column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Reader,
    Scanner,
    Parser,
}

#[derive(Debug, Clone)]
pub(super) struct Fault {
    pub(super) stage: Stage,
    pub(super) problem: String,
    pub(super) context: Mark,
    pub(super) mark: Mark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    StreamStart,
    StreamEnd,
    VersionDirective,
    TagDirective,
    DocumentStart,
    DocumentEnd,
    BlockSequenceStart,
    BlockMappingStart,
    BlockEnd,
    FlowSequenceStart,
    FlowSequenceEnd,
    FlowMappingStart,
    FlowMappingEnd,
    BlockEntry,
    FlowEntry,
    Key,
    Value,
    Alias,
    Anchor,
    Tag,
    Scalar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Style {
    #[default]
    Plain,
    SingleQuoted,
    DoubleQuoted,
    Block,
}

#[derive(Debug, Clone)]
pub(super) struct Token {
    pub(super) kind: Kind,
    pub(super) start: Mark,
    pub(super) end: Mark,
    pub(super) text: String,
    pub(super) suffix: String,
    pub(super) style: Style,
}

impl Token {
    const fn new(kind: Kind, start: Mark, end: Mark) -> Self {
        Self {
            kind,
            start,
            end,
            text: String::new(),
            suffix: String::new(),
            style: Style::Plain,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct SimpleKey {
    possible: bool,
    required: bool,
    token: usize,
    mark: Mark,
}

#[derive(Debug, Clone, Copy, Default)]
struct Comment {
    scan: Mark,
    token: Mark,
    start: Mark,
    end: Mark,
    is_head: bool,
    is_line: bool,
}

#[derive(Debug)]
pub(super) struct Tokens<'a> {
    reader: Reader<'a>,
    mark: Mark,
    at: usize,
    newlines: usize,
    started: bool,
    flow_level: usize,
    indent: Option<usize>,
    indents: Vec<Option<usize>>,
    simple_key_allowed: bool,
    simple_keys: Vec<SimpleKey>,
    simple_keys_by_token: HashMap<usize, usize>,
    queue: VecDeque<Token>,
    parsed: usize,
    ready: bool,
    comments: Vec<Comment>,
    comments_seen: usize,
}

const fn is_break(c: char) -> bool {
    matches!(c, '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

const fn is_break_or_end(c: char) -> bool {
    is_break(c) || c == '\0'
}

const fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

const fn is_blank_or_end(c: char) -> bool {
    is_blank(c) || is_break_or_end(c)
}

const fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

fn push_break(text: &mut String, c: char) {
    text.push(if matches!(c, '\u{2028}' | '\u{2029}') {
        c
    } else {
        '\n'
    });
}

#[derive(Default)]
struct Folds {
    leading: String,
    trailing: String,
    spaces: String,
    broken: bool,
}

impl Folds {
    fn flush(&mut self, text: &mut String) {
        if self.broken {
            if !self.leading.starts_with('\n') {
                text.push_str(&self.leading);
            } else if self.trailing.is_empty() {
                text.push(' ');
            }
            text.push_str(&self.trailing);
            self.leading.clear();
            self.trailing.clear();
        } else {
            text.push_str(&self.spaces);
            self.spaces.clear();
        }
        self.broken = false;
    }
}

impl<'a> Tokens<'a> {
    pub(super) fn new(raw: &'a [u8]) -> Self {
        Self {
            reader: Reader::new(raw),
            mark: Mark::default(),
            at: 0,
            newlines: 0,
            started: false,
            flow_level: 0,
            indent: None,
            indents: Vec::new(),
            simple_key_allowed: false,
            simple_keys: Vec::new(),
            simple_keys_by_token: HashMap::new(),
            queue: VecDeque::new(),
            parsed: 0,
            ready: false,
            comments: Vec::new(),
            comments_seen: 0,
        }
    }

    pub(super) fn peek(&mut self) -> Result<Token, Fault> {
        self.prepare()?;
        let end = Token::new(Kind::StreamEnd, self.mark, self.mark);
        Ok(self.queue.front().map_or(end, |token| Token {
            text: String::new(),
            suffix: String::new(),
            ..*token
        }))
    }

    pub(super) fn take(&mut self) -> Result<Token, Fault> {
        self.prepare()?;
        self.ready = false;
        self.parsed += 1;
        let end = Token::new(Kind::StreamEnd, self.mark, self.mark);
        Ok(self.queue.pop_front().unwrap_or(end))
    }

    fn prepare(&mut self) -> Result<(), Fault> {
        if self.ready {
            return Ok(());
        }
        loop {
            if self.queue.len() > 2 {
                let Some(slot) = self.simple_keys_by_token.get(&self.parsed).copied() else {
                    break;
                };
                if !self.is_key_valid(slot)? {
                    break;
                }
            }
            let fetched = self.fetch();
            if let Some(problem) = self.reader.fault {
                return Err(Fault {
                    stage: Stage::Reader,
                    problem: problem.to_owned(),
                    context: Mark::default(),
                    mark: Mark::default(),
                });
            }
            fetched?;
        }
        self.ready = true;
        self.pass_comments();
        Ok(())
    }

    fn pass_comments(&mut self) {
        let Some(token) = self.queue.front() else {
            return;
        };
        while let Some(comment) = self.comments.get_mut(self.comments_seen) {
            if token.start.index < comment.token.index
                || (comment.is_head && token.kind == Kind::BlockEnd)
            {
                break;
            }
            *comment = Comment::default();
            self.comments_seen += 1;
        }
    }

    fn char(&mut self) -> char {
        self.reader.at(self.at)
    }

    fn char_after(&mut self, offset: usize) -> char {
        self.reader.at(self.at + offset)
    }

    fn skip(&mut self) -> char {
        let c = self.char();
        if !is_blank(c) {
            self.newlines = 0;
        }
        self.mark.index += 1;
        self.mark.column += 1;
        self.at += 1;
        c
    }

    fn skip_many(&mut self, count: usize) {
        for _ in 0..count {
            _ = self.skip();
        }
    }

    fn read(&mut self, text: &mut String) {
        text.push(self.skip());
    }

    fn skip_blanks(&mut self) {
        while is_blank(self.char()) {
            _ = self.skip();
        }
    }

    fn skip_line(&mut self) -> Option<char> {
        let c = self.char();
        if !is_break(c) {
            return None;
        }
        let width = if c == '\r' && self.char_after(1) == '\n' {
            2
        } else {
            1
        };
        self.at += width;
        self.mark = Mark {
            index: self.mark.index + width,
            line: self.mark.line + 1,
            column: 0,
        };
        self.newlines += 1;
        Some(c)
    }

    fn read_line(&mut self, text: &mut String) {
        if let Some(c) = self.skip_line() {
            push_break(text, c);
        }
    }

    fn fault<T>(&self, context: Mark, problem: &str) -> Result<T, Fault> {
        Err(Fault {
            stage: Stage::Scanner,
            problem: problem.to_owned(),
            context,
            mark: self.mark,
        })
    }

    fn at_document_indicator(&mut self, indicator: char) -> bool {
        self.mark.column == 0
            && (0..3).all(|offset| self.char_after(offset) == indicator)
            && is_blank_or_end(self.char_after(3))
    }

    fn fetch(&mut self) -> Result<(), Fault> {
        if !self.started {
            self.started = true;
            self.simple_keys.push(SimpleKey::default());
            self.simple_key_allowed = true;
            self.push(Kind::StreamStart, self.mark);
            return Ok(());
        }
        let scan = self.mark;
        self.skip_to_next_token()?;
        self.unroll(Some(self.mark.column), scan);
        let c = self.char();
        if c == '\0' {
            return self.fetch_stream_end();
        }
        if self.mark.column == 0 && c == '%' {
            self.unroll(None, self.mark);
            self.remove_simple_key()?;
            self.simple_key_allowed = false;
            let token = self.scan_directive()?;
            self.queue.push_back(token);
            return Ok(());
        }
        for (indicator, kind) in [('-', Kind::DocumentStart), ('.', Kind::DocumentEnd)] {
            if self.at_document_indicator(indicator) {
                self.unroll(None, self.mark);
                self.remove_simple_key()?;
                self.simple_key_allowed = false;
                self.push_skipping(kind, 3);
                return Ok(());
            }
        }
        let belongs_to_last = c == if self.flow_level == 0 { ':' } else { ',' };
        let last = self.queue.back().filter(|_| belongs_to_last);
        let comment = last.map_or(self.mark, |token| token.start);
        self.fetch_content(c)?;
        if self.queue.back().is_none_or(|t| t.kind != Kind::BlockEntry) {
            self.scan_line_comment(comment);
        }
        Ok(())
    }

    fn fetch_content(&mut self, c: char) -> Result<(), Fault> {
        let next_is_blank = is_blank_or_end(self.char_after(1));
        let in_flow = self.flow_level > 0;
        match c {
            '[' => self.fetch_flow_start(Kind::FlowSequenceStart),
            '{' => self.fetch_flow_start(Kind::FlowMappingStart),
            ']' => self.fetch_flow_end(Kind::FlowSequenceEnd),
            '}' => self.fetch_flow_end(Kind::FlowMappingEnd),
            ',' => {
                self.remove_simple_key()?;
                self.simple_key_allowed = true;
                self.push_skipping(Kind::FlowEntry, 1);
                Ok(())
            }
            '-' if next_is_blank => self.fetch_block_entry(),
            '?' if next_is_blank => self.fetch_key(),
            ':' if in_flow || next_is_blank => self.fetch_value(),
            '|' | '>' if !in_flow => {
                self.remove_simple_key()?;
                self.simple_key_allowed = true;
                let token = self.scan_block_scalar(c == '|')?;
                self.queue.push_back(token);
                Ok(())
            }
            '*' | '&' | '!' | '\'' | '"' => self.fetch_inline(|tokens| match c {
                '*' => tokens.scan_anchor(Kind::Alias),
                '&' => tokens.scan_anchor(Kind::Anchor),
                '!' => tokens.scan_tag(),
                _ => tokens.scan_quoted(c),
            }),
            '#' | '|' | '>' | '%' | '@' | '`' | '\t' => {
                self.fault(self.mark, "found character that cannot start any token")
            }
            _ => self.fetch_inline(Self::scan_plain),
        }
    }

    fn fetch_inline(
        &mut self,
        scan: impl FnOnce(&mut Self) -> Result<Token, Fault>,
    ) -> Result<(), Fault> {
        self.save_simple_key()?;
        self.simple_key_allowed = false;
        let token = scan(self)?;
        self.queue.push_back(token);
        Ok(())
    }

    fn push(&mut self, kind: Kind, mark: Mark) {
        self.queue.push_back(Token::new(kind, mark, mark));
    }

    fn push_skipping(&mut self, kind: Kind, width: usize) {
        let start = self.mark;
        self.skip_many(width);
        self.queue.push_back(Token::new(kind, start, self.mark));
    }

    fn insert(&mut self, number: usize, kind: Kind, mark: Mark) {
        let at = number.saturating_sub(self.parsed).min(self.queue.len());
        self.queue.insert(at, Token::new(kind, mark, mark));
    }

    fn next_number(&self) -> usize {
        self.parsed + self.queue.len()
    }

    fn is_key_valid(&mut self, slot: usize) -> Result<bool, Fault> {
        let Some(key) = self.simple_keys.get_mut(slot).filter(|key| key.possible) else {
            return Ok(false);
        };
        if key.mark.line >= self.mark.line && key.mark.index + MAX_SIMPLE_KEY >= self.mark.index {
            return Ok(true);
        }
        if key.required {
            let context = key.mark;
            return self.fault(context, "could not find expected ':'");
        }
        key.possible = false;
        Ok(false)
    }

    fn save_simple_key(&mut self) -> Result<(), Fault> {
        if !self.simple_key_allowed {
            return Ok(());
        }
        let key = SimpleKey {
            possible: true,
            required: self.flow_level == 0 && self.indent == Some(self.mark.column),
            token: self.next_number(),
            mark: self.mark,
        };
        self.remove_simple_key()?;
        let slot = self.simple_keys.len().saturating_sub(1);
        if let Some(last) = self.simple_keys.last_mut() {
            *last = key;
        }
        _ = self.simple_keys_by_token.insert(key.token, slot);
        Ok(())
    }

    fn remove_simple_key(&mut self) -> Result<(), Fault> {
        let Some(key) = self.simple_keys.last_mut().filter(|key| key.possible) else {
            return Ok(());
        };
        if key.required {
            let context = key.mark;
            return self.fault(context, "could not find expected ':'");
        }
        key.possible = false;
        _ = self.simple_keys_by_token.remove(&key.token);
        Ok(())
    }

    fn roll(&mut self, column: usize, number: usize, kind: Kind, mark: Mark) -> Result<(), Fault> {
        if self.flow_level > 0 || self.indent >= Some(column) {
            return Ok(());
        }
        self.indents.push(self.indent);
        self.indent = Some(column);
        if self.indents.len() > MAX_LEVEL {
            let context = self.simple_keys.last().map(|key| key.mark);
            return self.fault(
                context.unwrap_or_default(),
                &format!("exceeded max depth of {MAX_LEVEL}"),
            );
        }
        self.insert(number, kind, mark);
        Ok(())
    }

    fn unroll(&mut self, column: Option<usize>, scan: Mark) {
        if self.flow_level > 0 {
            return;
        }
        let mut mark = scan;
        mark.index = mark.index.saturating_sub(1);
        while self.indent > column {
            let mut stop = mark.index;
            for comment in self.comments.iter().rev() {
                if comment.end.index < stop {
                    break;
                }
                if Some(comment.start.column) == self.indent.map(|indent| indent + 1) {
                    mark = comment.start;
                }
                stop = comment.scan.index;
            }
            self.push(Kind::BlockEnd, mark);
            self.indent = self.indents.pop().flatten();
        }
    }

    fn fetch_stream_end(&mut self) -> Result<(), Fault> {
        if self.mark.column != 0 {
            self.mark.column = 0;
            self.mark.line += 1;
        }
        self.unroll(None, self.mark);
        self.remove_simple_key()?;
        self.simple_key_allowed = false;
        self.push(Kind::StreamEnd, self.mark);
        Ok(())
    }

    fn fetch_flow_start(&mut self, kind: Kind) -> Result<(), Fault> {
        self.save_simple_key()?;
        self.simple_keys.push(SimpleKey {
            possible: false,
            required: false,
            token: self.next_number(),
            mark: self.mark,
        });
        self.flow_level += 1;
        if self.flow_level > MAX_LEVEL {
            return self.fault(self.mark, &format!("exceeded max depth of {MAX_LEVEL}"));
        }
        self.simple_key_allowed = true;
        self.push_skipping(kind, 1);
        Ok(())
    }

    fn fetch_flow_end(&mut self, kind: Kind) -> Result<(), Fault> {
        self.remove_simple_key()?;
        if self.flow_level > 0 {
            self.flow_level -= 1;
            if let Some(key) = self.simple_keys.pop() {
                _ = self.simple_keys_by_token.remove(&key.token);
            }
        }
        self.simple_key_allowed = false;
        self.push_skipping(kind, 1);
        Ok(())
    }

    fn fetch_block_entry(&mut self) -> Result<(), Fault> {
        if self.flow_level == 0 {
            if !self.simple_key_allowed {
                return self.fault(
                    self.mark,
                    "block sequence entries are not allowed in this context",
                );
            }
            self.roll(
                self.mark.column,
                self.next_number(),
                Kind::BlockSequenceStart,
                self.mark,
            )?;
        }
        self.remove_simple_key()?;
        self.simple_key_allowed = true;
        self.push_skipping(Kind::BlockEntry, 1);
        Ok(())
    }

    fn fetch_key(&mut self) -> Result<(), Fault> {
        if self.flow_level == 0 {
            if !self.simple_key_allowed {
                return self.fault(self.mark, "mapping keys are not allowed in this context");
            }
            self.roll(
                self.mark.column,
                self.next_number(),
                Kind::BlockMappingStart,
                self.mark,
            )?;
        }
        self.remove_simple_key()?;
        self.simple_key_allowed = self.flow_level == 0;
        self.push_skipping(Kind::Key, 1);
        Ok(())
    }

    fn fetch_value(&mut self) -> Result<(), Fault> {
        let slot = self.simple_keys.len().saturating_sub(1);
        let key = self.simple_keys.last().copied().unwrap_or_default();
        if self.is_key_valid(slot)? {
            self.insert(key.token, Kind::Key, key.mark);
            self.roll(
                key.mark.column,
                key.token,
                Kind::BlockMappingStart,
                key.mark,
            )?;
            if let Some(last) = self.simple_keys.last_mut() {
                last.possible = false;
            }
            _ = self.simple_keys_by_token.remove(&key.token);
            self.simple_key_allowed = false;
        } else {
            if self.flow_level == 0 {
                if !self.simple_key_allowed {
                    return self.fault(self.mark, "mapping values are not allowed in this context");
                }
                self.roll(
                    self.mark.column,
                    self.next_number(),
                    Kind::BlockMappingStart,
                    self.mark,
                )?;
            }
            self.simple_key_allowed = self.flow_level == 0;
        }
        self.push_skipping(Kind::Value, 1);
        Ok(())
    }

    fn skip_to_next_token(&mut self) -> Result<(), Fault> {
        let scan = self.mark;
        loop {
            if self.mark.column == 0 && self.char() == '\u{feff}' {
                _ = self.skip();
            }
            while self.char() == ' '
                || (self.char() == '\t' && (self.flow_level > 0 || !self.simple_key_allowed))
            {
                _ = self.skip();
            }
            let at_break = is_break(self.char());
            self.attach_entry_comment(at_break);
            if self.char() == '#' {
                self.scan_comments(scan);
            }
            if self.skip_line().is_none() {
                return Ok(());
            }
            if self.flow_level == 0 {
                self.simple_key_allowed = true;
            }
        }
    }

    fn attach_entry_comment(&mut self, at_break: bool) {
        let mut last = self.queue.iter().rev().map(|token| token.kind);
        if at_break
            || last.next() != Some(Kind::BlockEntry)
            || last.next() != Some(Kind::BlockSequenceStart)
        {
            return;
        }
        if let Some(comment) = self.comments.last_mut().filter(|comment| comment.is_line) {
            comment.is_head = true;
            comment.is_line = false;
            if comment.start.line + 1 == self.mark.line {
                comment.token = self.mark;
            }
        }
    }

    fn scan_directive(&mut self) -> Result<Token, Fault> {
        let start = self.mark;
        _ = self.skip();
        let mut name = String::new();
        while is_word(self.char()) {
            self.read(&mut name);
        }
        if name.is_empty() {
            return self.fault(start, "could not find expected directive name");
        }
        if !is_blank_or_end(self.char()) {
            return self.fault(start, "found unexpected non-alphabetical character");
        }
        let mut token = Token::new(Kind::VersionDirective, start, start);
        match name.as_str() {
            "YAML" => {
                self.skip_blanks();
                let major = self.scan_version_number(start)?;
                if self.char() != '.' {
                    return self.fault(start, "did not find expected digit or '.' character");
                }
                _ = self.skip();
                let minor = self.scan_version_number(start)?;
                token.text = format!("{major}.{minor}");
            }
            "TAG" => {
                token.kind = Kind::TagDirective;
                self.skip_blanks();
                token.text = self.scan_tag_handle(true, start)?;
                if !is_blank(self.char()) {
                    return self.fault(start, "did not find expected whitespace");
                }
                self.skip_blanks();
                token.suffix = self.scan_tag_uri("", start)?;
                if !is_blank_or_end(self.char()) {
                    return self.fault(start, "did not find expected whitespace or line break");
                }
            }
            _ => return self.fault(start, "found unknown directive name"),
        }
        token.end = self.mark;
        self.skip_blanks();
        self.skip_comment_text();
        if !is_break_or_end(self.char()) {
            return self.fault(start, "did not find expected comment or line break");
        }
        _ = self.skip_line();
        Ok(token)
    }

    fn skip_comment_text(&mut self) {
        if self.char() == '#' {
            while !is_break_or_end(self.char()) {
                _ = self.skip();
            }
        }
    }

    fn scan_version_number(&mut self, start: Mark) -> Result<u32, Fault> {
        let mut value = 0;
        let mut length = 0;
        while let Some(digit) = self.char().to_digit(10) {
            length += 1;
            if length > 2 {
                return self.fault(start, "found extremely long version number");
            }
            value = value * 10 + digit;
            _ = self.skip();
        }
        if length == 0 {
            return self.fault(start, "did not find expected version number");
        }
        Ok(value)
    }

    fn scan_anchor(&mut self, kind: Kind) -> Result<Token, Fault> {
        let start = self.mark;
        _ = self.skip();
        let mut token = Token::new(kind, start, start);
        while self.char().is_ascii_graphic()
            && !matches!(self.char(), ':' | '[' | ']' | '{' | '}' | ',')
        {
            self.read(&mut token.text);
        }
        token.end = self.mark;
        let next = self.char();
        if token.text.is_empty()
            || !(is_blank_or_end(next)
                || matches!(next, '?' | ':' | ',' | ']' | '}' | '%' | '@' | '`'))
        {
            return self.fault(
                start,
                "did not find expected alphabetic or numeric character",
            );
        }
        Ok(token)
    }

    fn scan_tag(&mut self) -> Result<Token, Fault> {
        let start = self.mark;
        let mut token = Token::new(Kind::Tag, start, start);
        if self.char_after(1) == '<' {
            self.skip_many(2);
            token.suffix = self.scan_tag_uri("", start)?;
            if self.char() != '>' {
                return self.fault(start, "did not find the expected '>'");
            }
            _ = self.skip();
        } else {
            token.text = self.scan_tag_handle(false, start)?;
            if token.text.len() > 1 && token.text.ends_with('!') {
                token.suffix = self.scan_tag_uri("", start)?;
            } else {
                token.suffix = self.scan_tag_uri(&token.text, start)?;
                token.text.truncate(1);
                if token.suffix.is_empty() {
                    std::mem::swap(&mut token.text, &mut token.suffix);
                }
            }
        }
        if !is_blank_or_end(self.char()) {
            return self.fault(start, "did not find expected whitespace or line break");
        }
        token.end = self.mark;
        Ok(token)
    }

    fn scan_tag_handle(&mut self, directive: bool, start: Mark) -> Result<String, Fault> {
        if self.char() != '!' {
            return self.fault(start, "did not find expected '!'");
        }
        let mut handle = String::new();
        self.read(&mut handle);
        while is_word(self.char()) {
            self.read(&mut handle);
        }
        if self.char() == '!' {
            self.read(&mut handle);
        } else if directive && handle != "!" {
            return self.fault(start, "did not find expected '!'");
        }
        Ok(handle)
    }

    fn scan_tag_uri(&mut self, head: &str, start: Mark) -> Result<String, Fault> {
        let mut uri: Vec<u8> = head.bytes().skip(1).collect();
        let mut found = !head.is_empty();
        loop {
            let c = self.char();
            if c == '%' {
                self.scan_uri_escapes(start, &mut uri)?;
            } else if is_word(c) || (c != '\0' && ";/?:@&=+$,.!~*'()[]".contains(c)) {
                uri.extend(c.to_string().bytes());
                _ = self.skip();
            } else {
                break;
            }
            found = true;
        }
        if !found {
            return self.fault(start, "did not find expected tag URI");
        }
        Ok(String::from_utf8_lossy(&uri).into_owned())
    }

    fn scan_uri_escapes(&mut self, start: Mark, uri: &mut Vec<u8>) -> Result<(), Fault> {
        let mut left = None;
        while left != Some(0) {
            let digits = [self.char_after(1), self.char_after(2)].map(|c| c.to_digit(16));
            let ('%', [Some(high), Some(low)]) = (self.char(), digits) else {
                return self.fault(start, "did not find URI escaped octet");
            };
            let octet = u8::try_from(high * 16 + low).unwrap_or_default();
            left = Some(match (left, octet) {
                (Some(left), 0x80..=0xbf) => left - 1,
                (Some(_), _) => {
                    return self.fault(start, "found an incorrect trailing UTF-8 octet");
                }
                (None, 0..=0x7f) => 0,
                (None, 0xc0..=0xdf) => 1,
                (None, 0xe0..=0xef) => 2,
                (None, 0xf0..=0xf7) => 3,
                (None, _) => {
                    return self.fault(start, "found an incorrect leading UTF-8 octet");
                }
            });
            uri.push(octet);
            self.skip_many(3);
        }
        Ok(())
    }

    fn scan_chomping(&mut self) -> Option<bool> {
        let keep = match self.char() {
            '+' => true,
            '-' => false,
            _ => return None,
        };
        _ = self.skip();
        Some(keep)
    }

    fn scan_increment(&mut self, start: Mark) -> Result<Option<usize>, Fault> {
        let Some(digit) = self.char().to_digit(10) else {
            return Ok(None);
        };
        if digit == 0 {
            return self.fault(start, "found an indentation indicator equal to 0");
        }
        _ = self.skip();
        Ok(usize::try_from(digit).ok())
    }

    fn scan_block_scalar(&mut self, literal: bool) -> Result<Token, Fault> {
        let start = self.mark;
        _ = self.skip();
        let mut chomping = self.scan_chomping();
        let increment = self.scan_increment(start)?;
        if chomping.is_none() && increment.is_some() {
            chomping = self.scan_chomping();
        }
        self.skip_blanks();
        if self.char() == '#' {
            self.scan_line_comment(start);
            self.skip_comment_text();
        }
        if !is_break_or_end(self.char()) {
            return self.fault(start, "did not find expected comment or line break");
        }
        _ = self.skip_line();
        let mut indent = increment.map(|increment| self.indent.unwrap_or(0) + increment);
        let mut token = Token::new(Kind::Scalar, start, self.mark);
        token.style = Style::Block;
        let mut leading = String::new();
        let mut trailing = String::new();
        let mut was_blank = false;
        self.scan_block_breaks(&mut indent, &mut trailing, start, &mut token.end)?;
        while Some(self.mark.column) == indent && self.char() != '\0' {
            let blank = is_blank(self.char());
            if !literal && !was_blank && !blank && leading.starts_with('\n') {
                if trailing.is_empty() {
                    token.text.push(' ');
                }
            } else {
                token.text.push_str(&leading);
            }
            leading.clear();
            token.text.push_str(&trailing);
            trailing.clear();
            was_blank = blank;
            while !is_break_or_end(self.char()) {
                self.read(&mut token.text);
            }
            self.read_line(&mut leading);
            self.scan_block_breaks(&mut indent, &mut trailing, start, &mut token.end)?;
        }
        if chomping != Some(false) {
            token.text.push_str(&leading);
        }
        if chomping == Some(true) {
            token.text.push_str(&trailing);
        }
        Ok(token)
    }

    fn scan_block_breaks(
        &mut self,
        indent: &mut Option<usize>,
        breaks: &mut String,
        start: Mark,
        end: &mut Mark,
    ) -> Result<(), Fault> {
        *end = self.mark;
        let mut widest = 0;
        loop {
            let limit = indent.unwrap_or(usize::MAX);
            while self.mark.column < limit && self.char() == ' ' {
                _ = self.skip();
            }
            widest = widest.max(self.mark.column);
            if self.mark.column < limit && self.char() == '\t' {
                return self.fault(
                    start,
                    "found a tab character where an indentation space is expected",
                );
            }
            if !is_break(self.char()) {
                break;
            }
            self.read_line(breaks);
            *end = self.mark;
        }
        if indent.is_none() {
            *indent = Some(
                widest
                    .max(self.indent.map_or(0, |indent| indent + 1))
                    .max(1),
            );
        }
        Ok(())
    }

    fn scan_quoted(&mut self, quote: char) -> Result<Token, Fault> {
        let start = self.mark;
        _ = self.skip();
        let mut text = String::new();
        let mut folds = Folds::default();
        loop {
            if self.at_document_indicator('-') || self.at_document_indicator('.') {
                return self.fault(start, "found unexpected document indicator");
            }
            if self.char() == '\0' {
                return self.fault(start, "found unexpected end of stream");
            }
            while !is_blank_or_end(self.char()) {
                let c = self.char();
                if c == quote {
                    if quote == '"' || self.char_after(1) != '\'' {
                        break;
                    }
                    text.push('\'');
                    self.skip_many(2);
                } else if quote == '"' && c == '\\' {
                    if is_break(self.char_after(1)) {
                        _ = self.skip();
                        _ = self.skip_line();
                        folds.broken = true;
                        break;
                    }
                    self.scan_escape(start, &mut text)?;
                } else {
                    self.read(&mut text);
                }
            }
            if self.char() == quote {
                break;
            }
            while self.scan_fold(&mut folds) {}
            folds.flush(&mut text);
        }
        _ = self.skip();
        let mut token = Token::new(Kind::Scalar, start, self.mark);
        token.text = text;
        token.style = if quote == '"' {
            Style::DoubleQuoted
        } else {
            Style::SingleQuoted
        };
        Ok(token)
    }

    fn scan_fold(&mut self, folds: &mut Folds) -> bool {
        let c = self.char();
        if is_blank(c) {
            if folds.broken {
                _ = self.skip();
            } else {
                self.read(&mut folds.spaces);
            }
        } else if is_break(c) {
            if folds.broken {
                self.read_line(&mut folds.trailing);
            } else {
                folds.spaces.clear();
                self.read_line(&mut folds.leading);
                folds.broken = true;
            }
        } else {
            return false;
        }
        true
    }

    fn scan_escape(&mut self, start: Mark, text: &mut String) -> Result<(), Fault> {
        let mut digits = 0;
        match self.char_after(1) {
            '0' => text.push('\0'),
            'a' => text.push('\u{7}'),
            'b' => text.push('\u{8}'),
            't' | '\t' => text.push('\t'),
            'n' => text.push('\n'),
            'v' => text.push('\u{b}'),
            'f' => text.push('\u{c}'),
            'r' => text.push('\r'),
            'e' => text.push('\u{1b}'),
            c @ (' ' | '"' | '\'' | '\\') => text.push(c),
            'N' => text.push('\u{85}'),
            '_' => text.push('\u{a0}'),
            'L' => text.push('\u{2028}'),
            'P' => text.push('\u{2029}'),
            'x' => digits = 2,
            'u' => digits = 4,
            'U' => digits = 8,
            _ => return self.fault(start, "found unknown escape character"),
        }
        self.skip_many(2);
        if digits == 0 {
            return Ok(());
        }
        let mut value: u32 = 0;
        for offset in 0..digits {
            let Some(digit) = self.char_after(offset).to_digit(16) else {
                return self.fault(start, "did not find expected hexadecimal number");
            };
            value = value.wrapping_mul(16) + digit;
        }
        let Some(c) = char::from_u32(value) else {
            return self.fault(start, "found invalid Unicode character escape code");
        };
        text.push(c);
        self.skip_many(digits);
        Ok(())
    }

    fn scan_plain(&mut self) -> Result<Token, Fault> {
        let mut token = Token::new(Kind::Scalar, self.mark, self.mark);
        let indent = self.indent.map_or(0, |indent| indent + 1);
        let mut folds = Folds::default();
        loop {
            if self.at_document_indicator('-')
                || self.at_document_indicator('.')
                || self.char() == '#'
            {
                break;
            }
            while !is_blank_or_end(self.char()) {
                let c = self.char();
                let ends = match c {
                    ':' => is_blank_or_end(self.char_after(1)),
                    '?' => self.flow_level > 0 && is_blank_or_end(self.char_after(1)),
                    ',' | '[' | ']' | '{' | '}' => self.flow_level > 0,
                    _ => false,
                };
                if ends {
                    break;
                }
                folds.flush(&mut token.text);
                self.read(&mut token.text);
                token.end = self.mark;
            }
            if !(is_blank(self.char()) || is_break(self.char())) {
                break;
            }
            loop {
                if folds.broken && self.mark.column < indent && self.char() == '\t' {
                    return self.fault(
                        token.start,
                        "found a tab character that violates indentation",
                    );
                }
                if !self.scan_fold(&mut folds) {
                    break;
                }
            }
            if self.flow_level == 0 && self.mark.column < indent {
                break;
            }
        }
        if folds.broken {
            self.simple_key_allowed = true;
        }
        Ok(token)
    }

    fn read_comment(&mut self, seen: usize) -> Option<Mark> {
        let mut start = None;
        loop {
            let c = self.char();
            if is_break_or_end(c) {
                if self.mark.index >= seen || self.skip_line().is_none() {
                    return start;
                }
            } else {
                if self.mark.index >= seen && start.is_none() {
                    start = Some(self.mark);
                }
                _ = self.skip();
            }
        }
    }

    fn scan_line_comment(&mut self, token: Mark) {
        if self.newlines > 0 {
            return;
        }
        let peek = (0..MAX_LOOKAHEAD).find(|peek| !is_blank(self.char_after(*peek)));
        let Some(peek) = peek.filter(|peek| self.char_after(*peek) == '#') else {
            return;
        };
        if let Some(start) = self.read_comment(self.mark.index + peek) {
            self.comments.push(Comment {
                token,
                start,
                is_line: true,
                ..Comment::default()
            });
        }
    }

    fn scan_comments(&mut self, scan: Mark) {
        let mut last = self.queue.iter().rev();
        let mut token = last.next();
        if token.is_some_and(|token| token.kind == Kind::FlowEntry) {
            token = last.next().or(token);
        }
        let follows_value = token.is_some_and(|token| token.kind == Kind::Value);
        let mut comment = Comment {
            scan,
            token: token.map_or_default(|token| token.start),
            ..Comment::default()
        };
        let next_indent = self.indent.unwrap_or(0);
        let mut recent_empty = false;
        let mut first_empty = self.newlines <= 1;
        let mut line = self.mark.line;
        let mut column = self.mark.column;
        let mut has_text = false;
        let foot_line = (scan.line > 0).then(|| {
            let extra = usize::from(self.newlines == 0 && self.mark.column > 1);
            (self.mark.line + 1 + extra).saturating_sub(self.newlines)
        });
        let mut peek = 0;
        while peek < MAX_LOOKAHEAD {
            column += 1;
            let c = self.char_after(peek);
            if is_blank(c) {
                peek += 1;
                continue;
            }
            let here = Mark {
                index: self.mark.index + peek,
                line,
                column,
            };
            let closes_flow = self.flow_level > 0 && matches!(c, ']' | '}');
            if closes_flow || is_break_or_end(c) {
                let dedented = comment.start.column < next_indent + 1;
                let is_foot = closes_flow
                    || (!recent_empty
                        && first_empty
                        && ((Some(comment.start.line) == foot_line && !follows_value) || dedented));
                if is_foot && has_text {
                    if dedented {
                        comment.token = comment.start;
                    }
                    self.comments.push(Comment {
                        end: here,
                        ..comment
                    });
                    comment.scan = here;
                    comment.token = here;
                    has_text = false;
                }
                if !is_break(c) {
                    break;
                }
                first_empty = false;
                recent_empty = true;
                column = 0;
                line += 1;
                peek += 1;
                continue;
            }
            if has_text && column < next_indent + 1 && column != comment.start.column {
                self.comments.push(Comment {
                    end: here,
                    ..comment
                });
                comment.scan = here;
                comment.token = here;
                has_text = false;
            }
            if c != '#' {
                break;
            }
            if !has_text {
                comment.start = here;
            }
            has_text = true;
            recent_empty = false;
            _ = self.read_comment(here.index);
            peek = 1;
            column = 0;
            line = self.mark.line;
        }
        if has_text {
            let end = Mark {
                index: (self.mark.index + peek).saturating_sub(1),
                line,
                column,
            };
            self.comments.push(Comment {
                token: comment.start,
                end,
                is_head: true,
                ..comment
            });
        }
    }
}
