use crate::budget::Budget;
use crate::builder::{Builder, Leaves, Marker, Output};
use crate::kind::{
    BAD_CHARACTER, DOT, IDENTIFIER, KDOC, KDOC_CODE_BLOCK_TEXT, KDOC_CODE_SPAN_TEXT, KDOC_END,
    KDOC_LEADING_ASTERISK, KDOC_LPAR, KDOC_MARKDOWN_ESCAPED_CHAR, KDOC_MARKDOWN_LINK, KDOC_NAME,
    KDOC_RPAR, KDOC_SECTION, KDOC_START, KDOC_TAG, KDOC_TAG_NAME, KDOC_TEXT, Kind, KindSet,
    LBRACKET, RBRACKET, WHITE_SPACE,
};
use crate::lexer::{HARD_KEYWORDS, is_java_letter, quoted_name_end, run_length};
use crate::tree::{Node, Tree};

const MERGED: KindSet = KindSet::new(&[
    KDOC_CODE_BLOCK_TEXT,
    KDOC_CODE_SPAN_TEXT,
    KDOC_TEXT,
    WHITE_SPACE,
]);

const REFERENCE_TAGS: [&str; 6] = ["throws", "exception", "param", "see", "property", "sample"];

const SECTION_TAGS: [&str; 2] = ["constructor", "property"];

fn is_tag(text: &str, names: &[&str]) -> bool {
    let name = text.strip_prefix('@').unwrap_or(text);
    names.iter().any(|known| name.eq_ignore_ascii_case(known))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    LineBeginning,
    ContentsBeginning,
    TagBeginning,
    TagTextBeginning,
    Contents,
    CodeBlock,
    CodeBlockLineBeginning,
    CodeBlockContentsBeginning,
    IndentedCodeBlock,
    CodeSpanContents,
    CodeSpanLineBeginning,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    None,
    Paragraph,
    Code,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LinePosition {
    AfterNewline,
    AfterAsterisk,
    InContent,
}

struct Lexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    position: usize,
    state: State,
    line_breaks: usize,
    fence_char: u8,
    fence_length: usize,
    last_block: Block,
    unmatched: Vec<(usize, usize)>,
    limits: Budget,
}

const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | 0x0c)
}

fn is_java_whitespace(c: char) -> bool {
    match c {
        '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}' => false,
        '\u{1c}'..='\u{1f}' => true,
        _ => c.is_whitespace(),
    }
}

impl<'a> Lexer<'a> {
    const fn new(text: &'a str, limits: Budget) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            position: 0,
            state: State::ContentsBeginning,
            line_breaks: 0,
            fence_char: 0,
            fence_length: 0,
            last_block: Block::None,
            unmatched: Vec::new(),
            limits,
        }
    }

    fn byte(&self, position: usize) -> u8 {
        self.bytes.get(position).copied().unwrap_or(0)
    }

    fn char_at(&self, position: usize) -> Option<char> {
        self.text.get(position..)?.chars().next()
    }

    fn char_length(&self, position: usize) -> usize {
        self.char_at(position).map_or(1, char::len_utf8)
    }

    const fn begin(&mut self, state: State) {
        self.line_breaks = match state {
            State::LineBeginning | State::CodeBlockLineBeginning => self.line_breaks + 1,
            _ => 0,
        };
        self.state = state;
    }

    fn spaces(&self, position: usize) -> usize {
        self.bytes
            .iter()
            .skip(position)
            .take_while(|byte| is_space(**byte))
            .count()
    }

    fn plain_identifier_end(&self, position: usize) -> Option<usize> {
        let mut end = position;
        for c in self.text.get(position..)?.chars() {
            if !(is_java_letter(c) || end > position && c.is_ascii_digit()) {
                break;
            }
            end += c.len_utf8();
        }
        (end > position).then_some(end)
    }

    fn identifier_end(&self, position: usize) -> Option<usize> {
        if self.byte(position) != b'`' {
            return self.plain_identifier_end(position);
        }
        quoted_name_end(self.bytes, position)
    }

    fn qualified_name_end(&self, position: usize) -> Option<usize> {
        let mut end = self.identifier_end(position)?;
        while self.byte(end) == b'.' {
            end = self.identifier_end(end + 1).unwrap_or(end + 1);
        }
        Some(end)
    }

    fn code_link_end(&self, position: usize) -> Option<usize> {
        if self.byte(position) != b'[' {
            return None;
        }
        let end = self.qualified_name_end(position + 1)?;
        (self.byte(end) == b']').then_some(end + 1)
    }

    fn next(&mut self) -> Option<(Kind, usize, usize)> {
        if self.position >= self.bytes.len() {
            return None;
        }
        let start = self.position;
        let (kind, length) = if start == 0 {
            (KDOC_START, 3)
        } else {
            self.token()
        };
        self.position = (start + length).min(self.bytes.len());
        Some((kind, start, self.position))
    }

    fn token(&mut self) -> (Kind, usize) {
        let start = self.position;
        let byte = self.byte(start);
        if byte == b'*' {
            let asterisks = run_length(self.bytes, start, b'*');
            if self.byte(start + asterisks) == b'/' {
                return (self.closing_kind(start + asterisks + 1), asterisks + 1);
            }
            if let Some(state) = self.after_asterisks() {
                if state == State::CodeSpanContents {
                    self.begin(state);
                } else {
                    self.state = state;
                }
                return (KDOC_LEADING_ASTERISK, asterisks);
            }
        }
        match self.state {
            State::LineBeginning | State::ContentsBeginning | State::Contents => {
                self.contents(byte)
            }
            State::TagBeginning | State::TagTextBeginning => self.tag(byte),
            State::CodeSpanContents => self.code_span(byte),
            State::CodeSpanLineBeginning => {
                if is_space(byte) {
                    (WHITE_SPACE, self.spaces(start))
                } else {
                    self.last_block = Block::Paragraph;
                    (BAD_CHARACTER, self.char_length(start))
                }
            }
            State::CodeBlock
            | State::CodeBlockLineBeginning
            | State::CodeBlockContentsBeginning
            | State::IndentedCodeBlock => self.code_block(byte),
        }
    }

    const fn closing_kind(&self, end: usize) -> Kind {
        if end == self.bytes.len() {
            return KDOC_END;
        }
        match self.state {
            State::CodeSpanContents => KDOC_CODE_SPAN_TEXT,
            State::IndentedCodeBlock | State::CodeBlockContentsBeginning | State::CodeBlock => {
                KDOC_CODE_BLOCK_TEXT
            }
            _ => KDOC_TEXT,
        }
    }

    const fn after_asterisks(&self) -> Option<State> {
        match self.state {
            State::LineBeginning => Some(State::ContentsBeginning),
            State::CodeBlockLineBeginning => Some(State::CodeBlockContentsBeginning),
            State::CodeSpanLineBeginning => Some(State::CodeSpanContents),
            _ => None,
        }
    }

    fn contents(&mut self, byte: u8) -> (Kind, usize) {
        let start = self.position;
        match byte {
            b'\n' | b'\r' => {
                self.begin(State::LineBeginning);
                return (WHITE_SPACE, 1);
            }
            b' ' | b'\t' | 0x0c => return self.content_spaces(),
            b'@' if self.state == State::ContentsBeginning => {
                if let Some(end) = self.plain_identifier_end(start + 1) {
                    return self.tag_name(end);
                }
            }
            b'`' | b'~' => {
                if self.state == State::ContentsBeginning
                    && let Some(length) = self.opening_fence(byte)
                {
                    return (KDOC_TEXT, length);
                }
                if byte == b'`' && self.state != State::LineBeginning {
                    return self.backticks();
                }
            }
            _ => {}
        }
        self.last_block = Block::Paragraph;
        let token = match byte {
            b'\\' if self.byte(start + 1).is_ascii_punctuation() => (KDOC_MARKDOWN_ESCAPED_CHAR, 2),
            b'(' => (KDOC_LPAR, 1),
            b')' => (KDOC_RPAR, 1),
            b'[' => self
                .code_link_end(start)
                .filter(|end| *end < self.bytes.len() && !matches!(self.byte(*end), b'(' | b'['))
                .map_or((KDOC_TEXT, 1), |end| (KDOC_MARKDOWN_LINK, end - start)),
            _ => (KDOC_TEXT, self.char_length(start)),
        };
        self.begin(State::Contents);
        token
    }

    fn content_spaces(&mut self) -> (Kind, usize) {
        let start = self.position;
        let length = self.spaces(start);
        match self.state {
            State::LineBeginning => return (WHITE_SPACE, length),
            State::ContentsBeginning => {
                let wide = length >= 4
                    || self.byte(start) == b'\t'
                    || self.byte(start + length - 1) == b'\t';
                if wide && (self.last_block != Block::Paragraph || self.line_breaks >= 2) {
                    self.state = State::IndentedCodeBlock;
                    self.last_block = Block::Code;
                    return (KDOC_CODE_BLOCK_TEXT, length);
                }
            }
            _ => {}
        }
        (KDOC_TEXT, length)
    }

    fn tag_name(&mut self, end: usize) -> (Kind, usize) {
        let start = self.position;
        self.last_block = Block::Paragraph;
        let state = match self.text.get(start..end) {
            Some(name) if is_tag(name, &REFERENCE_TAGS) => State::TagBeginning,
            _ => State::TagTextBeginning,
        };
        self.begin(state);
        (KDOC_TAG_NAME, end - start)
    }

    fn opening_fence(&mut self, byte: u8) -> Option<usize> {
        let start = self.position;
        let length = run_length(self.bytes, start, byte);
        if length < 3 {
            return None;
        }
        let end = self.bytes.iter().skip(start + length).position(|current| {
            matches!(current, b'\n' | b'\r') || (byte == b'`' && *current == b'`')
        })?;
        if self.byte(start + length + end) == b'`' {
            return None;
        }
        self.last_block = Block::Code;
        self.fence_char = byte;
        self.fence_length = length;
        self.begin(State::CodeBlockLineBeginning);
        Some(length + end)
    }

    fn backticks(&mut self) -> (Kind, usize) {
        let length = run_length(self.bytes, self.position, b'`');
        if self.position + length == self.bytes.len() {
            return (BAD_CHARACTER, length);
        }
        self.fence_char = b'`';
        self.fence_length = length;
        if self.has_closing_backticks(self.position + length, length) {
            self.begin(State::CodeSpanContents);
        }
        (KDOC_TEXT, length)
    }

    fn has_closing_backticks(&mut self, from: usize, length: usize) -> bool {
        if self
            .unmatched
            .iter()
            .any(|(known, until)| *known == length && from < *until)
        {
            return false;
        }
        let mut position = from;
        let mut line = LinePosition::InContent;
        while position < self.bytes.len() && self.limits.step(|| 0).is_ok() {
            let byte = self.byte(position);
            if byte == b'\n' {
                if line != LinePosition::InContent {
                    break;
                }
                line = LinePosition::AfterNewline;
                position += 1;
            } else if byte == b'*' && line == LinePosition::AfterNewline {
                position += run_length(self.bytes, position, b'*');
                if self.byte(position) == b'/' {
                    break;
                }
                line = LinePosition::AfterAsterisk;
            } else if byte == b'`' {
                let count = run_length(self.bytes, position, b'`');
                if count == length {
                    return true;
                }
                position += count;
                line = LinePosition::InContent;
            } else {
                if !self.char_at(position).is_some_and(is_java_whitespace) {
                    line = LinePosition::InContent;
                }
                position += self.char_length(position);
            }
        }
        self.unmatched.push((length, position));
        false
    }

    fn tag(&mut self, byte: u8) -> (Kind, usize) {
        let start = self.position;
        if matches!(byte, b'\n' | b'\r') {
            self.begin(State::LineBeginning);
            return (WHITE_SPACE, 1);
        }
        if is_space(byte) {
            return (WHITE_SPACE, self.spaces(start));
        }
        let naming = self.state == State::TagBeginning;
        let link = self.code_link_end(start);
        let name = if naming {
            link.or_else(|| self.qualified_name_end(start))
        } else {
            link
        };
        if let Some(end) = name {
            self.begin(if naming {
                State::TagTextBeginning
            } else {
                State::Contents
            });
            return (KDOC_MARKDOWN_LINK, end - start);
        }
        if byte == b'`' && !naming {
            return self.backticks();
        }
        self.begin(State::Contents);
        (KDOC_TEXT, self.char_length(start))
    }

    fn code_span(&mut self, byte: u8) -> (Kind, usize) {
        let start = self.position;
        match byte {
            b'\n' | b'\r' => {
                self.begin(State::CodeSpanLineBeginning);
                (WHITE_SPACE, 1)
            }
            b'`' => {
                let length = run_length(self.bytes, start, b'`');
                if start + length == self.bytes.len() {
                    (BAD_CHARACTER, length)
                } else if length == self.fence_length && self.fence_char == b'`' {
                    self.close_fence();
                    (KDOC_TEXT, length)
                } else {
                    (KDOC_CODE_SPAN_TEXT, length)
                }
            }
            _ => (KDOC_CODE_SPAN_TEXT, self.char_length(start)),
        }
    }

    const fn close_fence(&mut self) {
        self.fence_char = 0;
        self.fence_length = 0;
        self.begin(State::Contents);
    }

    fn code_block(&mut self, byte: u8) -> (Kind, usize) {
        let start = self.position;
        let indented = self.state == State::IndentedCodeBlock;
        if matches!(byte, b'\n' | b'\r') {
            self.begin(if indented {
                State::LineBeginning
            } else {
                State::CodeBlockLineBeginning
            });
            return (WHITE_SPACE, 1);
        }
        if is_space(byte) {
            let kind = if self.state == State::CodeBlockLineBeginning {
                WHITE_SPACE
            } else {
                KDOC_CODE_BLOCK_TEXT
            };
            return (kind, self.spaces(start));
        }
        let beginning = matches!(
            self.state,
            State::CodeBlockLineBeginning | State::CodeBlockContentsBeginning
        );
        if beginning && matches!(byte, b'`' | b'~') {
            let length = run_length(self.bytes, start, byte);
            let end = start + length;
            if self.byte(end + self.spaces(end)) == b'\n' {
                if length == self.fence_length && byte == self.fence_char {
                    self.close_fence();
                    return (KDOC_TEXT, length);
                }
                return (KDOC_CODE_BLOCK_TEXT, length);
            }
        }
        self.begin(if indented {
            State::IndentedCodeBlock
        } else {
            State::CodeBlock
        });
        (KDOC_CODE_BLOCK_TEXT, self.char_length(start))
    }
}

fn is_code_fence(text: &str) -> bool {
    text.len() >= 3
        && ['`', '~']
            .iter()
            .any(|fence| text.chars().all(|c| c == *fence))
}

struct Plain;

impl Leaves for Plain {
    fn leaf(&mut self, tree: &mut Tree, kind: Kind, (start, end): (usize, usize)) -> Node {
        tree.new_source_leaf(kind, start, end)
    }
}

struct Links<'b, 'a> {
    builder: &'b mut Builder<'a>,
}

impl Leaves for Links<'_, '_> {
    fn leaf(&mut self, tree: &mut Tree, kind: Kind, (start, end): (usize, usize)) -> Node {
        if kind == KDOC_MARKDOWN_LINK {
            parse_link(self.builder, tree, (start, end))
        } else {
            tree.new_source_leaf(kind, start, end)
        }
    }
}

pub struct Documentation<'a> {
    comment: Builder<'a>,
    link: Builder<'a>,
}

impl<'a> Documentation<'a> {
    pub fn new(text: &'a str, limits: Budget) -> Self {
        Self {
            comment: Builder::new(text, limits),
            link: Builder::new(text, limits),
        }
    }

    pub fn report(&mut self, limits: &mut Budget) {
        let _ = limits.join(self.comment.limits());
        let _ = limits.join(self.link.limits());
    }

    pub fn parse(&mut self, tree: &mut Tree, (start, end): (usize, usize)) -> Node {
        let builder = &mut self.comment;
        tokenize(builder, start, end);
        builder.start(false);
        parse_comment(builder);
        let mut leaves = Links {
            builder: &mut self.link,
        };
        build(builder, tree, KDOC, &mut leaves)
    }
}

fn build<L: Leaves>(
    builder: &mut Builder<'_>,
    tree: &mut Tree,
    kind: Kind,
    leaves: &mut L,
) -> Node {
    let node = tree.new_composite(kind);
    let mut frame = builder.frame(node, (0, 0));
    let mut stack = Vec::new();
    let mut out = Output {
        tree,
        stack: &mut stack,
        leaves,
    };
    while builder.bind(&mut frame, &mut out).is_some() {}
    if builder.has_failed() {
        tree.crash();
    }
    node
}

fn tokenize(builder: &mut Builder<'_>, start: usize, end: usize) {
    let text = builder.slice(start, end);
    let mut lexer = Lexer::new(text, *builder.limits());
    let tokens = &mut builder.tokens;
    tokens.clear();
    let mut next = lexer.next();
    while let Some((mut kind, token, _)) = next
        && lexer.limits.step(|| tokens.memory()).is_ok()
    {
        next = lexer.next();
        if let Some((following, from, to)) = next
            && kind == KDOC_CODE_BLOCK_TEXT
            && following == KDOC_TEXT
            && text.get(from..to).is_some_and(is_code_fence)
        {
            kind = KDOC_TEXT;
            next = lexer.next();
        } else if MERGED.contains(kind) {
            while next.is_some_and(|(following, _, _)| following == kind) {
                next = lexer.next();
            }
        }
        tokens.push(kind, start + token);
    }
    tokens.finish(end);
    *builder.limits() = lexer.limits;
}

fn parse_comment(builder: &mut Builder<'_>) {
    let root = builder.mark();
    if builder.kind() == KDOC_START {
        builder.advance();
    }
    let mut section = Some(builder.mark());
    while !builder.eof() {
        match builder.kind() {
            KDOC_TAG_NAME => section = parse_tag(builder, section),
            KDOC_END => {
                if let Some(marker) = section.take() {
                    builder.done(marker, KDOC_SECTION);
                }
                builder.advance();
            }
            _ => builder.advance(),
        }
    }
    if let Some(marker) = section {
        builder.done(marker, KDOC_SECTION);
    }
    builder.done(root, KDOC);
}

fn parse_tag(builder: &mut Builder<'_>, mut section: Option<Marker>) -> Option<Marker> {
    if is_tag(builder.current_text(), &SECTION_TAGS)
        && let Some(marker) = section
    {
        builder.done(marker, KDOC_SECTION);
        section = Some(builder.mark());
    }
    let tag = builder.mark();
    builder.advance();
    while !builder.eof() && !at_end_of_tag(builder) {
        builder.advance();
    }
    builder.done(tag, KDOC_TAG);
    section
}

fn at_end_of_tag(builder: &mut Builder<'_>) -> bool {
    match builder.kind() {
        KDOC_END => true,
        KDOC_LEADING_ASTERISK => {
            let steps = 1 + usize::from(builder.look_ahead(1) == KDOC_TEXT);
            builder.look_ahead(steps) == KDOC_TAG_NAME
        }
        _ => false,
    }
}

fn parse_link(builder: &mut Builder<'_>, tree: &mut Tree, (start, end): (usize, usize)) -> Node {
    builder.tokens.clear();
    builder.lex(start, end);
    builder.start(false);
    let root = builder.mark();
    let bracket = builder.kind() == LBRACKET;
    if bracket {
        builder.advance();
    }
    parse_qualified_name(builder);
    if bracket {
        if !builder.eof() && builder.kind() != RBRACKET {
            builder.error("Closing bracket expected");
            while !builder.eof() && builder.kind() != RBRACKET {
                builder.advance();
            }
        }
        if builder.kind() == RBRACKET {
            builder.advance();
        }
    } else if !builder.eof() {
        builder.error("Expression expected");
        while !builder.eof() {
            builder.advance();
        }
    }
    builder.done(root, KDOC_MARKDOWN_LINK);
    build(builder, tree, KDOC_MARKDOWN_LINK, &mut Plain)
}

fn parse_qualified_name(builder: &mut Builder<'_>) {
    let mut marker = builder.mark();
    loop {
        let kind = builder.kind();
        if kind != IDENTIFIER && !HARD_KEYWORDS.contains(kind) {
            builder.drop(marker);
            builder.error("Identifier expected");
            break;
        }
        builder.advance();
        builder.done(marker, KDOC_NAME);
        if builder.kind() != DOT {
            break;
        }
        marker = builder.precede(marker);
        builder.advance();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_comments_are_split_at_whole_characters() {
        for text in [
            "/**",
            "/***",
            "/**\u{e9}",
            "/** \\\u{e9}",
            "/** @\u{e9}",
            "/** @param",
            "/** @see `\u{e9}",
            "/** [\u{e9}.`\u{1f600}",
            "/** [\u{e9}",
            "/** `\u{e9}",
            "/** `\u{e9}\n * \u{1f600}\n*",
            "/** ```\u{e9}",
            "/** ```\n\u{e9}\n\u{1f600}```\r\n",
            "/** ~~~\n * ~~~\u{e9}",
            "/**\n\n\t\u{e9}\n\t",
            "/**\u{c}\u{85}\u{2028}",
        ] {
            let mut lexer = Lexer::new(text, crate::budget::Budget::default());
            let mut expected = 0;
            while let Some((_, start, end)) = lexer.next() {
                assert_eq!(start, expected, "{text:?}");
                assert!(end > start && text.is_char_boundary(end), "{text:?} {end}");
                expected = end;
            }
            assert_eq!(expected, text.len(), "{text:?}");
        }
    }
}
