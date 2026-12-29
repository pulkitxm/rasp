use crate::HandlebarsError;
use crate::syntax::{Mustache, Statement, StatementKind};
use crate::text::is_tag_space;
use crate::tree::{
    Attribute, BlockNode, Element, MustacheComment, Node, NodeKind, Part, Value, is_void_tag,
};

type Built<T> = Result<T, HandlebarsError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    BeforeData,
    Data,
    TagOpen,
    TagName,
    EndTagOpen,
    EndTagName,
    Markup,
    Doctype,
    Comment,
    BeforeAttributeName,
    AttributeName,
    AfterAttributeName,
    BeforeAttributeValue,
    DoubleQuoted,
    SingleQuoted,
    Unquoted,
    AfterQuoted,
    SelfClosing,
}

impl State {
    const fn describe(self) -> &'static str {
        match self {
            Self::BeforeData | Self::Data => "text",
            Self::TagOpen | Self::TagName => "a start tag",
            Self::EndTagOpen | Self::EndTagName => "an end tag",
            Self::Markup | Self::Doctype => "a declaration",
            Self::Comment => "a comment",
            _ => "the attributes of a tag",
        }
    }
}

#[derive(Debug, Default)]
struct OpenAttribute<'a> {
    name: String,
    start: usize,
    value_start: usize,
    text: Option<String>,
    parts: Vec<Part<'a>>,
    is_quoted: bool,
    is_dynamic: bool,
}

#[derive(Debug)]
struct Tag<'a> {
    element: Element<'a>,
    is_end: bool,
    start: usize,
}

struct Frame<'a> {
    element: Option<(Element<'a>, usize)>,
    children: Vec<Node<'a>>,
}

struct Builder<'a> {
    source: &'a str,
    state: State,
    raw_text: Option<&'static str>,
    opened_at: usize,
    text_start: usize,
    tag: Option<Tag<'a>>,
    attribute: OpenAttribute<'a>,
    params_are_open: bool,
    stack: Vec<Frame<'a>>,
    max_depth: usize,
}

struct Chunk<'a> {
    text: &'a str,
    base: usize,
    at: usize,
}

impl<'a> Chunk<'a> {
    fn rest(&self) -> &'a str {
        self.text.get(self.at..).unwrap_or_default()
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    const fn offset(&self) -> usize {
        self.base + self.at
    }

    const fn skip(&mut self, c: char) {
        self.at += c.len_utf8();
    }
}

pub(crate) fn build<'a>(
    source: &'a str,
    statements: Vec<Statement<'a>>,
    max_depth: usize,
) -> Built<Vec<Node<'a>>> {
    let mut builder = Builder {
        source,
        state: State::BeforeData,
        raw_text: None,
        opened_at: 0,
        text_start: 0,
        tag: None,
        attribute: OpenAttribute::default(),
        params_are_open: false,
        stack: Vec::new(),
        max_depth,
    };
    builder.program(statements, source.len())
}

fn fail<T>(message: impl Into<String>, at: usize) -> Built<T> {
    Err(HandlebarsError::new(message, at))
}

const fn is_forbidden_in_params(c: char) -> bool {
    matches!(
        c,
        '!' | '"' | '#' | '%'..='+' | '.' | '/' | ';'..='>' | '@' | '['..='^' | '`' | '{'..='~'
    )
}

impl<'a> Builder<'a> {
    fn push(&mut self, frame: Frame<'a>, at: usize) -> Built<()> {
        if self.stack.len() > self.max_depth {
            return Err(HandlebarsError::too_deep(at));
        }
        self.stack.push(frame);
        Ok(())
    }

    fn append(&mut self, kind: NodeKind<'a>, start: usize, end: usize) {
        if let Some(frame) = self.stack.last_mut() {
            frame.children.push(Node { kind, start, end });
        }
    }

    fn program(&mut self, statements: Vec<Statement<'a>>, end: usize) -> Built<Vec<Node<'a>>> {
        let start = statements.first().map_or(end, |statement| statement.start);
        let frame = Frame {
            element: None,
            children: Vec::new(),
        };
        self.push(frame, start)?;
        for statement in statements {
            self.statement(statement)?;
        }
        if !matches!(self.state, State::BeforeData | State::Data) {
            let place = self.state.describe();
            return fail(format!("The end of {place} is missing"), self.opened_at);
        }
        let Some(frame) = self.stack.pop() else {
            return Ok(Vec::new());
        };
        if let Some((element, start)) = frame.element {
            return fail(format!("Unclosed element `{}`", element.tag), start);
        }
        Ok(frame.children)
    }

    fn statement(&mut self, statement: Statement<'a>) -> Built<()> {
        let Statement { kind, start, end } = statement;
        if self.state == State::Comment && !matches!(kind, StatementKind::Content(_)) {
            return Ok(());
        }
        match kind {
            StatementKind::Content(text) => self.content(text, start),
            StatementKind::Comment { value, strip } => {
                let comment = MustacheComment { value, strip };
                match self.state {
                    State::BeforeAttributeName | State::AfterAttributeName => {
                        let tag = self.start_tag("Handlebars comments", start)?;
                        tag.element.comments.push((start, comment));
                    }
                    State::BeforeData | State::Data => {
                        self.append(NodeKind::MustacheComment(comment), start, end);
                    }
                    state => {
                        let place = state.describe();
                        return fail(format!("A Handlebars comment cannot be in {place}"), start);
                    }
                }
                Ok(())
            }
            StatementKind::Mustache(mustache) => self.mustache(mustache, start, end),
            StatementKind::Block(block) => {
                if !matches!(self.state, State::BeforeData | State::Data) {
                    return fail(
                        "A block may only be used inside an HTML element or another block",
                        start,
                    );
                }
                let program = self.program(block.program.body, end)?;
                let inverse = match block.inverse {
                    Some(inverse) => Some(self.program(inverse.body, end)?),
                    None => None,
                };
                let node = BlockNode {
                    call: block.call,
                    block_params: block.program.block_params,
                    program,
                    inverse,
                    open_strip: block.open_strip,
                    inverse_strip: block.inverse_strip,
                    close_strip: block.close_strip,
                };
                self.append(NodeKind::Block(Box::new(node)), start, end);
                Ok(())
            }
        }
    }

    fn start_tag(&mut self, what: &str, at: usize) -> Built<&mut Tag<'a>> {
        match &mut self.tag {
            Some(tag) if !tag.is_end => Ok(tag),
            _ => fail(format!("An end tag cannot contain {what}"), at),
        }
    }

    fn mustache(&mut self, mustache: Mustache<'a>, start: usize, end: usize) -> Built<()> {
        if self.params_are_open {
            return fail("A mustache cannot follow block parameters", start);
        }
        match self.state {
            State::BeforeData | State::Data => {
                self.append(NodeKind::Mustache(mustache), start, end);
            }
            State::BeforeAttributeName | State::SelfClosing | State::AfterQuoted => {
                self.modifier(mustache, start)?;
            }
            State::AttributeName | State::AfterAttributeName => {
                _ = self.start_tag("mustaches", start)?;
                self.begin_value(false, start);
                self.finish_value(start)?;
                self.modifier(mustache, start)?;
            }
            State::BeforeAttributeValue => {
                self.begin_value(false, start);
                self.dynamic_part(mustache);
                self.state = State::Unquoted;
            }
            State::DoubleQuoted | State::SingleQuoted | State::Unquoted => {
                self.dynamic_part(mustache);
            }
            state => {
                let place = state.describe();
                return fail(format!("A mustache cannot be in {place}"), start);
            }
        }
        Ok(())
    }

    fn modifier(&mut self, mustache: Mustache<'a>, start: usize) -> Built<()> {
        if mustache.call.path.is_literal() {
            return fail("A literal is not a valid modifier", start);
        }
        if mustache.trusting || mustache.strip.any() {
            return fail("A modifier cannot have `~` or triple braces", start);
        }
        let tag = self.start_tag("mustaches", start)?;
        tag.element.modifiers.push((start, mustache.call));
        self.state = State::BeforeAttributeName;
        Ok(())
    }

    fn dynamic_part(&mut self, mustache: Mustache<'a>) {
        let attribute = &mut self.attribute;
        if let Some(text) = attribute.text.take() {
            attribute.parts.push(Part::Text(text));
        }
        attribute.is_dynamic = true;
        attribute.parts.push(Part::Mustache(mustache));
    }

    fn begin_attribute(&mut self, at: usize) {
        self.attribute = OpenAttribute {
            start: at,
            value_start: at,
            ..OpenAttribute::default()
        };
    }

    const fn begin_value(&mut self, is_quoted: bool, at: usize) {
        self.attribute.is_quoted = is_quoted;
        self.attribute.value_start = at;
    }

    fn finish_value(&mut self, at: usize) -> Built<()> {
        let mut attribute = std::mem::take(&mut self.attribute);
        let start = attribute.start;
        if let Some(text) = attribute.text.take() {
            attribute.parts.push(Part::Text(text));
        }
        let is_bare = !attribute.is_quoted && !attribute.is_dynamic && attribute.parts.is_empty();
        if is_bare && attribute.name.starts_with('|') {
            return fail("Block parameters must come after the `as` keyword", start);
        }
        let value = if attribute.is_quoted && attribute.is_dynamic {
            Value::Concat(attribute.parts)
        } else {
            let mut parts = attribute.parts.into_iter();
            match (parts.next(), parts.next()) {
                (Some(Part::Mustache(mustache)), None) => Value::Mustache(mustache),
                (Some(Part::Text(text)), None) => Value::Text(text),
                (None, _) if attribute.value_start == at => Value::None,
                (None, _) => Value::Text(String::new()),
                _ => {
                    return fail(
                        "An unquoted attribute value must be a string or a mustache",
                        start,
                    );
                }
            }
        };
        let tag = self.start_tag("attributes", start)?;
        tag.element.attributes.push(Attribute {
            name: attribute.name,
            value,
            start,
        });
        Ok(())
    }

    fn value_text(&mut self, text: &str) {
        if !text.is_empty() {
            self.attribute.text.get_or_insert_default().push_str(text);
        }
    }

    fn finish_tag(&mut self, end: usize) -> Built<()> {
        self.state = State::BeforeData;
        self.params_are_open = false;
        let Some(tag) = self.tag.take() else {
            return Ok(());
        };
        if tag.is_end {
            return self.close(&tag.element.tag, tag.start, end);
        }
        let element = tag.element;
        if element.tag == ":" {
            return fail("A named block must have a name", tag.start);
        }
        let is_alone = element.self_closing || is_void_tag(&element.tag);
        if is_alone {
            if self.stack.len() > self.max_depth {
                return Err(HandlebarsError::too_deep(tag.start));
            }
            self.append(NodeKind::Element(Box::new(element)), tag.start, end);
            return Ok(());
        }
        let frame = Frame {
            element: Some((element, tag.start)),
            children: Vec::new(),
        };
        self.push(frame, tag.start)
    }

    fn close(&mut self, name: &str, start: usize, end: usize) -> Built<()> {
        if is_void_tag(name) {
            return fail(format!("<{name}> elements do not need end tags"), start);
        }
        let Some((mut element, opened_at)) =
            self.stack.last_mut().and_then(|frame| frame.element.take())
        else {
            return fail(format!("Closing tag </{name}> without an open tag"), start);
        };
        if element.tag != name {
            let open = &element.tag;
            return fail(
                format!("Closing tag </{name}> did not match last open tag <{open}>"),
                start,
            );
        }
        if let Some(frame) = self.stack.pop() {
            element.children = frame.children;
        }
        self.append(NodeKind::Element(Box::new(element)), opened_at, end);
        Ok(())
    }

    fn set_raw_text(&mut self) {
        let name = self.tag.as_ref().map(|tag| tag.element.tag.as_str());
        self.raw_text = match name {
            Some("title") => Some("</title>"),
            Some("style") => Some("</style>"),
            Some("script") => Some("</script>"),
            _ => None,
        };
    }

    fn content(&mut self, text: &'a str, base: usize) -> Built<()> {
        let mut chunk = Chunk { text, base, at: 0 };
        while let Some(c) = chunk.peek() {
            self.step(&mut chunk, c)?;
        }
        if self.state == State::Data {
            self.finish_text(chunk.offset());
        }
        Ok(())
    }

    fn finish_text(&mut self, end: usize) {
        let start = self.text_start;
        let text = self.source.get(start..end).unwrap_or_default();
        self.append(NodeKind::Text(text), start, end);
        self.state = State::BeforeData;
    }

    fn opens_a_tag(&self, chunk: &Chunk<'a>) -> bool {
        self.raw_text
            .is_none_or(|end| chunk.rest().starts_with(end))
    }

    fn data(&mut self, chunk: &mut Chunk<'a>) {
        if self.state == State::BeforeData {
            self.text_start = chunk.offset();
        }
        while let Some(found) = memchr::memchr(b'<', chunk.rest().as_bytes()) {
            chunk.at += found;
            if self.opens_a_tag(chunk) {
                if self.text_start < chunk.offset() {
                    self.finish_text(chunk.offset());
                }
                self.state = State::TagOpen;
                self.opened_at = chunk.offset();
                chunk.at += 1;
                return;
            }
            self.state = State::Data;
            chunk.at += 1;
        }
        chunk.at = chunk.text.len();
        self.state = State::Data;
    }

    fn begin_tag(&mut self, is_end: bool) {
        self.tag = Some(Tag {
            element: Element::default(),
            is_end,
            start: self.opened_at,
        });
        self.raw_text = None;
    }

    fn push_name(&mut self, c: char) {
        if let Some(tag) = &mut self.tag {
            tag.element.tag.push(c);
        }
    }

    fn step(&mut self, chunk: &mut Chunk<'a>, c: char) -> Built<()> {
        match self.state {
            State::BeforeData | State::Data => self.data(chunk),
            State::TagOpen => {
                chunk.skip(c);
                match c {
                    '!' => self.state = State::Markup,
                    '/' => self.state = State::EndTagOpen,
                    _ if is_tag_space(c) => {
                        return fail("Unexpected space after `<`", self.opened_at);
                    }
                    _ => {
                        self.begin_tag(false);
                        self.push_name(c);
                        self.state = State::TagName;
                    }
                }
            }
            State::EndTagOpen => {
                chunk.skip(c);
                if !is_tag_space(c) {
                    self.begin_tag(true);
                    self.push_name(c);
                    self.state = State::EndTagName;
                }
            }
            State::Markup => {
                let rest = chunk.rest();
                if rest.starts_with("--") {
                    chunk.at += 2;
                    self.state = State::Comment;
                } else if rest
                    .get(.."DOCTYPE".len())
                    .is_some_and(|word| word.eq_ignore_ascii_case("DOCTYPE"))
                {
                    self.state = State::Doctype;
                } else {
                    return fail("Unknown declaration", self.opened_at);
                }
            }
            State::Doctype => {
                let Some(end) = chunk.rest().find('>') else {
                    chunk.at = chunk.text.len();
                    return Ok(());
                };
                chunk.at += end + 1;
                let end = chunk.offset();
                let text = self.source.get(self.opened_at..end).unwrap_or_default();
                self.append(NodeKind::Doctype(text), self.opened_at, end);
                self.state = State::BeforeData;
            }
            State::Comment => self.comment(chunk),
            State::TagName | State::EndTagName => self.tag_name(chunk, c)?,
            State::SelfClosing => {
                if c != '>' {
                    self.state = State::BeforeAttributeName;
                    return Ok(());
                }
                chunk.skip(c);
                let tag = self.start_tag("a `/`", self.opened_at)?;
                tag.element.self_closing = true;
                self.finish_tag(chunk.offset())?;
            }
            _ => self.attribute(chunk, c)?,
        }
        Ok(())
    }

    fn attribute(&mut self, chunk: &mut Chunk<'a>, c: char) -> Built<()> {
        let at = chunk.offset();
        match self.state {
            State::BeforeAttributeName => match c {
                _ if is_tag_space(c) => chunk.skip(c),
                '/' => {
                    chunk.skip(c);
                    self.state = State::SelfClosing;
                }
                '>' => {
                    chunk.skip(c);
                    self.finish_tag(chunk.offset())?;
                }
                '=' => return fail("An attribute name cannot start with `=`", at),
                _ => {
                    self.begin_attribute(at);
                    self.state = State::AttributeName;
                }
            },
            State::AttributeName => self.attribute_name(chunk, c)?,
            State::AfterAttributeName => match c {
                _ if is_tag_space(c) => chunk.skip(c),
                '=' => {
                    chunk.skip(c);
                    self.state = State::BeforeAttributeValue;
                }
                _ => {
                    self.begin_value(false, at);
                    self.finish_value(at)?;
                    match c {
                        '/' | '>' => self.after_value(chunk, c)?,
                        _ => {
                            self.begin_attribute(at);
                            self.state = State::AttributeName;
                            self.named(chunk, c)?;
                        }
                    }
                }
            },
            State::BeforeAttributeValue => match c {
                _ if is_tag_space(c) => chunk.skip(c),
                '"' | '\'' => {
                    self.begin_value(true, at);
                    chunk.skip(c);
                    self.state = if c == '"' {
                        State::DoubleQuoted
                    } else {
                        State::SingleQuoted
                    };
                }
                '>' => {
                    self.begin_value(false, at);
                    self.finish_value(at)?;
                    self.after_value(chunk, c)?;
                }
                _ => {
                    self.begin_value(false, at);
                    self.state = State::Unquoted;
                    chunk.skip(c);
                    self.value_text(c.encode_utf8(&mut [0; 4]));
                }
            },
            State::DoubleQuoted | State::SingleQuoted => {
                let quote = if self.state == State::DoubleQuoted {
                    '"'
                } else {
                    '\''
                };
                let rest = chunk.rest();
                let Some(end) = rest.find(quote) else {
                    self.value_text(rest);
                    chunk.at = chunk.text.len();
                    return Ok(());
                };
                self.value_text(rest.get(..end).unwrap_or_default());
                chunk.at += end + 1;
                self.finish_value(chunk.offset())?;
                self.state = State::AfterQuoted;
            }
            State::Unquoted => {
                let rest = chunk.rest();
                let end = rest
                    .find(|c| is_tag_space(c) || matches!(c, '/' | '>'))
                    .unwrap_or(rest.len());
                self.value_text(rest.get(..end).unwrap_or_default());
                chunk.at += end;
                if let Some(c) = chunk.peek() {
                    self.finish_value(chunk.offset())?;
                    self.after_value(chunk, c)?;
                }
            }
            State::AfterQuoted => self.after_value(chunk, c)?,
            _ => {}
        }
        Ok(())
    }

    fn comment(&mut self, chunk: &mut Chunk<'a>) {
        let inner_start = self.opened_at + "<!--".len();
        let inner = |end: usize| self.source.get(inner_start..end).unwrap_or_default();
        let mut found = None;
        let bytes = chunk.rest().as_bytes();
        for close in memchr::memchr_iter(b'>', bytes) {
            let end = chunk.offset() + close;
            let text = inner(end);
            let is_short = matches!(text, "" | "-");
            if is_short || text.ends_with("--") {
                found = Some((close, end, if is_short { "" } else { text }));
                break;
            }
        }
        let Some((close, end, text)) = found else {
            chunk.at = chunk.text.len();
            return;
        };
        chunk.at += close + 1;
        let value = text.strip_suffix("--").unwrap_or(text);
        self.append(NodeKind::Comment(value), self.opened_at, end + 1);
        self.state = State::BeforeData;
    }

    fn tag_name(&mut self, chunk: &mut Chunk<'a>, c: char) -> Built<()> {
        let is_end = self.state == State::EndTagName;
        chunk.skip(c);
        if is_tag_space(c) || matches!(c, '/' | '>') {
            if !is_end {
                self.set_raw_text();
            }
            match c {
                '/' => self.state = State::SelfClosing,
                '>' => self.finish_tag(chunk.offset())?,
                _ => self.state = State::BeforeAttributeName,
            }
        } else {
            self.push_name(c);
        }
        Ok(())
    }

    fn after_value(&mut self, chunk: &mut Chunk<'a>, c: char) -> Built<()> {
        self.state = State::BeforeAttributeName;
        match c {
            '/' => {
                chunk.skip(c);
                self.state = State::SelfClosing;
            }
            '>' => {
                chunk.skip(c);
                self.finish_tag(chunk.offset())?;
            }
            _ if is_tag_space(c) => chunk.skip(c),
            _ => {}
        }
        Ok(())
    }

    fn attribute_name(&mut self, chunk: &mut Chunk<'a>, c: char) -> Built<()> {
        let at = chunk.offset();
        match c {
            _ if is_tag_space(c) => {
                chunk.skip(c);
                self.state = State::AfterAttributeName;
            }
            '=' => {
                chunk.skip(c);
                self.state = State::BeforeAttributeValue;
            }
            '/' | '>' => {
                self.begin_value(false, at);
                self.finish_value(at)?;
                self.after_value(chunk, c)?;
            }
            '"' | '\'' | '<' => {
                return fail(format!("`{c}` cannot be in an attribute name"), at);
            }
            _ => self.named(chunk, c)?,
        }
        Ok(())
    }

    fn named(&mut self, chunk: &mut Chunk<'a>, c: char) -> Built<()> {
        chunk.skip(c);
        self.attribute.name.push(c);
        if self.attribute.name == "as" {
            self.block_params(chunk)?;
        }
        Ok(())
    }

    fn block_params(&mut self, chunk: &mut Chunk<'a>) -> Built<()> {
        let as_start = self.attribute.start;
        let rest = chunk.rest();
        if rest.starts_with('|') {
            return fail(
                "Block parameters need a space between `as` and `|`",
                as_start,
            );
        }
        let pipe = rest.trim_start_matches(is_tag_space);
        if pipe.len() == rest.len() {
            return Ok(());
        }
        chunk.at += rest.len() - pipe.len();
        self.state = State::AfterAttributeName;
        let Some(params) = pipe.strip_prefix('|') else {
            return Ok(());
        };
        self.state = State::BeforeAttributeName;
        let Some(end) = params.find(['|', '>', '/']) else {
            return fail("Block parameters must be closed with `|`", as_start);
        };
        if !params.get(end..).is_some_and(|end| end.starts_with('|')) {
            return fail("Block parameters must be closed with `|`", as_start);
        }
        let names = params.get(..end).unwrap_or_default();
        let names: Vec<String> = names
            .split(is_tag_space)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        if names.is_empty() {
            return fail("The list of block parameters is empty", as_start);
        }
        if let Some(name) = names
            .iter()
            .find(|name| *name == "this" || name.contains(is_forbidden_in_params))
        {
            return fail(format!("`{name}` is not a valid block parameter"), as_start);
        }
        let tag = self.start_tag("block parameters", as_start)?;
        tag.element.block_params.extend(names);
        chunk.at += end + 2;
        let rest = chunk.rest();
        let after = rest.trim_start_matches(is_tag_space);
        chunk.at += rest.len() - after.len();
        if after.is_empty() {
            self.params_are_open = true;
        } else if !after.starts_with(['>', '/']) {
            return fail("Block parameters must be the last part of a tag", as_start);
        }
        Ok(())
    }
}
