use std::cell::Cell;
use std::sync::Once;
use std::sync::mpsc::channel;

use anyhow::{Result, anyhow};
use markdown::mdast::{AlignKind, AttributeContent, AttributeValue, Node};
use markdown::message::{Message, Place};
use markdown::{Constructs, MdxExpressionKind, MdxSignal, ParseOptions};
use oxc_allocator::Allocator;
use oxc_formatter_core::spec::{cjk, parse_front_matter, split_bom};
use oxc_formatter_markdown::mdx::Markup;
use oxc_parser::Parser;
use oxc_span::SourceType;

use super::oxc::Language;

const PASSES: usize = 4;

#[derive(Debug)]
pub(crate) struct Kept(String);

impl std::fmt::Display for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Kept {}

pub(crate) fn format(
    text: &str,
    pass: &dyn Fn(&str, Markup) -> Result<String>,
    format_code: FormatCode<'_>,
) -> Result<String> {
    let attempt = |markup| settled(text, &|text| pass(text, markup), format_code);
    for markup in [Markup::Formatted, Markup::Checked] {
        match attempt(markup) {
            Ok(formatted) if formatted == text || markup == Markup::Formatted => {
                return Ok(formatted);
            }
            Ok(formatted) => return format(&formatted, pass, format_code),
            Err(_) => {}
        }
    }
    let formatted = attempt(Markup::AsWritten)?;
    if formatted == text {
        Ok(formatted)
    } else {
        format(&formatted, pass, format_code)
    }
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
            check(text, &formatted, format_code)?;
            return Ok(formatted);
        }
        formatted = again;
    }
    Err(kept("formatting it again keeps changing it"))
}

pub(crate) fn check(before: &str, after: &str, format_code: FormatCode<'_>) -> Result<()> {
    same_meaning(before, after, format_code).map_err(kept)
}

pub(crate) fn kept(reason: impl Into<String>) -> anyhow::Error {
    anyhow!(Kept(reason.into()))
}

pub(crate) fn has_pragma(text: &str) -> bool {
    let body = parse_front_matter(text).map_or(Some(text), |matter| text.get(matter.raw.len()..));
    let head = body.unwrap_or_default().trim_start();
    let html = head
        .strip_prefix("<!--")
        .and_then(|rest| rest.split_once("-->"));
    let expression = head
        .strip_prefix('{')
        .and_then(|rest| rest.trim_start().strip_prefix("/*"))
        .and_then(|rest| rest.split_once("*/"))
        .filter(|(_, rest)| rest.trim_start().starts_with('}'));
    let comment = html.or(expression).map(|(comment, _)| comment);
    comment.is_some_and(|comment| {
        comment
            .lines()
            .any(|line| matches!(line.trim(), "@format" | "@prettier"))
    })
}

type FormatCode<'f> = &'f dyn Fn(Language, &str) -> Option<String>;

fn same_meaning(before: &str, after: &str, format_code: FormatCode<'_>) -> Result<(), String> {
    let before = readable(before);
    let after = readable(after);
    if before == after {
        return Ok(());
    }
    let read = contained(move || {
        let expected = outline(&before).map_err(|error| format!("MDX cannot read it: {error}"))?;
        let found = outline(&after)
            .map_err(|error| format!("MDX could not read it once formatted: {error}"))?;
        Ok((expected, found))
    });
    let (expected, found) =
        read.unwrap_or_else(|| Err("the MDX parser failed on it".to_owned()))?;
    let same = expected.len() == found.len()
        && expected
            .iter()
            .zip(&found)
            .all(|(expected, found)| same_item(expected, found, format_code));
    if same {
        Ok(())
    } else {
        Err("formatting it would change what MDX reads".to_owned())
    }
}

type OnPanic = Box<dyn FnOnce()>;

thread_local! {
    static ON_PANIC: Cell<Option<OnPanic>> = const { Cell::new(None) };
}

static HOOK: Once = Once::new();

fn stop_thread() -> ! {
    loop {
        std::thread::park();
    }
}

fn contained<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let Some(report) = ON_PANIC.take() else {
                return previous(info);
            };
            report();
            stop_thread();
        }));
    });
    let (sender, receiver) = channel();
    let spawned = std::thread::Builder::new()
        .stack_size(super::STACK_SIZE)
        .spawn(move || {
            let failed = sender.clone();
            ON_PANIC.set(Some(Box::new(move || drop(failed.send(None)))));
            let done = work();
            drop(ON_PANIC.take());
            drop(sender.send(Some(done)));
        });
    spawned.ok().and_then(|_| receiver.recv().ok().flatten())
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
    let language = match lang.as_deref() {
        Some("toml") => Some(Language::Toml),
        lang => lang.and_then(Language::embedded),
    };
    let Some(language) = language else {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Braces {
    Balanced,
    AnyCount,
}

fn incomplete() -> MdxSignal {
    MdxSignal::Eof(
        "this is not valid JavaScript".to_owned(),
        Box::default(),
        Box::default(),
    )
}

fn parses(code: &str) -> MdxSignal {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, code, SourceType::jsx()).parse();
    if parsed.diagnostics.is_empty() {
        MdxSignal::Ok
    } else {
        incomplete()
    }
}

fn parses_expression(code: &str, kind: &MdxExpressionKind, braces: Braces) -> MdxSignal {
    if braces == Braces::Balanced && code.matches('{').count() > code.matches('}').count() {
        return incomplete();
    }
    match kind {
        MdxExpressionKind::AttributeExpression => parses(&format!("({{{code}}})")),
        MdxExpressionKind::Expression => parses(&format!("[{code}]")),
        MdxExpressionKind::AttributeValueExpression => parses(&format!("({code})")),
    }
}

fn readable(source: &str) -> String {
    let source = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(source.len());
    let mut rest = split_bom(&source).1.trim_end();
    while let Some((before, after)) = rest.split_once("<!--")
        && let Some((comment, after)) = after.split_once("-->")
    {
        out.extend([before, "{/*", comment, "*/}"]);
        rest = after;
    }
    out + rest
}

fn whole_ampersands(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for (index, c) in source.char_indices() {
        out.push(c);
        let rest = source.get(index + 1..).unwrap_or_default();
        if c == '&'
            && rest
                .trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '#')
                .starts_with(['"', '\''])
        {
            out.push_str("amp;");
        }
    }
    out
}

fn outline(source: &str) -> Result<Vec<Item>, String> {
    outline_with(source, Braces::Balanced).or_else(|_| outline_with(source, Braces::AnyCount))
}

fn outline_with(source: &str, braces: Braces) -> Result<Vec<Item>, String> {
    let options = ParseOptions {
        constructs: Constructs {
            gfm_autolink_literal: true,
            gfm_footnote_definition: true,
            gfm_label_start_footnote: true,
            gfm_strikethrough: true,
            gfm_table: true,
            gfm_task_list_item: true,
            ..Constructs::mdx()
        },
        mdx_esm_parse: Some(Box::new(parses)),
        mdx_expression_parse: Some(Box::new(move |code, kind| {
            parses_expression(code, kind, braces)
        })),
        ..ParseOptions::default()
    };
    let mut outline = Outline::default();
    let body = outline.front_matter(source)?;
    outline.blank_lines = body.lines().map(is_blank_line).collect();
    let root = markdown::to_mdast(&whole_ampersands(&body), &options)
        .map_err(|error| format!("{}: {}", place(&error), error.reason))?;
    outline.children(&root);
    Ok(outline.items)
}

fn place(error: &Message) -> String {
    match error.place.as_deref() {
        Some(Place::Point(point)) => format!("line {}", point.line),
        Some(Place::Position(position)) => format!("line {}", position.start.line),
        None => "the file".to_owned(),
    }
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
    blank_lines: Vec<bool>,
}

fn is_wide(c: Option<char>) -> bool {
    c.is_some_and(|c| cjk::is_cjk(c) && !cjk::is_hangul(c))
}

fn code(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for line in value.split_inclusive('\n') {
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            let escapes_quote = c == '\\' && matches!(chars.peek(), Some('"' | '\'' | '`'));
            if !(escapes_quote || c.is_whitespace() || ";,()'\"`".contains(c)) {
                out.extend(c.to_lowercase());
            }
        }
        let has_comment = line
            .match_indices("//")
            .any(|(at, _)| !line.get(..at).unwrap_or_default().ends_with(':'));
        if has_comment && line.ends_with('\n') {
            out.push('\n');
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

fn is_blank_line(line: &str) -> bool {
    line.trim_matches([' ', '\t', '>']).is_empty()
}

impl Outline {
    fn front_matter(&mut self, source: &str) -> Result<String, String> {
        let unclosed = || Err("its front matter does not end".to_owned());
        let Some(front_matter) = parse_front_matter(source) else {
            let first = source.lines().next().unwrap_or_default().trim_end();
            return if matches!(first, "---" | "+++") {
                unclosed()
            } else {
                Ok(source.to_owned())
            };
        };
        let body = source.get(front_matter.raw.len()..).unwrap_or_default();
        if !body.lines().next().unwrap_or_default().trim().is_empty() {
            return unclosed();
        }
        let default = if front_matter.start_delimiter == "+++" {
            "toml"
        } else {
            "yaml"
        };
        let language = front_matter.explicit_language.unwrap_or(default);
        self.fence(Some(language), None, front_matter.value);
        Ok("\n".repeat(front_matter.raw.matches('\n').count()) + body)
    }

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

    const fn edge(&mut self) {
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
            _ => self.open(node, self.container(node), block),
        }
        if block {
            self.edge();
        }
    }

    fn follows_blank_line(&self, node: &Node) -> bool {
        node.position()
            .and_then(|position| position.start.line.checked_sub(2))
            .and_then(|line| self.blank_lines.get(line))
            .is_some_and(|blank| *blank)
    }

    fn is_loose(&self, items: &[Node]) -> bool {
        let is_parted = |nodes: &[Node]| {
            nodes
                .iter()
                .skip(1)
                .any(|node| self.follows_blank_line(node))
        };
        is_parted(items)
            || items
                .iter()
                .any(|item| item.children().is_some_and(|children| is_parted(children)))
    }

    fn container(&self, node: &Node) -> String {
        match node {
            Node::Heading(heading) => format!("heading {}", heading.depth),
            Node::List(list) => format!("list {:?} {}", list.start, self.is_loose(&list.children)),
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
            Node::FootnoteDefinition(footnote) => format!("footnote {}", footnote.identifier),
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
}
