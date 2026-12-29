use std::fmt::Write as _;

use crate::text::{html_words, is_blank, is_html_space, is_js_space};
use crate::tree::{Attribute, BlockNode, Element, MustacheComment, Node, NodeKind, Part, Value};
use crate::{Code, SameCode};

pub(crate) struct Check<'c> {
    pub(crate) is_loose: bool,
    pub(crate) same_code: &'c SameCode<'c>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Text {
    Loose,
    Words,
    Exact,
}

type Found<'n> = Result<(), &'n str>;

const fn found(is_same: bool, what: &str) -> Found<'_> {
    if is_same { Ok(()) } else { Err(what) }
}

const TEXT: &str = "the text";
const EXACT_TEXT: &str = "the white space in a `pre` or `textarea`";
const NODES: &str = "the order of the parts";
const MUSTACHES: &str = "a mustache";
const COMMENTS: &str = "a comment";
const BLOCKS: &str = "a block";
const ELEMENTS: &str = "an element";
const ATTRIBUTES: &str = "an attribute";
const CODE: &str = "the code in a `script` or `style`";

fn comment_words(value: &str) -> impl Iterator<Item = &str> {
    value
        .trim_matches(|c| c == '-' || is_js_space(c))
        .split(is_js_space)
}

fn same_comment(one: &MustacheComment<'_>, other: &MustacheComment<'_>) -> bool {
    one.strip == other.strip && comment_words(one.value).eq(comment_words(other.value))
}

fn same_value(name: &str, one: &Value<'_>, other: &Value<'_>) -> bool {
    let is_class = name.eq_ignore_ascii_case("class");
    let words = |text: &str| -> String {
        let words: Vec<&str> = text
            .split(is_html_space)
            .filter(|word| !word.is_empty())
            .collect();
        words.join(" ")
    };
    match (one, other) {
        (Value::None, Value::None) => true,
        (Value::Text(one), Value::Text(other)) => {
            one == other || is_class && words(one) == words(other)
        }
        (Value::Mustache(one), Value::Mustache(other)) => same_mustache(one, other),
        (Value::Concat(one), Value::Concat(other)) => {
            let flat = |parts: &[Part<'_>]| {
                let mut text = String::new();
                for part in parts {
                    text.push_str(match part {
                        Part::Text(text) => text,
                        Part::Mustache(_) => "{{}}",
                    });
                }
                if is_class { words(&text) } else { text }
            };
            let mustaches = |parts: &[Part<'_>]| -> usize {
                parts
                    .iter()
                    .filter(|part| matches!(part, Part::Mustache(_)))
                    .count()
            };
            let each = |parts| {
                let parts: std::slice::Iter<'_, Part<'_>> = <[Part<'_>]>::iter(parts);
                parts.filter_map(|part| match part {
                    Part::Mustache(mustache) => Some(mustache),
                    Part::Text(_) => None,
                })
            };
            flat(one) == flat(other)
                && mustaches(one) == mustaches(other)
                && each(one)
                    .zip(each(other))
                    .all(|(one, other)| same_mustache(one, other))
        }
        _ => false,
    }
}

fn same_mustache(one: &crate::syntax::Mustache<'_>, other: &crate::syntax::Mustache<'_>) -> bool {
    one.call == other.call && one.trusting == other.trusting && one.strip == other.strip
}

fn same_attributes(one: &[Attribute<'_>], other: &[Attribute<'_>]) -> bool {
    one.len() == other.len()
        && one.iter().zip(other).all(|(one, other)| {
            one.name == other.name && same_value(&one.name, &one.value, &other.value)
        })
}

fn significant<'n, 'a>(nodes: &'n [Node<'a>], is_template: bool) -> &'n [Node<'a>] {
    let mut nodes = nodes;
    if nodes.iter().all(Node::is_blank) {
        return &[];
    }
    if is_template {
        if let [first, rest @ ..] = nodes
            && first.is_blank()
        {
            nodes = rest;
        }
        if let [rest @ .., last] = nodes
            && last.is_blank()
        {
            nodes = rest;
        }
    }
    nodes
}

impl Check<'_> {
    pub(crate) fn templates<'n>(&self, one: &'n [Node<'_>], other: &'n [Node<'_>]) -> Found<'n> {
        let text = if self.is_loose {
            Text::Loose
        } else {
            Text::Words
        };
        self.nodes(significant(one, true), significant(other, true), text, true)
    }

    fn nodes<'n>(
        &self,
        one: &'n [Node<'_>],
        other: &'n [Node<'_>],
        text: Text,
        is_template: bool,
    ) -> Found<'n> {
        let kept = |node: &&Node<'_>| text != Text::Loose || !node.is_blank();
        let count = |nodes: &[Node<'_>]| nodes.iter().filter(kept).count();
        let number = count(one);
        found(number == count(other), NODES)?;
        let pairs = one.iter().filter(kept).zip(other.iter().filter(kept));
        for (index, (one, other)) in pairs.enumerate() {
            let is_last = is_template && index + 1 == number;
            self.node(one, other, text, is_last)?;
        }
        Ok(())
    }

    fn node<'n>(
        &self,
        one: &'n Node<'_>,
        other: &'n Node<'_>,
        text: Text,
        ends_file: bool,
    ) -> Found<'n> {
        match (&one.kind, &other.kind) {
            (NodeKind::Text(one), NodeKind::Text(other)) => match text {
                Text::Exact => found(one == other, EXACT_TEXT),
                Text::Loose => {
                    let inner = |text: &'n str| html_words(text.trim_matches(is_html_space));
                    found(inner(one).eq(inner(other)), TEXT)
                }
                Text::Words => {
                    let whole = |text: &'n str| {
                        html_words(if ends_file {
                            text.trim_end_matches(is_html_space)
                        } else {
                            text
                        })
                    };
                    found(whole(one).eq(whole(other)), TEXT)
                }
            },
            (NodeKind::Comment(one), NodeKind::Comment(other)) => found(one == other, COMMENTS),
            (NodeKind::Doctype(one), NodeKind::Doctype(other)) => found(one == other, NODES),
            (NodeKind::FrontMatter(one), NodeKind::FrontMatter(other)) => found(
                one.start_delimiter == other.start_delimiter
                    && one.explicit_language == other.explicit_language
                    && is_blank(one.value) == is_blank(other.value),
                NODES,
            ),
            (NodeKind::MustacheComment(one), NodeKind::MustacheComment(other)) => {
                found(same_comment(one, other), COMMENTS)
            }
            (NodeKind::Mustache(one), NodeKind::Mustache(other)) => {
                found(same_mustache(one, other), MUSTACHES)
            }
            (NodeKind::Block(one), NodeKind::Block(other)) => self.block(one, other, text),
            (NodeKind::Element(one), NodeKind::Element(other)) => self.element(one, other, text),
            _ => Err(NODES),
        }
    }

    fn block<'n>(&self, one: &'n BlockNode<'_>, other: &'n BlockNode<'_>, text: Text) -> Found<'n> {
        let is_same = one.call == other.call
            && one.block_params == other.block_params
            && one.open_strip == other.open_strip
            && one.inverse_strip == other.inverse_strip
            && one.close_strip == other.close_strip
            && one.inverse.is_some() == other.inverse.is_some();
        found(is_same, BLOCKS)?;
        let bodies = |one: &'n [Node<'_>], other: &'n [Node<'_>]| {
            if text == Text::Exact {
                self.nodes(one, other, text, false)
            } else {
                self.nodes(
                    significant(one, false),
                    significant(other, false),
                    text,
                    false,
                )
            }
        };
        bodies(&one.program, &other.program)?;
        match (&one.inverse, &other.inverse) {
            (Some(one), Some(other)) => bodies(one, other),
            _ => Ok(()),
        }
    }

    fn element<'n>(&self, one: &'n Element<'_>, other: &'n Element<'_>, text: Text) -> Found<'n> {
        let is_same = one.tag == other.tag && one.block_params == other.block_params;
        found(is_same, ELEMENTS)?;
        let same_modifiers = one.modifiers.len() == other.modifiers.len()
            && one
                .modifiers
                .iter()
                .zip(&other.modifiers)
                .all(|(one, other)| one.1 == other.1);
        let same_comments = one.comments.len() == other.comments.len()
            && one
                .comments
                .iter()
                .zip(&other.comments)
                .all(|(one, other)| same_comment(&one.1, &other.1));
        let is_same =
            same_attributes(&one.attributes, &other.attributes) && same_modifiers && same_comments;
        found(is_same, ATTRIBUTES)?;
        if one.is_component() && text != Text::Exact {
            let (one, other) = (&one.children, &other.children);
            return self.nodes(
                significant(one, false),
                significant(other, false),
                text,
                false,
            );
        }
        if one.holds_code() {
            return self.code(one, other);
        }
        let text = if matches!(one.tag.as_str(), "pre" | "textarea") {
            Text::Exact
        } else {
            text
        };
        self.nodes(&one.children, &other.children, text, false)
    }

    fn code<'n>(&self, one: &'n Element<'_>, other: &'n Element<'_>) -> Found<'n> {
        if one.plain_code().is_some() || one.children.is_empty() {
            let is_empty = |element: &Element<'_>| element.children.iter().all(Node::is_blank);
            return found(is_empty(one) == is_empty(other), CODE);
        }
        self.nodes(&one.children, &other.children, Text::Loose, false)?;
        let flat = |element: &Element<'_>| {
            let mut text = String::new();
            flatten(&element.children, &mut 0, &mut text).then_some(text)
        };
        let (Some(before), Some(after)) = (flat(one), flat(other)) else {
            return Err(CODE);
        };
        let kind = one.attribute("type").and_then(Value::text);
        let is_same = if one.tag == "style" {
            same_outside_strings(&before, &after)
        } else {
            match kind {
                Some(kind) if kind.contains("json") => same_outside_strings(&before, &after),
                Some(
                    ""
                    | "module"
                    | "text/javascript"
                    | "application/javascript"
                    | "text/babel"
                    | "jsx",
                ) => {
                    let module = kind == Some("module");
                    self.same_script(module, &before, &after)
                }
                Some(_) => html_words(&before).eq(html_words(&after)),
                None => one.attribute("type").is_none() && self.same_script(false, &before, &after),
            }
        };
        found(is_same, CODE)
    }

    fn same_script(&self, module: bool, before: &str, after: &str) -> bool {
        let lines = |text: &str| -> Vec<String> {
            text.trim()
                .lines()
                .map(|line| line.trim_matches(is_js_space).to_owned())
                .collect()
        };
        !before.contains('`') && lines(before) == lines(after)
            || (self.same_code)(Code::Script { module }, before, after)
    }
}

fn flatten(nodes: &[Node<'_>], number: &mut usize, out: &mut String) -> bool {
    let mark = |number: &mut usize| {
        *number += 1;
        *number
    };
    nodes.iter().all(|node| match &node.kind {
        NodeKind::Text(text) => {
            out.push_str(text);
            true
        }
        NodeKind::Mustache(_) => write!(out, "_mustache{}_", mark(number)).is_ok(),
        NodeKind::MustacheComment(_) => write!(out, "/*{}*/", mark(number)).is_ok(),
        NodeKind::Block(block) => {
            let tag =
                |number: &mut usize, out: &mut String| write!(out, "/*{}*/", mark(number)).is_ok();
            tag(number, out)
                && flatten(&block.program, number, out)
                && block
                    .inverse
                    .as_ref()
                    .is_none_or(|inverse| tag(number, out) && flatten(inverse, number, out))
                && tag(number, out)
        }
        _ => false,
    })
}

fn same_outside_strings(before: &str, after: &str) -> bool {
    let read = |text: &str| {
        let mut out = String::with_capacity(text.len());
        let mut quote = None;
        let mut in_comment = false;
        let mut before = ' ';
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            let was = std::mem::replace(&mut before, c);
            if in_comment {
                in_comment = !(was == '*' && c == '/');
            } else if let Some(open) = quote {
                out.push(c);
                if c == '\\' {
                    out.extend(chars.next());
                } else if c == open {
                    quote = None;
                }
                continue;
            } else if matches!(c, '"' | '\'') {
                quote = Some(c);
            } else if c == '/' && chars.peek() == Some(&'*') {
                in_comment = true;
                before = ' ';
            }
            if is_js_space(c) {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
            } else {
                out.push(c);
            }
        }
        out.trim_end_matches(' ').to_owned()
    };
    read(before) == read(after)
}
