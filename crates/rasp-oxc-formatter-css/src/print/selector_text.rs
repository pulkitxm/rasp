//! Ports Prettier's `parseSelector` and the `selector-*` cases of `genericPrint` for selectors kept as text.
//! The parser follows postcss-selector-parser, see `LICENSE-postcss-selector-parser`.

use cow_utils::CowUtils;
use smallvec::SmallVec;

use oxc_allocator::Allocator;
use oxc_formatter_core::{
    arena_cow_str,
    builders::{
        group, hard_line_break, indent, soft_line_break, soft_line_break_or_space, space, text,
    },
    write,
};

use crate::print::{CssFormatter, format_with, selector::SelectorListStyle, value};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Space,
    Combinator,
    Comma,
    Open,
    Close,
    Colon,
    Str,
    Word,
    AtWord,
    Star,
    Nesting,
    Attribute,
}

#[derive(Clone, Copy)]
pub(super) enum Node<'a> {
    Tag(&'a str),
    Class(&'a str),
    Id(&'a str),
    Raw(&'a str),
    Attribute(&'a str),
    Combinator(&'a str),
    Pseudo(&'a str, Option<SelectorNodes<'a>>),
}

pub(super) type SelectorNodes<'a> = &'a [&'a [Node<'a>]];

type Tokens = SmallVec<[(Token, usize, usize); 24]>;

fn tokenize(source: &str) -> Option<Tokens> {
    let bytes = source.as_bytes();
    let mut tokens = Tokens::new();
    let mut start = 0;
    while let Some(&byte) = bytes.get(start) {
        let scan = |from: usize, is_end: fn(u8) -> bool| {
            bytes[from..].iter().position(|&byte| is_end(byte)).map_or(bytes.len(), |at| from + at)
        };
        let (token, end) = match byte {
            b' ' | b'\n' | b'\t' | b'\r' | 0x0c => (
                Token::Space,
                scan(start, |byte| !matches!(byte, b' ' | b'\n' | b'\t' | b'\r' | 0x0c)),
            ),
            b'+' | b'>' | b'~' => {
                (Token::Combinator, scan(start, |byte| !matches!(byte, b'+' | b'>' | b'~')))
            }
            b',' => (Token::Comma, start + 1),
            b'(' => (Token::Open, start + 1),
            b')' => (Token::Close, start + 1),
            b':' => (Token::Colon, start + 1),
            b'*' => (Token::Star, start + 1),
            b'&' => (Token::Nesting, start + 1),
            b'"' | b'\'' => {
                let length = bytes[start + 1..].iter().position(|&end| end == byte)?;
                (Token::Str, start + length + 2)
            }
            b'[' => {
                let mut end = start + 1;
                let mut quote = None;
                while quote.is_some() || bytes.get(end) != Some(&b']') {
                    let byte = *bytes.get(end)?;
                    if quote == Some(byte) {
                        quote = None;
                    } else if quote.is_none() && matches!(byte, b'"' | b'\'') {
                        quote = Some(byte);
                    }
                    end += 1;
                }
                (Token::Attribute, end + 1)
            }
            b'@' => (
                Token::AtWord,
                scan(start + 1, |byte| {
                    matches!(
                        byte,
                        b' ' | b'\n'
                            | b'\t'
                            | b'\r'
                            | b'{'
                            | b'('
                            | b')'
                            | b'\''
                            | b'"'
                            | b';'
                            | b'/'
                    )
                }),
            ),
            b'\\' | b'|' | b';' | b']' => return None,
            _ => (
                Token::Word,
                scan(start + 1, |byte| {
                    matches!(
                        byte,
                        b' ' | b'\n'
                            | b'\t'
                            | b'\r'
                            | b'('
                            | b')'
                            | b'*'
                            | b':'
                            | b';'
                            | b'@'
                            | b'!'
                            | b'&'
                            | b'\''
                            | b'"'
                            | b'+'
                            | b'|'
                            | b'~'
                            | b'>'
                            | b','
                            | b'['
                            | b']'
                            | b'\\'
                    )
                }),
            ),
        };
        if source.get(start..end)?.contains('\\') {
            return None;
        }
        tokens.push((token, start, end));
        start = end;
    }
    Some(tokens)
}

struct Parser<'a> {
    allocator: &'a Allocator,
    source: &'a str,
    tokens: Tokens,
    position: usize,
}

impl<'a> Parser<'a> {
    fn kind(&self, position: usize) -> Option<Token> {
        self.tokens.get(position).map(|token| token.0)
    }

    fn text(&self, position: usize) -> &'a str {
        self.tokens.get(position).map_or("", |&(_, start, end)| &self.source[start..end])
    }

    fn selectors(&mut self, is_nested: bool) -> Option<SelectorNodes<'a>> {
        let mut selectors: Vec<&'a [Node<'a>]> = Vec::new();
        let mut nodes = Vec::new();
        while let Some(token) = self.kind(self.position) {
            match token {
                Token::Space => {
                    let is_edge = nodes.is_empty()
                        || matches!(
                            self.kind(self.position + 1),
                            None | Some(Token::Comma | Token::Close)
                        );
                    if is_edge {
                        self.position += 1;
                    } else {
                        nodes.push(self.combinator()?);
                    }
                }
                Token::Combinator => nodes.push(self.combinator()?),
                Token::Comma => {
                    self.position += 1;
                    self.kind(self.position)?;
                    selectors.push(self.allocator.alloc_slice_copy(&nodes));
                    nodes.clear();
                }
                Token::Open => self.parentheses(&mut nodes)?,
                Token::Close if is_nested => {
                    self.position += 1;
                    return Some(self.finish(selectors, &nodes));
                }
                Token::Close => return None,
                Token::Colon => self.pseudo(&mut nodes)?,
                Token::Str | Token::Star | Token::Nesting => {
                    nodes.push(Node::Raw(self.text(self.position)));
                    self.position += 1;
                }
                Token::Attribute => {
                    nodes.push(Node::Attribute(self.text(self.position)));
                    self.position += 1;
                }
                Token::Word | Token::AtWord => {
                    let start = self.tokens[self.position].1;
                    self.position += 1;
                    while self.kind(self.position) == Some(Token::Word) {
                        self.position += 1;
                    }
                    let end = self.tokens[self.position - 1].2;
                    push_word(self.source.get(start..end)?, &mut nodes);
                }
            }
        }
        (!is_nested).then(|| self.finish(selectors, &nodes))
    }

    fn finish(&self, mut selectors: Vec<&'a [Node<'a>]>, nodes: &[Node<'a>]) -> SelectorNodes<'a> {
        selectors.push(self.allocator.alloc_slice_copy(nodes));
        self.allocator.alloc_slice_copy(&selectors)
    }

    fn combinator(&mut self) -> Option<Node<'a>> {
        let mut combinator = None;
        let mut gap = " ";
        while let Some(token @ (Token::Space | Token::Combinator)) = self.kind(self.position) {
            if token == Token::Space {
                gap = self.text(self.position);
            } else if combinator.replace(self.text(self.position)).is_some() {
                return None;
            }
            self.position += 1;
        }
        if combinator.is_some() && self.kind(self.position) == Some(Token::Open) {
            return None;
        }
        Some(Node::Combinator(combinator.unwrap_or(gap)))
    }

    fn parentheses(&mut self, nodes: &mut Vec<Node<'a>>) -> Option<()> {
        let start = self.tokens.get(self.position)?.1;
        let last = nodes.last_mut()?;
        if let Node::Pseudo(_, arguments @ None) = last {
            self.position += 1;
            *arguments = Some(self.selectors(true)?);
            return Some(());
        }
        let mut depth = 0usize;
        loop {
            match self.kind(self.position)? {
                Token::Open => depth += 1,
                Token::Close => depth -= 1,
                _ => {}
            }
            self.position += 1;
            if depth == 0 {
                break;
            }
        }
        let end = self.tokens.get(self.position - 1)?.2;
        let (Node::Tag(value)
        | Node::Class(value)
        | Node::Id(value)
        | Node::Raw(value)
        | Node::Combinator(value)) = last
        else {
            return None;
        };
        *value = self.source.get(start.checked_sub(value.len())?..end)?;
        Some(())
    }

    fn pseudo(&mut self, nodes: &mut Vec<Node<'a>>) -> Option<()> {
        let start = self.tokens.get(self.position)?.1;
        while self.kind(self.position) == Some(Token::Colon) {
            self.position += 1;
        }
        let &(Token::Word, from, end) = self.tokens.get(self.position)? else {
            return None;
        };
        self.position += 1;
        let split = word_starts(&self.source[from..end]).find(|&at| at > 0);
        let Some(split) = split else {
            nodes.push(Node::Pseudo(&self.source[start..end], None));
            return Some(());
        };
        if self.kind(self.position) == Some(Token::Open) {
            return None;
        }
        nodes.push(Node::Pseudo(&self.source[start..from + split], None));
        push_word(&self.source[from + split..end], nodes);
        Some(())
    }
}

fn word_starts(word: &str) -> impl Iterator<Item = usize> {
    let bytes = word.as_bytes();
    (0..bytes.len()).filter(|&at| {
        at == 0 || bytes[at] == b'.' || bytes[at] == b'#' && bytes.get(at + 1) != Some(&b'{')
    })
}

fn push_word<'a>(word: &'a str, nodes: &mut Vec<Node<'a>>) {
    let mut starts = word_starts(word).peekable();
    while let Some(start) = starts.next() {
        let piece = &word[start..starts.peek().copied().unwrap_or(word.len())];
        nodes.push(if let Some(name) = piece.strip_prefix('.') {
            Node::Class(name)
        } else if piece.starts_with('#') && !piece.starts_with("#{") {
            Node::Id(&piece[1..])
        } else {
            Node::Tag(piece)
        });
    }
}

pub(super) fn parse<'a>(source: &'a str, allocator: &'a Allocator) -> Option<SelectorNodes<'a>> {
    if memchr::memchr(b'`', source.as_bytes()).is_some() {
        return None;
    }
    let tokens = tokenize(source)?;
    Parser { allocator, source, tokens, position: 0 }.selectors(false)
}

pub(super) fn write_parsed_list<'a>(
    selectors: SelectorNodes<'a>,
    style: SelectorListStyle,
    f: &mut CssFormatter<'_, 'a>,
) {
    let body = format_with(|f: &mut CssFormatter<'_, 'a>| {
        for (i, nodes) in selectors.iter().enumerate() {
            if i > 0 {
                write!(f, ",");
                match style {
                    SelectorListStyle::Hard => write!(f, hard_line_break()),
                    SelectorListStyle::Line => write!(f, soft_line_break_or_space()),
                }
            }
            write_nodes(nodes, false, f);
        }
    });
    write!(f, group(&body));
}

pub(super) fn write_arguments<'a>(raw: &'a str, f: &mut CssFormatter<'_, 'a>) {
    if let Some(selectors) = parse(raw, f.allocator()) {
        for (i, nodes) in selectors.iter().enumerate() {
            if i > 0 {
                write!(f, [",", soft_line_break_or_space()]);
            }
            write_nodes(nodes, false, f);
        }
        return;
    }
    let raw = raw.trim_ascii();
    if raw.contains(|c: char| {
        c.is_ascii_whitespace() || !(c.is_alphanumeric() || "-_\\*,".contains(c))
    }) {
        write!(f, text(raw));
        return;
    }
    for (i, name) in raw.split(',').enumerate() {
        if i > 0 {
            write!(f, [",", soft_line_break_or_space()]);
        }
        write!(f, text(name));
    }
}

fn write_nodes<'a>(nodes: &[Node<'a>], is_nth: bool, f: &mut CssFormatter<'_, 'a>) {
    let body = format_with(|f: &mut CssFormatter<'_, 'a>| {
        for (i, node) in nodes.iter().enumerate() {
            match node {
                Node::Combinator(combinator) => {
                    write_combinator(combinator, i == 0, i + 1 == nodes.len(), is_nth, f);
                }
                Node::Tag(value) if i > 0 && matches!(nodes[i - 1], Node::Raw("&")) => {
                    write!(f, text(value));
                }
                _ => write_node(node, f),
            }
        }
    });
    if nodes.len() > 2 {
        write!(f, group(&indent(&body)));
    } else {
        write!(f, group(&body));
    }
}

fn write_combinator<'a>(
    combinator: &'a str,
    is_first: bool,
    is_last: bool,
    is_nth: bool,
    f: &mut CssFormatter<'_, 'a>,
) {
    if matches!(combinator, "+" | ">" | "~" | ">>>") {
        if !is_first {
            write!(f, soft_line_break_or_space());
        }
        write!(f, text(combinator));
        if !(is_last || is_first && is_nth && combinator == "+") {
            write!(f, space());
        }
        return;
    }
    let value = combinator.trim_ascii();
    if value.is_empty() || value.starts_with('(') {
        write!(f, soft_line_break_or_space());
    }
    if !value.is_empty() {
        value::write_adjusted_verbatim(value, f);
    }
}

fn write_numbers<'a>(value: &'a str, f: &mut CssFormatter<'_, 'a>) {
    let mut rest = value;
    while let Some(start) = rest.find(['"', '\'']) {
        let Some(length) = rest[start + 1..].find(&rest[start..=start]) else {
            break;
        };
        let end = start + length + 2;
        if start > 0 {
            value::write_adjusted_verbatim(&rest[..start], f);
        }
        write!(f, text(&rest[start..end]));
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        value::write_adjusted_verbatim(rest, f);
    }
}

fn write_node<'a>(node: &Node<'a>, f: &mut CssFormatter<'_, 'a>) {
    match node {
        Node::Tag(value) => write_numbers(value, f),
        Node::Raw(value) => {
            if value.starts_with(['"', '\'']) {
                value::write_adjusted_verbatim(value, f);
            } else {
                write!(f, text(value));
            }
        }
        Node::Combinator(value) => value::write_adjusted_verbatim(value, f),
        Node::Class(value) => {
            write!(f, ".");
            if !value.is_empty() {
                value::write_adjusted_verbatim(value, f);
            }
        }
        Node::Id(value) => {
            write!(f, "#");
            if !value.is_empty() {
                write!(f, text(value));
            }
        }
        Node::Attribute(value) => write_attribute(value, f),
        Node::Pseudo(name, arguments) => {
            if name.contains(['$', '@', '#']) {
                write!(f, text(name));
            } else {
                let lower = name.cow_to_ascii_lowercase();
                write!(f, text(arena_cow_str(&lower, f)));
            }
            let Some(selectors) = arguments else { return };
            let is_nth = name.get(..5).is_some_and(|start| start.eq_ignore_ascii_case(":nth-"));
            let body = format_with(|f: &mut CssFormatter<'_, 'a>| {
                write!(f, soft_line_break());
                for (i, nodes) in selectors.iter().enumerate() {
                    if i > 0 {
                        write!(f, [",", soft_line_break_or_space()]);
                    }
                    write_nodes(nodes, is_nth, f);
                }
            });
            let parens = format_with(|f: &mut CssFormatter<'_, 'a>| {
                write!(f, ["(", indent(&body), soft_line_break(), ")"]);
            });
            write!(f, group(&parens));
        }
    }
}

fn write_attribute<'a>(attribute: &'a str, f: &mut CssFormatter<'_, 'a>) {
    let inner = &attribute[1..attribute.len() - 1];
    write!(f, "[");
    if let Some(equals) = inner.find('=') {
        let is_long = inner[..equals].ends_with(['*', '~', '^', '$', '|']);
        let (name, rest) = inner.split_at(equals - usize::from(is_long));
        let (operator, value) = rest.split_at(usize::from(is_long) + 1);
        let value = value.trim_ascii();
        let (value, flag) = value
            .rsplit_once(|c: char| c.is_ascii_whitespace())
            .filter(|(_, flag)| flag.len() == 1 && flag.bytes().all(|b| b.is_ascii_alphabetic()))
            .unwrap_or((value, ""));
        let value = value.trim_ascii_end();
        write!(f, [text(name.trim_ascii()), text(operator)]);
        if value.contains(['"', '\'']) {
            value::write_adjusted_verbatim(value, f);
        } else if !value.is_empty() {
            let quote = f.options().quote_style.as_str();
            write!(f, [text(quote), text(value), text(quote)]);
        }
        if !flag.is_empty() {
            write!(f, [space(), text(flag)]);
        }
    } else {
        write!(f, text(inner.trim_ascii()));
    }
    write!(f, "]");
}
