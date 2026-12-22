use crate::text::{is_identifier_part, is_identifier_start, is_java_whitespace, lines};
use std::collections::HashSet;

pub fn collect(text: &str, used: &mut HashSet<String>) {
    let content = if text.starts_with("///") {
        markdown_content(text)
    } else {
        block_content(text)
    };
    let mut at = 0;
    let mut line_start = true;
    while let Some(c) = content[at..].chars().next() {
        if line_start && c == '@' {
            at = block_tag(&content, at + 1, used);
            line_start = false;
            continue;
        }
        if content[at..].starts_with("{@") {
            at = inline_tag(&content, at + 2, used);
            line_start = false;
            continue;
        }
        if c == '\n' {
            line_start = true;
        } else if !is_java_whitespace(c) {
            line_start = false;
        }
        at += c.len_utf8();
    }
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
    let mut out = String::with_capacity(text.len());
    for line in lines(text) {
        let line = line.trim_matches(is_java_whitespace);
        out.push_str(line.strip_prefix("///").unwrap_or(line));
        out.push('\n');
    }
    out
}

fn tag_name(content: &str, at: usize) -> &str {
    let rest = &content[at..];
    let end = rest
        .find(|c: char| !(is_identifier_part(c) || matches!(c, '.' | '-' | ':')))
        .unwrap_or(rest.len());
    &rest[..end]
}

fn skip_whitespace(content: &str, at: usize) -> usize {
    content.len() - content[at..].trim_start_matches(is_java_whitespace).len()
}

fn block_tag(content: &str, at: usize, used: &mut HashSet<String>) -> usize {
    let name = tag_name(content, at);
    let at = at + name.len();
    match name {
        "see" | "throws" | "exception" | "uses" | "provides" => {
            let at = skip_whitespace(content, at);
            if content[at..].starts_with(['"', '<', '@']) {
                return at;
            }
            reference(content, at, false, used)
        }
        "serialField" => {
            let at = skip_whitespace(content, at);
            let at = at + tag_name(content, at).len();
            reference(content, skip_whitespace(content, at), false, used)
        }
        _ => at,
    }
}

fn balanced_end(content: &str, at: usize) -> Option<usize> {
    let mut depth = 1;
    for (offset, c) in content[at..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn inline_tag(content: &str, at: usize, used: &mut HashSet<String>) -> usize {
    let name = tag_name(content, at);
    let after = at + name.len();
    match name {
        "code" | "literal" | "snippet" => balanced_end(content, after).unwrap_or(after),
        "link" | "linkplain" | "value" | "inheritDoc" => {
            let mut start = skip_whitespace(content, after);
            if name == "value" && content[start..].starts_with(['%', '"']) {
                let format = content[start..]
                    .find(|c| is_java_whitespace(c) || c == '}')
                    .unwrap_or(0);
                start = skip_whitespace(content, start + format);
            }
            if content[start..].starts_with('}') || balanced_end(content, start).is_none() {
                return start;
            }
            reference(content, start, true, used)
        }
        _ => after,
    }
}

fn reference(content: &str, at: usize, inline: bool, used: &mut HashSet<String>) -> usize {
    let mut depth = 0_usize;
    let mut end = content.len();
    for (offset, c) in content[at..].char_indices() {
        let stop = match c {
            '(' | '<' => {
                depth += 1;
                false
            }
            ')' | '>' => {
                depth = depth.saturating_sub(1);
                false
            }
            '}' => inline,
            _ => depth == 0 && is_java_whitespace(c),
        };
        if stop {
            end = at + offset;
            break;
        }
    }
    if let Some(names) = parse_reference(&content[at..end]) {
        used.extend(names);
    }
    end
}

#[must_use]
pub fn parse_reference(text: &str) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let (qualifier, member) = match text.split_once('#') {
        Some((qualifier, member)) => (qualifier, Some(member)),
        None => match text.find('(') {
            Some(at) if !text[..at].contains('.') => ("", Some(text)),
            _ => (text, None),
        },
    };
    let qualifier = qualifier
        .rsplit_once('/')
        .map_or(qualifier, |(_, name)| name);
    if !qualifier.is_empty() {
        let mut types = Types::new(qualifier, &mut names);
        types.type_name()?;
        types.finish()?;
    }
    if let Some(member) = member {
        let member = member.trim_matches(is_java_whitespace);
        let (_, params) = match member.split_once('(') {
            Some((name, params)) => (name, params.strip_suffix(')')?),
            None => (member, ""),
        };
        if !params.trim_matches(is_java_whitespace).is_empty() {
            let mut types = Types::new(params, &mut names);
            loop {
                types.type_name()?;
                types.identifier();
                if !types.eat(',') {
                    break;
                }
            }
            types.finish()?;
        }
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

    fn eat(&mut self, c: char) -> bool {
        self.rest = self.rest.trim_start_matches(is_java_whitespace);
        self.rest
            .strip_prefix(c)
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
        while self.eat('@') {
            self.qualified_name()?;
        }
        if self.eat('?') {
            return match self.identifier() {
                Some("extends" | "super") => self.type_name(),
                Some(_) => None,
                None => Some(()),
            };
        }
        self.qualified_name()?;
        while self.eat('[') {
            self.eat(']').then_some(())?;
        }
        while self.eat('.') {}
        Some(())
    }

    fn qualified_name(&mut self) -> Option<()> {
        let name = self.identifier()?;
        self.names.push(name.to_owned());
        loop {
            if self.eat('<') {
                loop {
                    self.type_name()?;
                    if !self.eat(',') {
                        break;
                    }
                }
                self.eat('>').then_some(())?;
            }
            if self.rest.starts_with("...") || !self.eat('.') {
                return Some(());
            }
            self.identifier()?;
        }
    }
}
