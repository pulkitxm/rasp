use crate::javadoc::{Indents, closes_fence, fence_marker, markdown_references};
use crate::parser::MAX_DEPTH;
use crate::text::{is_identifier_part, is_identifier_start, is_java_whitespace, lines};
use crate::token::Keyword;
use std::collections::HashSet;

const INLINE_TAG: char = '\u{fffc}';

pub fn collect(text: &str, used: &mut HashSet<String>) -> bool {
    let markdown = text.starts_with("///");
    let content = if markdown {
        markdown_content(text)
    } else {
        block_content(text)
    };
    let mut scanner = Scanner {
        text: &content,
        at: 0,
        markdown,
        indents: Indents::default(),
        names: Vec::new(),
        no_tag_at: HashSet::new(),
        comment_is_open: false,
        depth: 0,
        is_too_deep: false,
    };
    scanner.content(End::Block { line_start: true });
    while scanner.peek().is_some() {
        scanner.block_tag();
    }
    used.extend(scanner.names);
    !scanner.is_too_deep
}

fn block_content(text: &str) -> String {
    let body = text.strip_prefix("/**").unwrap_or(text);
    let body = body.strip_suffix("*/").unwrap_or(body);
    let mut out = String::with_capacity(body.len());
    for (at, line) in lines(body).enumerate() {
        let line = line.trim_end_matches(['\n', '\r']);
        if at > 0 {
            out.push('\n');
            out.push_str(
                line.trim_start_matches(is_java_whitespace)
                    .trim_start_matches('*'),
            );
        } else {
            out.push_str(line.trim_start_matches('*'));
        }
    }
    out
}

fn markdown_content(text: &str) -> String {
    let content: Vec<&str> = lines(text)
        .map(|line| {
            let line = line.trim_matches(is_java_whitespace);
            line.strip_prefix("///").unwrap_or(line)
        })
        .collect();
    let common = content
        .iter()
        .filter(|line| !is_blank(line))
        .map(|line| indent(line))
        .min()
        .unwrap_or(0);
    let mut out = String::with_capacity(text.len());
    for line in content {
        out.push_str(line.get(common..).unwrap_or_default());
        out.push('\n');
    }
    out
}

fn is_blank(line: &str) -> bool {
    line.trim_matches(is_java_whitespace).is_empty()
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Block { line_start: bool },
    Brace,
}

struct Scanner<'t> {
    text: &'t str,
    at: usize,
    markdown: bool,
    indents: Indents,
    names: Vec<String>,
    no_tag_at: HashSet<usize>,
    comment_is_open: bool,
    depth: u32,
    is_too_deep: bool,
}

impl<'t> Scanner<'t> {
    fn rest(&self) -> &'t str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn eat(&mut self, expected: &str) -> bool {
        let found = self.rest().starts_with(expected);
        self.at += if found { expected.len() } else { 0 };
        found
    }

    fn take(&mut self, accept: impl Fn(char) -> bool) -> &'t str {
        let rest = self.rest();
        let end = rest.find(|c| !accept(c)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    fn skip_space(&mut self) -> &'t str {
        self.take(is_java_whitespace)
    }

    fn skip_past(&mut self, end: &str) -> bool {
        let found = self.rest().find(end);
        self.at += found.map_or(0, |at| at + end.len());
        found.is_some()
    }

    fn skip_rest(&mut self) {
        self.at = self.text.len();
    }

    fn tag_name(&mut self) -> &'t str {
        self.take(|c| is_identifier_part(c) || matches!(c, '.' | '-' | ':'))
    }

    fn identifier(&mut self) -> bool {
        self.peek().is_some_and(is_identifier_start) && !self.take(is_identifier_part).is_empty()
    }

    fn content(&mut self, end: End) {
        let known = self.names.len();
        let mut line_start = end == End::Block { line_start: true };
        let mut depth = 0_usize;
        let mut plain = String::new();
        let mut closed = end != End::Brace;
        if line_start && self.markdown {
            self.skip_code(true);
        }
        while let Some(c) = self.peek() {
            let start = self.at;
            match c {
                '@' if line_start && end != End::Brace => break,
                '\n' => {
                    let after_blank = line_start;
                    line_start = true;
                    self.at += 1;
                    if self.markdown {
                        self.skip_code(after_blank);
                    }
                    plain.push_str(&self.text[start..self.at]);
                    continue;
                }
                '{' if self.rest().starts_with("{@") => {
                    self.inline_tag();
                    plain.push(INLINE_TAG);
                    line_start = false;
                    continue;
                }
                '}' if end == End::Brace && depth == 0 => {
                    self.at += 1;
                    closed = true;
                    break;
                }
                '<' if !self.markdown => self.html(),
                '`' if self.markdown => self.code_span(),
                _ => {
                    depth = match c {
                        '{' => depth + 1,
                        '}' => depth.saturating_sub(1),
                        _ => depth,
                    };
                    self.at += c.len_utf8();
                }
            }
            line_start &= c == ' ' || (!self.markdown && is_java_whitespace(c));
            plain.push_str(&self.text[start..self.at]);
        }
        if !closed {
            self.names.truncate(known);
        } else if self.markdown {
            let plain = if end == (End::Block { line_start: true }) {
                &plain
            } else {
                plain.trim_start_matches(' ')
            };
            markdown_references(plain, |label| {
                if label.contains(INLINE_TAG) {
                    return;
                }
                let label = label.trim_matches(is_java_whitespace);
                let label = &label[..reference_end(label, false)];
                self.names
                    .extend(parse_reference(label, true).unwrap_or_default());
            });
        }
    }

    fn skip_code(&mut self, mut after_blank: bool) {
        while let Some(line) = lines(self.rest()).next() {
            if is_blank(line) {
                if !after_blank {
                    return;
                }
                self.at += line.len();
                continue;
            }
            let Some(content) = self.indents.content(line, after_blank) else {
                self.at += line.len();
                continue;
            };
            let Some(open) = fence_marker(line[content..].trim_end()) else {
                return;
            };
            self.at += line.len();
            while let Some(line) = lines(self.rest()).next() {
                self.at += line.len();
                if closes_fence(line, open) {
                    break;
                }
            }
            after_blank = false;
        }
    }

    fn code_span(&mut self) {
        let ticks = self.take(|c| c == '`').len();
        let mut offset = 0;
        for line in lines(self.rest()) {
            if offset > 0 && is_blank(line) {
                return;
            }
            let mut at = 0;
            while let Some(found) = line[at..].find('`') {
                let rest = &line[at + found..];
                let run = rest.len() - rest.trim_start_matches('`').len();
                at += found + run;
                if run == ticks {
                    self.at += offset + at;
                    return;
                }
            }
            offset += line.len();
        }
    }

    fn html(&mut self) {
        let (at, known) = (self.at, self.names.len());
        if self.no_tag_at.contains(&at) {
            self.at += 1;
            return;
        }
        if self.eat("<![CDATA[") {
            if !self.skip_past("]]>") {
                self.skip_rest();
            }
            return;
        }
        let skipped = if self.eat("<!--") {
            self.comment_is_open = self.comment_is_open || !self.skip_past("-->");
            !self.comment_is_open
        } else if self.eat("<!DOCTYPE") {
            self.skip_past(">")
        } else {
            self.at += 1;
            self.start_tag()
        };
        if !skipped && !self.is_too_deep {
            self.names.truncate(known);
            self.at = at + 1;
            self.no_tag_at.insert(at);
        }
    }

    fn start_tag(&mut self) -> bool {
        if !self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            return false;
        }
        self.take(|c| c.is_ascii_alphanumeric());
        loop {
            self.skip_space();
            if self.eat("/>") || self.eat(">") {
                return true;
            }
            if !self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                return false;
            }
            self.take(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'));
            self.skip_space();
            if self.eat("=") && !self.attribute_value() {
                return false;
            }
        }
    }

    fn attribute_value(&mut self) -> bool {
        self.skip_space();
        let quote = self.peek().filter(|c| matches!(c, '"' | '\''));
        self.at += usize::from(quote.is_some());
        while let Some(c) = self.peek() {
            if quote == Some(c) {
                self.at += 1;
                return true;
            }
            if quote.is_none() && (is_java_whitespace(c) || matches!(c, '>' | '"' | '\'' | '<')) {
                return true;
            }
            if self.rest().starts_with("{@") {
                self.inline_tag();
            } else {
                self.at += c.len_utf8();
            }
        }
        false
    }

    fn inline_tag(&mut self) {
        if self.depth >= MAX_DEPTH {
            self.is_too_deep = true;
            self.skip_rest();
            return;
        }
        self.depth += 1;
        self.tag_in_braces();
        self.depth -= 1;
    }

    fn tag_in_braces(&mut self) {
        self.at += 2;
        let known = self.names.len();
        match self.tag_name() {
            "" => {}
            "link" | "linkplain" => {
                self.skip_space();
                if self.eat("}") {
                    return;
                }
                if self.reference(true, true) {
                    self.content(End::Brace);
                }
            }
            "inheritDoc" => {
                self.skip_space();
                if self.eat("}") {
                    return;
                }
                if self.reference(true, false) && !self.closes() {
                    self.names.truncate(known);
                    self.skip_past("}");
                }
            }
            "value" => self.value(),
            "summary" | "return" => self.content(End::Brace),
            "index" => {
                self.skip_space();
                if self.eat("\"") {
                    if !self.skip_past("\"") {
                        self.skip_rest();
                    }
                } else if self.peek() == Some('{') {
                    self.skip_past("}");
                    return;
                } else {
                    self.take(|c| !is_java_whitespace(c) && c != '}');
                }
                self.content(End::Brace);
            }
            "snippet" => self.snippet(),
            _ => self.skip_braces(),
        }
    }

    fn closes(&mut self) -> bool {
        self.skip_space();
        self.eat("}")
    }

    fn skip_braces(&mut self) {
        let mut depth = 0_usize;
        for (at, c) in self.rest().char_indices() {
            match c {
                '{' => depth += 1,
                '}' if depth == 0 => {
                    self.at += at + 1;
                    return;
                }
                '}' => depth -= 1,
                _ => {}
            }
        }
        self.skip_rest();
    }

    fn value(&mut self) {
        let known = self.names.len();
        self.skip_space();
        let has_format = matches!(self.peek(), Some('%' | '"'));
        if has_format {
            self.take(|c| !is_java_whitespace(c) && c != '}');
            self.skip_space();
        }
        if self.eat("}") {
            return;
        }
        let end = reference_end(self.rest(), true);
        let has_member = self.rest()[..end].contains('#');
        if self.reference(true, true) && !(self.closes() && has_member) {
            self.names.truncate(known);
            self.at += self.peek().map_or(0, char::len_utf8);
        }
    }

    fn snippet(&mut self) {
        let start = self.at;
        loop {
            self.skip_space();
            if self.eat("}") {
                return;
            }
            if self.eat(":") {
                let space = self.take(|c| is_java_whitespace(c) && c != '\n');
                if self.eat("\n") {
                    self.skip_braces();
                } else {
                    self.at -= space.len();
                }
                return;
            }
            if !self.identifier() {
                self.at = start;
                return;
            }
            self.take(|c| is_identifier_part(c) || c == '-');
            self.skip_space();
            if self.eat("=") && !self.snippet_value() {
                self.at = start;
                return;
            }
        }
    }

    fn snippet_value(&mut self) -> bool {
        self.skip_space();
        if matches!(self.peek(), Some('"' | '\'')) {
            return self.attribute_value();
        }
        self.take(|c| !is_java_whitespace(c) && !matches!(c, ':' | '}'));
        true
    }

    fn reference(&mut self, inline: bool, with_member: bool) -> bool {
        let rest = self.rest();
        let end = reference_end(rest, inline);
        self.at += end;
        let Some(names) = parse_reference(&rest[..end], with_member) else {
            return false;
        };
        self.names.extend(names);
        true
    }

    fn block_tag(&mut self) {
        let known = self.names.len();
        self.at += 1;
        if !self.block_head() {
            self.content(End::Block { line_start: false });
            self.names.truncate(known);
        }
    }

    fn block_head(&mut self) -> bool {
        if !self.peek().is_some_and(is_identifier_start) {
            return false;
        }
        let name = self.tag_name();
        let end = End::Block { line_start: false };
        if !matches!(
            name,
            "see" | "throws" | "exception" | "uses" | "provides" | "serialField" | "param"
        ) {
            if INLINE_ONLY.contains(&name) {
                self.skip_rest();
            }
            self.content(end);
            return true;
        }
        if self.skip_space().contains('\n') && self.peek() == Some('@') {
            return true;
        }
        let valid = match name {
            "see" if self.peek() == Some('<') => true,
            "see" if self.eat("\"") => {
                self.skip_past("\"");
                let space = self.skip_space();
                return match self.peek() {
                    None => true,
                    Some('@') => space.contains('\n'),
                    Some(_) => false,
                };
            }
            "see" => self.reference(false, true),
            "param" => {
                let is_type = self.eat("<");
                self.identifier() && (!is_type || self.eat(">"))
            }
            "serialField" => {
                self.identifier() && {
                    let space = self.skip_space();
                    if space.contains('\n') && self.peek() == Some('@') {
                        return true;
                    }
                    self.reference(false, false)
                }
            }
            _ => self.reference(false, false),
        };
        if valid {
            self.content(end);
        }
        valid
    }
}

const INLINE_ONLY: [&str; 11] = [
    "code",
    "docRoot",
    "index",
    "inheritDoc",
    "link",
    "linkplain",
    "literal",
    "snippet",
    "summary",
    "systemProperty",
    "value",
];

fn reference_end(text: &str, inline: bool) -> usize {
    let mut depth = 0_i32;
    text.char_indices()
        .find(|(_, c)| {
            match c {
                '(' | '<' => depth += 1,
                ')' | '>' => depth -= 1,
                '}' => return inline,
                _ => return depth == 0 && is_java_whitespace(*c),
            }
            false
        })
        .map_or(text.len(), |(at, _)| at)
}

fn is_keyword(text: &str) -> bool {
    Keyword::parse(text).is_some() || matches!(text, "true" | "false" | "null" | "_")
}

fn is_name(text: &str) -> bool {
    text.starts_with(is_identifier_start)
        && text.chars().all(is_identifier_part)
        && !is_keyword(text)
}

pub fn parse_reference(text: &str, with_member: bool) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let (qualifier, member) = match text.split_once('#') {
        Some((qualifier, member)) => (qualifier, Some(member)),
        None => match text.find('(') {
            Some(at) if !text[..at].contains('.') => ("", Some(text)),
            _ => (text, None),
        },
    };
    if member.is_some() && !with_member {
        return None;
    }
    let qualifier = qualifier
        .rsplit_once('/')
        .map_or(qualifier, |(_, name)| name);
    if !qualifier.is_empty() {
        let mut types = Types::new(qualifier, &mut names);
        types.type_name()?;
        types.finish()?;
    }
    let Some(member) = member else {
        return Some(names);
    };
    if member.starts_with('#') {
        return Some(names);
    }
    let member = member.trim_matches(is_java_whitespace);
    let (name, params) = match member.split_once('(') {
        Some((name, params)) => (name, params.strip_suffix(')')?),
        None => (member, ""),
    };
    if !is_name(name.trim_matches(is_java_whitespace)) {
        return None;
    }
    if !params.trim_matches(is_java_whitespace).is_empty() {
        let mut types = Types::new(params, &mut names);
        loop {
            types.type_name()?;
            types.eat("...");
            types.identifier();
            if !types.eat(",") {
                break;
            }
        }
        types.finish()?;
    }
    Some(names)
}

struct Types<'t, 'n> {
    rest: &'t str,
    names: &'n mut Vec<String>,
}

impl<'t, 'n> Types<'t, 'n> {
    const fn new(rest: &'t str, names: &'n mut Vec<String>) -> Self {
        Self { rest, names }
    }

    fn eat(&mut self, expected: &str) -> bool {
        self.rest = self.rest.trim_start_matches(is_java_whitespace);
        self.rest
            .strip_prefix(expected)
            .inspect(|rest| self.rest = rest)
            .is_some()
    }

    fn finish(self) -> Option<()> {
        self.rest
            .trim_matches(is_java_whitespace)
            .is_empty()
            .then_some(())
    }

    fn identifier(&mut self) -> Option<&'t str> {
        self.rest = self.rest.trim_start_matches(is_java_whitespace);
        if !self.rest.starts_with(is_identifier_start) {
            return None;
        }
        let end = self
            .rest
            .find(|c| !is_identifier_part(c))
            .unwrap_or(self.rest.len());
        let (name, rest) = self.rest.split_at(end);
        self.rest = rest;
        Some(name)
    }

    fn type_name(&mut self) -> Option<()> {
        if self.eat("?") {
            return match self.identifier() {
                Some("extends" | "super") => self.type_name(),
                Some(_) => None,
                None => Some(()),
            };
        }
        self.qualified_name()?;
        while self.eat("[") {
            self.eat("]").then_some(())?;
        }
        Some(())
    }

    fn qualified_name(&mut self) -> Option<()> {
        let name = self.identifier()?;
        if is_primitive(name) {
            return Some(());
        }
        if is_keyword(name) {
            return None;
        }
        self.names.push(name.to_owned());
        loop {
            if self.eat("<") {
                loop {
                    self.type_name()?;
                    if !self.eat(",") {
                        break;
                    }
                }
                self.eat(">").then_some(())?;
            }
            self.rest = self.rest.trim_start_matches(is_java_whitespace);
            if self.rest.starts_with("...") || !self.eat(".") {
                return Some(());
            }
            self.identifier().filter(|name| !is_keyword(name))?;
        }
    }
}

fn is_primitive(name: &str) -> bool {
    matches!(
        name,
        "boolean" | "byte" | "char" | "double" | "float" | "int" | "long" | "short" | "void"
    )
}
