use std::borrow::Cow;

use crate::doc::{Doc, EMPTY, dedent, group, if_break, indent, lines};
use crate::front_matter::FrontMatter;
use crate::syntax::{Call, Expression, Mustache, Path, Strip};
use crate::text::{count_lines, html_words, is_html_space, is_js_space};
use crate::tree::{Attribute, BlockNode, Element, MustacheComment, Node, NodeKind, Part, Value};
use crate::{Code, Embed, Options};

const MOST_BLANK_LINES: usize = 2;

pub(crate) struct Printer<'a, 'e> {
    pub(crate) source: &'a str,
    pub(crate) options: &'e Options,
    pub(crate) embed: &'e Embed<'e>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Parent<'p> {
    Template,
    Block,
    Element(&'p str),
}

const fn tilde(is_there: bool) -> &'static str {
    if is_there { "~" } else { "" }
}

fn hardlines<'a>(count: usize) -> Vec<Doc<'a>> {
    std::iter::repeat_with(|| Doc::Hardline)
        .take(count.min(MOST_BLANK_LINES))
        .collect()
}

fn breaks_of<'a>(space: &str) -> Vec<Doc<'a>> {
    match count_lines(space) {
        0 => vec![Doc::Line],
        newlines => hardlines(newlines),
    }
}

fn words(text: &str) -> Doc<'_> {
    Doc::Fill(html_words(text).map(Cow::Borrowed).collect())
}

fn owned_words<'a>(text: &str) -> Doc<'a> {
    let words = html_words(text).map(|word| Cow::Owned(word.to_owned()));
    Doc::Fill(words.collect())
}

fn preferred_quote(text: &str, single: bool) -> char {
    let count = |quote: u8| memchr::memchr_iter(quote, text.as_bytes()).count();
    let (single_quotes, double_quotes) = (count(b'\''), count(b'"'));
    match single {
        true if single_quotes > double_quotes => '"',
        true => '\'',
        false if double_quotes > single_quotes => '\'',
        false => '"',
    }
}

fn joined(parts: Vec<Doc<'_>>) -> Vec<Doc<'_>> {
    let mut out = Vec::with_capacity(parts.len() * 2);
    for part in parts {
        if !out.is_empty() {
            out.push(Doc::Line);
        }
        out.push(part);
    }
    out
}

fn needs_brackets(index: usize, part: &str) -> bool {
    if index == 0 && part.starts_with('@') {
        return false;
    }
    let is_forbidden = |c: char| {
        c.is_ascii_punctuation() && !matches!(c, '$' | '-' | ':' | '?' | '_') || is_js_space(c)
    };
    index != 0 && matches!(part, "true" | "false" | "null" | "undefined")
        || part.starts_with(|c: char| c.is_ascii_digit())
        || part.contains(is_forbidden)
}

fn path_text(path: &Path<'_>) -> String {
    if path.parts.len() == 1 && path.original.contains('/') {
        return path.original.clone();
    }
    let mut out = String::with_capacity(path.original.len());
    for (index, part) in path.parts.iter().enumerate() {
        if index > 0 {
            out.push('.');
        }
        if needs_brackets(index, part) {
            out.push('[');
            out.push_str(part);
            out.push(']');
        } else {
            out.push_str(part);
        }
    }
    out
}

fn block_params<'a, T: AsRef<str>>(names: &[T]) -> Doc<'a> {
    let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    format!("as |{}|", names.join(" ")).into()
}

fn comment<'a>(comment: &MustacheComment<'a>) -> Doc<'a> {
    let dashes = if comment.value.contains("}}") {
        "--"
    } else {
        ""
    };
    let value = comment.value;
    let (open, close) = (tilde(comment.strip.open), tilde(comment.strip.close));
    format!("{{{{{open}!{dashes}{value}{dashes}{close}}}}}").into()
}

fn is_ignore_comment(node: &Node<'_>) -> bool {
    matches!(&node.kind, NodeKind::MustacheComment(comment)
        if comment.value.trim_matches(is_js_space) == "prettier-ignore")
}

pub(crate) fn chained<'n, 'a>(block: &'n BlockNode<'a>) -> Option<&'n BlockNode<'a>> {
    let [
        Node {
            kind: NodeKind::Block(inner),
            ..
        },
    ] = block.inverse.as_deref()?
    else {
        return None;
    };
    let head = |call: &Call<'_>| match &call.path {
        Expression::Path(path) => path
            .parts
            .first()
            .filter(|head| !head.starts_with('@') && *head != "this")
            .map(ToString::to_string),
        _ => None,
    };
    let own = head(&inner.call)?;
    (own == "if" || head(&block.call).is_some_and(|name| name == own)).then_some(inner)
}

impl<'a> Printer<'a, '_> {
    const fn ignores_space(&self) -> bool {
        self.options.ignores_whitespace
    }

    pub(crate) fn template(&self, nodes: &[Node<'a>]) -> Doc<'a> {
        group(self.nodes(nodes, Parent::Template, 0))
    }

    fn nodes(&self, nodes: &[Node<'a>], parent: Parent<'_>, level: usize) -> Vec<Doc<'a>> {
        let mut parts = Vec::with_capacity(nodes.len());
        for (index, node) in nodes.iter().enumerate() {
            let is_ignored = is_ignore_comment(node)
                || index
                    .checked_sub(2)
                    .and_then(|before| nodes.get(before))
                    .is_some_and(is_ignore_comment);
            parts.push(if is_ignored {
                self.source
                    .get(node.start..node.end)
                    .unwrap_or_default()
                    .into()
            } else {
                self.node(nodes, index, node, parent, level)
            });
        }
        parts
    }

    fn node(
        &self,
        nodes: &[Node<'a>],
        index: usize,
        node: &Node<'a>,
        parent: Parent<'_>,
        level: usize,
    ) -> Doc<'a> {
        let previous = index.checked_sub(1).and_then(|index| nodes.get(index));
        let next = nodes.get(index + 1);
        match &node.kind {
            NodeKind::FrontMatter(front) => self.front_matter(front),
            NodeKind::Doctype(text) => (*text).into(),
            NodeKind::Text(text) => self.text(text, previous, next, parent),
            NodeKind::Comment(value) => format!("<!--{value}-->").into(),
            NodeKind::MustacheComment(value) => comment(value),
            NodeKind::Mustache(value) => self.mustache(value, false),
            NodeKind::Block(block) => self.block(block, level),
            NodeKind::Element(element) => self.element(element, previous, level),
        }
    }

    fn front_matter(&self, front: &FrontMatter<'a>) -> Doc<'a> {
        let value = front.value.trim_matches(is_js_space);
        if !front.is_known() || !front.is_yaml() && !value.is_empty() {
            return front.raw.into();
        }
        let head = format!("{}{}", front.start_delimiter, front.explicit_language);
        if value.is_empty() {
            return format!("{head}\n{}", front.end_delimiter).into();
        }
        let Some(yaml) = (self.embed)(Code::Yaml, value, 0) else {
            return front.raw.into();
        };
        let yaml = yaml.broken.trim_end_matches('\n');
        if yaml.is_empty() {
            return format!("{head}\n{}", front.end_delimiter).into();
        }
        let text = format!("{head}\n{yaml}\n{}", front.end_delimiter);
        lines(&text, || Doc::Literalline)
    }

    fn code(&self, element: &Element<'a>, text: &'a str, level: usize) -> Doc<'a> {
        let value = |name: &str| element.attribute(name).map(Value::text);
        let code = if element.tag == "style" {
            matches!(value("lang"), None | Some(Some("css"))).then_some(Code::Style)
        } else if element.attribute("src").is_some() {
            None
        } else {
            match value("type") {
                None | Some(Some("text/javascript")) => Some(Code::Script { module: false }),
                Some(Some("module")) => Some(Code::Script { module: true }),
                Some(_) => None,
            }
        };
        if let Some(embedded) = code.and_then(|code| (self.embed)(code, text, level)) {
            return Doc::Embedded(embedded);
        }
        let text = text
            .trim_start_matches('\n')
            .trim_end_matches(is_html_space);
        lines(&crate::text::dedent(text), || Doc::Hardline)
    }

    fn element(&self, element: &Element<'a>, previous: Option<&Node<'a>>, level: usize) -> Doc<'a> {
        let is_after_element =
            previous.is_some_and(|node| matches!(node.kind, NodeKind::Element(_)));
        let separator = if self.ignores_space() && is_after_element {
            Doc::Softline
        } else {
            EMPTY
        };
        let start = group(self.start_tag(element));
        if element.has_no_end_tag() {
            return vec![separator, start].into();
        }
        let end: Doc<'a> = format!("</{}>", element.tag).into();
        let code = element.plain_code();
        let is_loose = self.ignores_space() || code.is_some();
        if element.children.is_empty() || is_loose && element.children.iter().all(Node::is_blank) {
            return vec![separator, start, end].into();
        }
        let parts = code.map_or_else(
            || self.nodes(&element.children, Parent::Element(&element.tag), level + 1),
            |text| vec![self.code(element, text, level + 1)],
        );
        if is_loose {
            let mut inner = vec![Doc::Softline];
            inner.extend(parts);
            return vec![separator, start, indent(inner), Doc::Softline, end].into();
        }
        vec![separator, start, indent(group(parts)), end].into()
    }

    fn start_tag(&self, element: &Element<'a>) -> Vec<Doc<'a>> {
        let mut parts: Vec<(usize, Doc<'a>)> = Vec::new();
        for attribute in &element.attributes {
            parts.push((attribute.start, self.attribute(attribute)));
        }
        for (start, call) in &element.modifiers {
            let mut docs = vec!["{{".into()];
            docs.extend(self.path_and_params(call, false));
            docs.push("}}".into());
            parts.push((*start, group(docs)));
        }
        for (start, value) in &element.comments {
            parts.push((*start, comment(value)));
        }
        parts.sort_by_key(|(start, _)| *start);
        let mut attributes = Vec::with_capacity(parts.len() * 2 + 2);
        for (_, part) in parts {
            attributes.push(Doc::Line);
            attributes.push(part);
        }
        if !element.block_params.is_empty() {
            attributes.push(Doc::Line);
            attributes.push(block_params(&element.block_params));
        }
        let marker = if element.has_no_end_tag() {
            if_break(
                vec![Doc::Softline, "/>".into()].into(),
                vec![" />".into(), Doc::Softline].into(),
            )
        } else {
            if_break(vec![Doc::Softline, ">".into()].into(), ">".into())
        };
        vec![
            format!("<{}", element.tag).into(),
            indent(attributes),
            marker,
        ]
    }

    fn attribute(&self, attribute: &Attribute<'a>) -> Doc<'a> {
        let name = &attribute.name;
        let is_class = name.to_lowercase() == "class";
        let (quote, value): (_, Doc<'a>) = match &attribute.value {
            Value::None => return name.clone().into(),
            Value::Mustache(mustache) => {
                let value = self.mustache(mustache, false);
                return vec![format!("{name}=").into(), value].into();
            }
            Value::Text(text) => {
                let quote = preferred_quote(text, self.options.single_quote);
                let value = if is_class {
                    class_names(text).into()
                } else {
                    lines(&escaped(text), || Doc::Literalline)
                };
                (quote, value)
            }
            Value::Concat(parts) => {
                let texts: String = parts
                    .iter()
                    .filter_map(|part| match part {
                        Part::Text(text) => Some(text.as_str()),
                        Part::Mustache(_) => None,
                    })
                    .collect();
                let quote = preferred_quote(&texts, self.options.single_quote);
                (quote, self.concat(parts, is_class).into())
            }
        };
        let value = if name == "class" {
            group(indent(value))
        } else {
            value
        };
        let quote = quote.to_string();
        vec![format!("{name}={quote}").into(), value, quote.into()].into()
    }

    fn concat(&self, parts: &[Part<'a>], is_class: bool) -> Vec<Doc<'a>> {
        let is_mustache = |index: Option<usize>| {
            index
                .and_then(|index| parts.get(index))
                .is_some_and(|part| matches!(part, Part::Mustache(_)))
        };
        let mut docs = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let text = match part {
                Part::Mustache(mustache) => {
                    docs.push(self.mustache(mustache, true));
                    continue;
                }
                Part::Text(text) => text,
            };
            if !is_class {
                docs.push(lines(&escaped(text), || Doc::Literalline));
                continue;
            }
            let names = class_names(text);
            if is_mustache(index.checked_sub(1)) && text.starts_with(is_js_space) {
                docs.push(Doc::Line);
            }
            let has_names = !names.is_empty();
            docs.push(names.into());
            if is_mustache(Some(index + 1)) && text.ends_with(is_js_space) && has_names {
                docs.push(Doc::Line);
            }
        }
        docs
    }

    fn mustache(&self, mustache: &Mustache<'a>, in_attribute: bool) -> Doc<'a> {
        let Strip { open, close } = mustache.strip;
        let (open, close) = match (mustache.trusting, tilde(open), tilde(close)) {
            (true, open, close) => (format!("{{{{{open}{{"), format!("}}{close}}}}}")),
            (false, open, close) => (format!("{{{{{open}"), format!("{close}}}}}")),
        };
        let mut docs = vec![open.into()];
        docs.extend(self.path_and_params(&mustache.call, in_attribute));
        docs.push(close.into());
        group(docs)
    }

    fn expression(&self, expression: &Expression<'a>, in_attribute: bool) -> Doc<'a> {
        match expression {
            Expression::Path(path) => path_text(path).into(),
            Expression::Call(call) => self.sub_expression(call, in_attribute),
            Expression::String(value) => {
                let single = self.options.single_quote != in_attribute;
                let quote = preferred_quote(value, single);
                let value: Cow<'_, str> = if value.contains(quote) {
                    value.replace(quote, &format!("\\{quote}")).into()
                } else {
                    Cow::Borrowed(value)
                };
                format!("{quote}{value}{quote}").into()
            }
            Expression::Number(value) => value.clone().into(),
            Expression::Boolean(value) => if *value { "true" } else { "false" }.into(),
            Expression::Undefined => "undefined".into(),
            Expression::Null => "null".into(),
        }
    }

    fn sub_expression(&self, call: &Call<'a>, in_attribute: bool) -> Doc<'a> {
        let path = self.expression(&call.path, in_attribute);
        let inner = match self.params(call, in_attribute) {
            Some(params) => indent(vec![path, Doc::Line, group(params)]),
            None => path,
        };
        group(vec!["(".into(), inner, Doc::Softline, ")".into()])
    }

    fn params(&self, call: &Call<'a>, in_attribute: bool) -> Option<Vec<Doc<'a>>> {
        let mut parts: Vec<Doc<'a>> = Vec::with_capacity(call.params.len() + call.hash.len());
        for param in &call.params {
            parts.push(self.expression(param, in_attribute));
        }
        for (key, value) in &call.hash {
            let value = self.expression(value, false);
            parts.push(vec![format!("{key}=").into(), value].into());
        }
        (!parts.is_empty()).then(|| joined(parts))
    }

    fn path_and_params(&self, call: &Call<'a>, in_attribute: bool) -> Vec<Doc<'a>> {
        let path = self.expression(&call.path, in_attribute);
        match self.params(call, in_attribute) {
            Some(params) => {
                let mut inner = vec![path, Doc::Line];
                inner.extend(params);
                vec![indent(inner), Doc::Softline]
            }
            None => vec![path],
        }
    }

    fn block(&self, block: &BlockNode<'a>, level: usize) -> Doc<'a> {
        let mut close = Vec::new();
        if self.ignores_space() {
            close.push(if block.program.iter().all(Node::is_blank) {
                Doc::Softline
            } else {
                Doc::Hardline
            });
        }
        let strip = block.close_strip;
        close.push(format!("{{{{{}/", tilde(strip.open)).into());
        close.push(self.expression(&block.call.path, false));
        close.push(format!("{}}}}}", tilde(strip.close)).into());
        let rest = vec![
            self.program(block, level),
            self.inverse(block, level),
            close.into(),
        ];
        vec![self.open_block(block), group(rest)].into()
    }

    fn open_block(&self, block: &BlockNode<'a>) -> Doc<'a> {
        let mut parts = Vec::new();
        if let Some(params) = self.params(&block.call, false) {
            parts.push(group(params));
        }
        if !block.block_params.is_empty() {
            parts.push(block_params(&block.block_params));
        }
        let strip = block.open_strip;
        let mut docs = vec![
            format!("{{{{{}#", tilde(strip.open)).into(),
            self.expression(&block.call.path, false),
        ];
        if !parts.is_empty() {
            let mut inner = vec![Doc::Line];
            inner.extend(joined(parts));
            docs.push(indent(inner));
        }
        docs.push(Doc::Softline);
        docs.push(format!("{}}}}}", tilde(strip.close)).into());
        group(docs)
    }

    fn program(&self, block: &BlockNode<'a>, level: usize) -> Doc<'a> {
        if block.program.iter().all(Node::is_blank) {
            return EMPTY;
        }
        let program = group(self.nodes(&block.program, Parent::Block, level + 1));
        if self.ignores_space() {
            indent(vec![Doc::Hardline, program])
        } else {
            indent(program)
        }
    }

    fn inverse(&self, block: &BlockNode<'a>, level: usize) -> Doc<'a> {
        let Some(inverse) = &block.inverse else {
            return EMPTY;
        };
        let next = chained(block);
        let printed = group(next.map_or_else(
            || self.nodes(inverse, Parent::Block, level + 1),
            |inner| self.else_if(block, inner, level),
        ));
        let printed = if self.ignores_space() {
            vec![Doc::Hardline, printed].into()
        } else {
            printed
        };
        if next.is_some() {
            return printed;
        }
        let Strip { open, close } = block.inverse_strip;
        let line = if self.ignores_space() {
            Doc::Hardline
        } else {
            EMPTY
        };
        let tag = format!("{{{{{}else{}}}}}", tilde(open), tilde(close));
        vec![line, tag.into(), indent(printed)].into()
    }

    fn else_if(&self, outer: &BlockNode<'a>, block: &BlockNode<'a>, level: usize) -> Vec<Doc<'a>> {
        let Strip { open, close } = outer.inverse_strip;
        let head = match &block.call.path {
            Expression::Path(path) => path.parts.first().map_or("", AsRef::as_ref),
            _ => "",
        };
        let params = self.params(&block.call, false).unwrap_or_default();
        let mut inner = vec![Doc::Line, group(params)];
        if !block.block_params.is_empty() {
            inner.push(Doc::Line);
            inner.push(block_params(&block.block_params));
        }
        let tag = group(vec![
            format!("{{{{{}else {head}", tilde(open)).into(),
            indent(inner),
            Doc::Softline,
            format!("{}}}}}", tilde(close)).into(),
        ]);
        vec![tag, self.program(block, level), self.inverse(block, level)]
    }

    fn text(
        &self,
        source: &'a str,
        previous: Option<&Node<'a>>,
        next: Option<&Node<'a>>,
        parent: Parent<'_>,
    ) -> Doc<'a> {
        let mut text = Cow::Borrowed(source);
        if source.ends_with('\\')
            && next.is_some_and(|node| matches!(node.kind, NodeKind::Mustache(_)))
        {
            text.to_mut().push('\\');
        }
        if parent == Parent::Element("pre") {
            return lines(&text, || Doc::Literalline);
        }
        if text.contains("{{") {
            text = Cow::Owned(text.replace("{{", "\\{{"));
        }
        match text {
            Cow::Borrowed(text) => self.plain_text(text, previous, next, parent, words),
            Cow::Owned(text) => self.plain_text(&text, previous, next, parent, owned_words),
        }
    }

    fn plain_text<'t>(
        &self,
        text: &'t str,
        previous: Option<&Node<'a>>,
        next: Option<&Node<'a>>,
        parent: Parent<'_>,
        fill: impl Fn(&'t str) -> Doc<'a>,
    ) -> Doc<'a> {
        if self.ignores_space() {
            return loose_text(text, previous, next);
        }
        let is_last = next.is_none();
        let ends_file = is_last && parent == Parent::Template;
        let at_the_end = |breaks: Vec<Doc<'a>>| -> Vec<Doc<'a>> {
            if is_last {
                breaks.into_iter().map(dedent).collect()
            } else {
                breaks
            }
        };
        let trimmed = text.trim_start_matches(is_html_space);
        if trimmed.is_empty() {
            let starts_file = previous.is_none() && parent == Parent::Template;
            if starts_file || ends_file {
                return EMPTY;
            }
            return at_the_end(breaks_of(text)).into();
        }
        let (lead, _) = text.split_at(text.len() - trimmed.len());
        let mut docs = if lead.is_empty() {
            Vec::new()
        } else {
            breaks_of(lead)
        };
        let inner = trimmed.trim_end_matches(is_html_space);
        docs.push(fill(inner));
        let (_, trail) = trimmed.split_at(inner.len());
        if !trail.is_empty() && !ends_file {
            docs.extend(at_the_end(breaks_of(trail)));
        }
        docs.into()
    }
}

fn loose_text<'a>(text: &str, previous: Option<&Node<'a>>, next: Option<&Node<'a>>) -> Doc<'a> {
    let (is_first, is_last) = (previous.is_none(), next.is_none());
    let is_empty = text.chars().all(is_html_space);
    if (is_first || is_last) && is_empty {
        return EMPTY;
    }
    let is_tag = |node: Option<&Node<'_>>| {
        node.is_some_and(|node| matches!(node.kind, NodeKind::Block(_) | NodeKind::Element(_)))
    };
    let is_mustache = |node: Option<&Node<'_>>| {
        node.is_some_and(|node| matches!(node.kind, NodeKind::Mustache(_)))
    };
    let newlines = count_lines(text);
    let before = text.len() - text.trim_start_matches(is_js_space).len();
    let after = text.trim_end_matches(is_js_space).len();
    let (mut leading, mut trailing) = if is_empty && newlines > 0 {
        (newlines, 0)
    } else {
        let leading = count_lines(text.get(..before).unwrap_or_default());
        let trailing = count_lines(text.get(after..).unwrap_or_default());
        (
            leading.max(is_tag(previous).into()),
            trailing.max(is_tag(next).into()),
        )
    };
    let space_after = trailing == 0 && is_mustache(next);
    let space_before = leading == 0 && is_mustache(previous);
    if is_first {
        leading = 0;
    }
    if is_last {
        trailing = 0;
    }
    let mut text = Cow::Borrowed(text);
    if text.starts_with(is_html_space) {
        let trimmed = text.trim_start_matches(is_html_space);
        let space = if space_before { " " } else { "" };
        text = Cow::Owned(format!("{space}{trimmed}"));
    }
    if text.ends_with(is_html_space) {
        let trimmed = text.trim_end_matches(is_html_space);
        let space = if space_after { " " } else { "" };
        text = Cow::Owned(format!("{trimmed}{space}"));
    }
    let mut docs = hardlines(leading);
    docs.push(owned_words(&text));
    docs.extend(hardlines(trailing));
    docs.into()
}

fn class_names(text: &str) -> String {
    let text = escaped(text);
    let mut names = String::with_capacity(text.len());
    for name in text.split(is_js_space).filter(|name| !name.is_empty()) {
        if !names.is_empty() {
            names.push(' ');
        }
        names.push_str(name);
    }
    names
}

fn escaped(text: &str) -> Cow<'_, str> {
    if text.contains("{{") {
        Cow::Owned(text.replace("{{", "\\{{"))
    } else {
        Cow::Borrowed(text)
    }
}
