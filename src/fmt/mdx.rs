use anyhow::{Result, anyhow};
use markdown::mdast::{AlignKind, AttributeContent, AttributeValue, Node};
use markdown::{Constructs, MdxSignal, ParseOptions};
use oxc_allocator::Allocator;
use oxc_formatter_core::spec::cjk;
use oxc_formatter_markdown::mdx::{self as legacy, Kind};
use oxc_parser::Parser;
use oxc_span::SourceType;

use super::oxc::Language;

const PASSES: usize = 4;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Kept(&'static str);

impl std::fmt::Display for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Kept {}

pub(crate) fn format(
    text: &str,
    pass: &dyn Fn(&str, legacy::Markup) -> Result<String>,
    format_code: FormatCode<'_>,
) -> Result<String> {
    let settled = |text: &str, markup| settled(text, &|text| pass(text, markup), format_code);
    let formatted = |text: &str| settled(text, legacy::Markup::Formatted);
    formatted(text).or_else(|_| {
        let kept = settled(text, legacy::Markup::AsWritten)?;
        Ok(formatted(&kept).unwrap_or(kept))
    })
}

fn settled(
    text: &str,
    pass: &dyn Fn(&str) -> Result<String>,
    format_code: FormatCode<'_>,
) -> Result<String> {
    let mut formatted = pass(text)?;
    for _ in 0..PASSES {
        let again = pass(&formatted)?;
        if again == formatted {
            same_meaning(text, &formatted, format_code).map_err(kept)?;
            return Ok(formatted);
        }
        formatted = again;
    }
    Err(kept("formatting it again keeps changing it"))
}

pub(crate) fn kept(reason: &'static str) -> anyhow::Error {
    anyhow!(Kept(reason))
}

type FormatCode<'f> = &'f dyn Fn(Language, &str) -> Option<String>;

fn same_meaning(
    before: &str,
    after: &str,
    format_code: FormatCode<'_>,
) -> Result<(), &'static str> {
    if before == after {
        return Ok(());
    }
    let (expected, found) = match outline(before) {
        Some(expected) => {
            let found = outline(after).ok_or("MDX could not read it once formatted")?;
            (expected, found)
        }
        None => (legacy_outline(before)?, legacy_outline(after)?),
    };
    let same = expected.len() == found.len()
        && expected
            .iter()
            .zip(&found)
            .all(|(expected, found)| same_item(expected, found, format_code));
    if same {
        Ok(())
    } else {
        Err("formatting it would change what MDX reads")
    }
}

fn same_item(expected: &Item, found: &Item, format_code: FormatCode<'_>) -> bool {
    if expected == found {
        return true;
    }
    let (
        Item::Fence { lang, meta, code },
        Item::Fence {
            lang: found_lang,
            meta: found_meta,
            code: found_code,
        },
    ) = (expected, found)
    else {
        return false;
    };
    let Some(language) = lang.as_deref().and_then(Language::embedded) else {
        return false;
    };
    lang == found_lang
        && meta == found_meta
        && format_code(language, code)
            .zip(format_code(language, found_code))
            .is_some_and(|(expected, found)| {
                code_in_any_order(&expected) == code_in_any_order(&found)
            })
}

fn read_module(code: &str) -> MdxSignal {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, code, SourceType::jsx()).parse();
    if parsed.diagnostics.is_empty() {
        MdxSignal::Ok
    } else {
        MdxSignal::Eof(String::new(), Box::default(), Box::default())
    }
}

fn hide_html_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some((before, after)) = rest.split_once("<!--")
        && let Some((comment, after)) = after.split_once("-->")
    {
        out.extend([before, "{/*", comment, "*/}"]);
        rest = after;
    }
    out + rest
}

fn outline(source: &str) -> Option<Vec<Item>> {
    let options = ParseOptions {
        constructs: Constructs {
            frontmatter: true,
            gfm_autolink_literal: true,
            gfm_footnote_definition: true,
            gfm_label_start_footnote: true,
            gfm_strikethrough: true,
            gfm_table: true,
            gfm_task_list_item: true,
            ..Constructs::mdx()
        },
        mdx_esm_parse: Some(Box::new(read_module)),
        ..ParseOptions::default()
    };
    let root = markdown::to_mdast(&hide_html_comments(source.trim_end()), &options).ok()?;
    let mut outline = Outline::default();
    outline.children(&root);
    Some(outline.items)
}

#[derive(Debug, PartialEq, Eq)]
enum Item {
    Open(String),
    Close,
    Fence {
        lang: Option<String>,
        meta: Option<String>,
        code: String,
    },
    Leaf(String),
    Text(String),
}

#[derive(Default)]
struct Outline {
    items: Vec<Item>,
    space: bool,
    inline: bool,
}

fn is_wide(c: Option<char>) -> bool {
    c.is_some_and(|c| cjk::is_cjk(c) && !cjk::is_hangul(c))
}

fn code(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        let escapes_quote = c == '\\' && matches!(chars.peek(), Some('"' | '\'' | '`'));
        if !(escapes_quote || c.is_whitespace() || ";,()'\"`".contains(c)) {
            out.extend(c.to_lowercase());
        }
    }
    out
}

fn code_in_any_order(value: &str) -> String {
    let mut chars: Vec<char> = code(value).chars().collect();
    chars.sort_unstable();
    chars.into_iter().collect()
}

fn words(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn attribute(attribute: &AttributeContent) -> String {
    match attribute {
        AttributeContent::Expression(spread) => format!("{{{}}}", code(&spread.value)),
        AttributeContent::Property(property) => {
            let value = property.value.as_ref().map(|value| match value {
                AttributeValue::Expression(expression) => code_in_any_order(&expression.value),
                AttributeValue::Literal(literal) => {
                    code_in_any_order(&literal.replace("&quot;", "\"").replace("&apos;", "'"))
                }
            });
            format!("{}={value:?}", property.name)
        }
    }
}

const fn is_block(node: &Node) -> bool {
    matches!(
        node,
        Node::Root(_)
            | Node::Blockquote(_)
            | Node::FootnoteDefinition(_)
            | Node::List(_)
            | Node::MdxjsEsm(_)
            | Node::Toml(_)
            | Node::Yaml(_)
            | Node::Code(_)
            | Node::Math(_)
            | Node::Heading(_)
            | Node::Table(_)
            | Node::ThematicBreak(_)
            | Node::TableRow(_)
            | Node::TableCell(_)
            | Node::ListItem(_)
            | Node::Definition(_)
            | Node::Paragraph(_)
    )
}

fn is_blank_text(node: &Node) -> bool {
    matches!(node, Node::Text(text) if text.value.trim().is_empty())
}

fn stands_alone(paragraph: &Node) -> bool {
    let Node::Paragraph(paragraph) = paragraph else {
        return false;
    };
    let markup = |node: &Node| {
        matches!(
            node,
            Node::MdxJsxTextElement(_) | Node::MdxTextExpression(_)
        )
    };
    paragraph.children.iter().any(markup)
        && paragraph
            .children
            .iter()
            .all(|child| markup(child) || is_blank_text(child))
}

fn has_blank_line(nodes: &[Node]) -> bool {
    nodes.windows(2).any(|pair| {
        let [before, after] = pair else { return false };
        before
            .position()
            .zip(after.position())
            .is_some_and(|(before, after)| after.start.line > before.end.line + 1)
    })
}

fn is_loose(items: &[Node]) -> bool {
    has_blank_line(items)
        || items.iter().any(|item| {
            item.children()
                .is_some_and(|children| has_blank_line(children))
        })
}

impl Outline {
    fn flush(&mut self) {
        if std::mem::take(&mut self.space) && self.inline {
            self.text(' ');
        }
        self.inline = true;
    }

    fn text(&mut self, c: char) {
        if let Some(Item::Text(text)) = self.items.last_mut() {
            text.push(c);
        } else {
            self.items.push(Item::Text(c.to_string()));
        }
    }

    fn edge(&mut self) {
        self.space = false;
        self.inline = false;
    }

    fn leaf(&mut self, leaf: String) {
        self.flush();
        self.items.push(Item::Leaf(leaf));
    }

    fn fence(&mut self, lang: Option<&str>, meta: Option<&str>, code: &str) {
        let code = code.trim_end();
        self.items.push(Item::Fence {
            lang: lang.map(str::to_owned),
            meta: meta.map(words),
            code: code
                .lines()
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join("\n"),
        });
    }

    fn prose(&mut self, value: &str) {
        for c in value.chars() {
            if c.is_whitespace() && c != '\u{a0}' {
                self.space = true;
                continue;
            }
            let previous = match self.items.last() {
                Some(Item::Text(text)) => text.chars().next_back(),
                _ => None,
            };
            if is_wide(Some(c)) || is_wide(previous) {
                self.space = false;
            }
            self.flush();
            self.text(c);
        }
    }

    fn children(&mut self, node: &Node) {
        for child in node.children().into_iter().flatten() {
            self.node(child);
        }
    }

    fn open(&mut self, node: &Node, name: String, block: bool) {
        self.items.push(Item::Open(name));
        if block {
            self.edge();
        }
        self.children(node);
        if block {
            self.edge();
        }
        self.items.push(Item::Close);
    }

    fn node(&mut self, node: &Node) {
        let block = is_block(node);
        if block {
            self.edge();
        }
        if stands_alone(node) {
            for child in node.children().into_iter().flatten() {
                if !is_blank_text(child) {
                    self.node(child);
                }
            }
            return;
        }
        match node {
            Node::Text(text) => self.prose(&text.value),
            Node::Break(_) => {
                self.edge();
                self.items.push(Item::Leaf("break".to_owned()));
            }
            Node::Yaml(_) | Node::Toml(_) => self.leaf("front matter".to_owned()),
            Node::ThematicBreak(_) => self.leaf("rule".to_owned()),
            Node::InlineCode(inline) => self.leaf(format!("code {}", words(&inline.value))),
            Node::Code(fence) => {
                self.fence(fence.lang.as_deref(), fence.meta.as_deref(), &fence.value);
            }
            Node::MdxjsEsm(module) => {
                let module = format!("module {}", code_in_any_order(&module.value));
                self.leaf(module);
            }
            Node::MdxFlowExpression(markdown::mdast::MdxFlowExpression { value, .. })
            | Node::MdxTextExpression(markdown::mdast::MdxTextExpression { value, .. }) => {
                if matches!(value.trim(), "\" \"" | "' '") {
                    self.space = true;
                } else {
                    self.leaf(format!("{{{}}}", code(value)));
                }
            }
            Node::Image(image) => self.leaf(format!(
                "image {} {} {:?}",
                words(&image.alt),
                image.url,
                image.title.as_deref().map(words)
            )),
            Node::ImageReference(image) => {
                self.leaf(format!(
                    "image {} [{}]",
                    words(&image.alt),
                    image.identifier
                ));
            }
            Node::FootnoteReference(reference) => {
                self.leaf(format!("footnote {}", reference.identifier));
            }
            Node::Definition(definition) => self.leaf(format!(
                "definition {} {} {:?}",
                definition.identifier,
                definition.url,
                definition.title.as_deref().map(words)
            )),
            Node::MdxJsxFlowElement(markdown::mdast::MdxJsxFlowElement {
                name,
                attributes,
                ..
            })
            | Node::MdxJsxTextElement(markdown::mdast::MdxJsxTextElement {
                name,
                attributes,
                ..
            }) => {
                let attributes: Vec<String> = attributes.iter().map(attribute).collect();
                self.open(node, format!("<{name:?} {attributes:?}>"), false);
            }
            _ => self.open(node, container(node), block),
        }
        if block {
            self.edge();
        }
    }
}

fn container(node: &Node) -> String {
    match node {
        Node::Heading(heading) => format!("heading {}", heading.depth),
        Node::List(list) => format!("list {:?} {}", list.start, is_loose(&list.children)),
        Node::ListItem(item) => format!("item {:?}", item.checked),
        Node::Table(table) => {
            let sides: Vec<&str> = table
                .align
                .iter()
                .map(|side| match side {
                    AlignKind::Left => "left",
                    AlignKind::Right => "right",
                    AlignKind::Center => "center",
                    AlignKind::None => "none",
                })
                .collect();
            format!("table {sides:?}")
        }
        Node::Link(link) => format!("link {} {:?}", link.url, link.title.as_deref().map(words)),
        Node::LinkReference(link) => format!("link [{}]", link.identifier),
        Node::FootnoteDefinition(note) => format!("footnote {}", note.identifier),
        Node::Blockquote(_) => "quote".to_owned(),
        Node::Paragraph(_) => "paragraph".to_owned(),
        Node::Emphasis(_) => "emphasis".to_owned(),
        Node::Strong(_) => "strong".to_owned(),
        Node::Delete(_) => "delete".to_owned(),
        Node::TableRow(_) => "row".to_owned(),
        Node::TableCell(_) => "cell".to_owned(),
        _ => "other".to_owned(),
    }
}

fn legacy_outline(source: &str) -> Result<Vec<Item>, &'static str> {
    let root = legacy::Parser::new(source).parse()?;
    let mut outline = Outline::default();
    for child in &root.children {
        outline.legacy(child)?;
    }
    Ok(outline.items)
}

fn leaves_fence_open(value: &str) -> bool {
    let mut open: Option<&str> = None;
    for line in value.lines() {
        let line = line.trim_start();
        let run = line.len() - line.trim_start_matches(['`', '~']).len();
        let (fence, info) = line.split_at(run);
        match open {
            Some(opened) if fence.starts_with(opened) && info.trim().is_empty() => open = None,
            None if run >= 3 && !info.contains('`') => open = Some(fence),
            _ => {}
        }
    }
    open.is_some()
}

impl Outline {
    fn legacy(&mut self, node: &legacy::Node) -> Result<(), &'static str> {
        let block = !matches!(
            node.kind,
            Kind::Text { .. }
                | Kind::Break
                | Kind::Link { .. }
                | Kind::Image { .. }
                | Kind::LinkReference { .. }
                | Kind::ImageReference { .. }
                | Kind::FootnoteReference(_)
                | Kind::Strong
                | Kind::Emphasis
                | Kind::Delete
                | Kind::InlineCode(_)
                | Kind::InlineMath(_)
                | Kind::WikiLink(_)
                | Kind::EsComment(_)
                | Kind::Html(_)
                | Kind::Liquid(_)
        );
        if block {
            self.edge();
        }
        match &node.kind {
            Kind::Text { value, .. } => self.prose(value),
            Kind::Html(value) | Kind::Jsx(value) => {
                if leaves_fence_open(value) {
                    return Err("a code block in its JSX has a blank line");
                }
                self.leaf(format!("markup {}", code_in_any_order(value)));
            }
            Kind::Import(value) | Kind::Export(value) => {
                self.leaf(format!("module {}", code_in_any_order(value)));
            }
            Kind::Code {
                lang, meta, value, ..
            } => self.fence(lang.as_deref(), meta.as_deref(), value),
            Kind::List { start, ordered, .. } => {
                self.legacy_children(node, format!("list {ordered} {start}"))?;
            }
            Kind::ListItem { checked, .. } => {
                self.legacy_children(node, format!("item {checked:?}"))?;
            }
            Kind::InlineCode(value)
            | Kind::InlineMath(value)
            | Kind::Math(value)
            | Kind::Liquid(value)
            | Kind::EsComment(value)
            | Kind::WikiLink(value) => self.leaf(words(value)),
            Kind::Image {
                alt, url, title, ..
            } => {
                let title = title.as_deref().map(words);
                self.leaf(format!("image {} {url} {title:?}", words(alt)));
            }
            Kind::ImageReference { label, alt, .. } => {
                self.leaf(format!("image {} [{}]", words(alt), words(label)));
            }
            Kind::LinkReference { label, .. } => {
                self.legacy_children(node, format!("link [{}]", words(label)))?;
            }
            Kind::Definition { label, url, title } => {
                let title = title.as_deref().map(words);
                self.leaf(format!("definition [{}] {url} {title:?}", words(label)));
            }
            kind => self.legacy_children(node, format!("{kind:?}"))?,
        }
        if block {
            self.edge();
        }
        Ok(())
    }

    fn legacy_children(&mut self, node: &legacy::Node, name: String) -> Result<(), &'static str> {
        self.items.push(Item::Open(name));
        for child in &node.children {
            self.legacy(child)?;
        }
        self.items.push(Item::Close);
        Ok(())
    }
}
