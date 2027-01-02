mod admonitions;

use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use std::sync::Once;
use std::sync::mpsc::channel;

use anyhow::Result;
use markdown::mdast::{AlignKind, AttributeContent, AttributeValue, Node};
use markdown::message::{Message, Place};
use markdown::{Constructs, MdxExpressionKind, MdxSignal, ParseOptions};
use oxc_formatter_core::spec::{parse_front_matter, split_bom};
use oxc_formatter_markdown::mdx::{
    Marker, Markup, Reading, Script, is_balanced, marker, module_end,
};
use rasp_write::stack;

use super::Left;
use super::oxc::Language;
use super::same_js::{self, Code};
use crate::skipped::{UNREADABLE, UNSAFE};
use admonitions::{Admonitions, Line, width_from};

const PASSES: usize = 4;

pub(crate) fn format(
    text: &str,
    pass: &dyn Fn(&str, Markup) -> Result<String>,
    format_code: FormatCode<'_>,
) -> Result<String> {
    let expected = read(text).map_err(|error| kept(unreadable(&error)))?;
    let attempt = |markup| settled(text, &expected, &|text| pass(text, markup), format_code);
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
    expected: &Outlined,
    pass: &dyn Fn(&str) -> Result<String>,
    format_code: FormatCode<'_>,
) -> Result<String> {
    let mut formatted = pass(text)?;
    for _ in 0..PASSES {
        let again = pass(&formatted)?;
        if again == formatted {
            if readable(text) != readable(&formatted) {
                reads_the_same(expected, &formatted, format_code).map_err(kept)?;
            }
            return Ok(formatted);
        }
        formatted = again;
    }
    Err(kept("formatting it again keeps changing it"))
}

pub(crate) fn check(before: &str, after: &str, format_code: FormatCode<'_>) -> Result<()> {
    same_meaning(before, after, format_code).map_err(kept)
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

pub(crate) fn kept(reason: impl std::fmt::Display) -> anyhow::Error {
    Left(format!("{UNSAFE}{reason}")).into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lines {
    AsSet,
    Shortest,
}

type FormatCode<'f> = &'f dyn Fn(Language, &str, Lines) -> Option<String>;

fn read(text: &str) -> Result<Outlined, String> {
    let text = readable(text);
    contained(move || outline(&text))
        .unwrap_or_else(|| Err("the MDX parser failed on it".to_owned()))
}

fn reads_the_same(
    expected: &Outlined,
    after: &str,
    format_code: FormatCode<'_>,
) -> Result<(), String> {
    let found =
        read(after).map_err(|error| format!("MDX could not read it once formatted: {error}"))?;
    let (expected_items, found) = (&expected.items, &found.items);
    let other = expected_items
        .iter()
        .zip(found)
        .position(|(expected, found)| !same_item(expected, found, format_code))
        .or_else(|| {
            (expected_items.len() != found.len()).then(|| expected_items.len().min(found.len()))
        });
    let Some(other) = other else {
        return Ok(());
    };
    let place = expected
        .line_of(other)
        .map_or_else(String::new, |line| format!(" at line {line}"));
    Err(format!("formatting it would change what MDX reads{place}"))
}

fn same_meaning(before: &str, after: &str, format_code: FormatCode<'_>) -> Result<(), String> {
    if readable(before) == readable(after) {
        return Ok(());
    }
    let expected = read(before).map_err(|error| unreadable(&error))?;
    reads_the_same(&expected, after, format_code)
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

pub(crate) fn place_panic_hook() {
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let Some(report) = ON_PANIC.take() else {
                return previous(info);
            };
            report();
            if cfg!(panic = "abort") {
                stop_thread();
            }
        }));
    });
}

fn contained<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    place_panic_hook();
    let (sender, receiver) = channel();
    let stack = stack::smallest_in_use().min(stack::SMALLEST);
    let spawned = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let failed = sender.clone();
            ON_PANIC.set(Some(Box::new(move || drop(failed.send(None)))));
            let done = work();
            drop(ON_PANIC.take());
            drop(sender.send(Some(done)));
        });
    let thread = spawned.ok()?;
    let done = receiver.recv().ok().flatten()?;
    thread.join().ok().map(|()| done)
}

fn same_item(expected: &Item, found: &Item, format_code: FormatCode<'_>) -> bool {
    if expected == found {
        return true;
    }
    match (expected, found) {
        (
            Item::Fence {
                lang, meta, code, ..
            },
            Item::Fence {
                lang: found_lang,
                meta: found_meta,
                code: found_code,
                lost_columns,
            },
        ) => {
            lang == found_lang
                && meta == found_meta
                && (code == found_code
                    || fence_language(lang.as_deref()).is_some_and(|language| {
                        let is_same = |lines| {
                            format_code(language, code, lines)
                                .zip(format_code(language, found_code, lines))
                                .filter(|(expected, found)| expected == found)
                        };
                        is_same(Lines::AsSet).map_or_else(
                            || !lost_columns && is_same(Lines::Shortest).is_some(),
                            |(_, found)| !lost_columns || indents(&found).eq(indents(found_code)),
                        )
                    }))
        }
        (Item::Code(kind, expected), Item::Code(found_kind, found)) => {
            kind == found_kind && same_code(*kind, expected, found, format_code)
        }
        (
            Item::Element { name, attributes },
            Item::Element {
                name: found_name,
                attributes: found_attributes,
            },
        ) => {
            name == found_name
                && attributes.len() == found_attributes.len()
                && attributes
                    .iter()
                    .zip(found_attributes)
                    .all(|(expected, found)| same_attribute(expected, found, format_code))
        }
        _ => false,
    }
}

fn indents(code: &str) -> impl Iterator<Item = &str> {
    code.trim_end().lines().map(|line| {
        line.strip_suffix(line.trim_start_matches([' ', '\t']))
            .unwrap_or_default()
    })
}

fn fence_language(lang: Option<&str>) -> Option<Language> {
    match lang {
        Some("toml") => Some(Language::Toml),
        lang => lang.and_then(Language::embedded),
    }
}

fn same_code(code: Code, expected: &str, found: &str, format_code: FormatCode<'_>) -> bool {
    let script = Language::embedded("jsx");
    same_js::same(code, expected, found, &|code| {
        format_code(script?, code, Lines::AsSet)
    })
}

fn same_attribute(expected: &Attribute, found: &Attribute, format_code: FormatCode<'_>) -> bool {
    match (expected, found) {
        (Attribute::Spread(expected), Attribute::Spread(found)) => {
            same_code(Code::Spread, expected, found, format_code)
        }
        (Attribute::Code(name, expected), Attribute::Code(found_name, found)) => {
            name == found_name && same_code(Code::Expression, expected, found, format_code)
        }
        _ => expected == found,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Braces {
    Balanced,
    AnyCount,
}

const UNFINISHED_CODE: usize = 32 << 20;
const TOO_LONG: &str = "the code that starts here is too long to read";

fn unreadable(error: &str) -> String {
    let reader = if error.ends_with(TOO_LONG) {
        "rasp"
    } else {
        "MDX"
    };
    format!("{reader} {UNREADABLE}{error}")
}

struct Reader {
    braces: Braces,
    left: Rc<Cell<usize>>,
    marks: Option<Marks>,
}

impl Reader {
    fn module(&self, code: &str) -> MdxSignal {
        let is_whole = self.braces == Braces::AnyCount || is_balanced(code);
        self.signal(is_whole, Script::Module, code)
    }

    fn expression(&self, code: &str, kind: &MdxExpressionKind) -> MdxSignal {
        let script = match kind {
            MdxExpressionKind::AttributeExpression => Script::Spread,
            MdxExpressionKind::Expression => Script::Expression,
            MdxExpressionKind::AttributeValueExpression => Script::AttributeValue,
        };
        self.signal(true, script, code)
    }

    fn reads(&self, node: &Node) -> bool {
        let reads = |script: Script, code: &str| script.reads(&unmarked(code, self.marks));
        let attributes = match node {
            Node::MdxFlowExpression(markdown::mdast::MdxFlowExpression { value, .. })
            | Node::MdxTextExpression(markdown::mdast::MdxTextExpression { value, .. }) => {
                return reads(Script::Expression, value);
            }
            Node::MdxJsxFlowElement(element) => element.attributes.as_slice(),
            Node::MdxJsxTextElement(element) => element.attributes.as_slice(),
            _ => &[],
        };
        attributes.iter().all(|attribute| match attribute {
            AttributeContent::Expression(spread) => reads(Script::Spread, &spread.value),
            AttributeContent::Property(property) => match &property.value {
                Some(AttributeValue::Expression(code)) => {
                    reads(Script::AttributeValue, &code.value)
                }
                Some(AttributeValue::Literal(_)) | None => true,
            },
        }) && node
            .children()
            .into_iter()
            .flatten()
            .all(|child| self.reads(child))
    }

    fn signal(&self, is_whole: bool, script: Script, code: &str) -> MdxSignal {
        if is_whole {
            match script.read(&unmarked(code, self.marks)) {
                Reading::Whole => return MdxSignal::Ok,
                Reading::Broken if script != Script::Module => {
                    let reason = "this is not valid JavaScript".to_owned();
                    return MdxSignal::Error(reason, 0, Box::default(), Box::default());
                }
                Reading::Broken | Reading::Unfinished => {}
            }
        }
        let left = self.left.get().saturating_sub(code.len());
        self.left.set(left);
        if left > 0 {
            MdxSignal::Eof(
                "this is not valid JavaScript".to_owned(),
                Box::default(),
                Box::default(),
            )
        } else {
            MdxSignal::Error(TOO_LONG.to_owned(), 0, Box::default(), Box::default())
        }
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

fn heading_id(line: &str) -> Option<usize> {
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    let at = line.find("{#")?;
    let is_escaped = line.get(..at)?.ends_with('\\');
    ((1..=6).contains(&hashes) && !is_escaped).then_some(at)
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

fn outline(source: &str) -> Result<Outlined, String> {
    let left = Rc::new(Cell::new(UNFINISHED_CODE));
    outline_with(source, Braces::Balanced, &left).or_else(|error| {
        if left.get() == 0 {
            return Err(error);
        }
        outline_with(source, Braces::AnyCount, &left)
    })
}

fn outline_with(source: &str, braces: Braces, left: &Rc<Cell<usize>>) -> Result<Outlined, String> {
    let mut outline = Outline::default();
    let body = outline.front_matter(source)?;
    outline.blank_lines = body.lines().map(is_blank_line).collect();
    let marks = Marks::unused_in(source);
    let body = marks.map_or_else(|| Ok(body.clone()), |marks| marks.put(&body))?;
    let [modules, expressions, reader] = [(); 3].map(|()| Reader {
        braces,
        left: Rc::clone(left),
        marks,
    });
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
        mdx_esm_parse: Some(Box::new(move |code| modules.module(code))),
        mdx_expression_parse: (braces == Braces::AnyCount).then(
            || -> Box<markdown::MdxExpressionParse> {
                Box::new(move |code, kind| expressions.expression(code, kind))
            },
        ),
        ..ParseOptions::default()
    };
    outline.source = whole_ampersands(&body);
    let root = markdown::to_mdast(&outline.source, &options)
        .map_err(|error| format!("{}: {}", place(&error), error.reason))?;
    if braces == Braces::Balanced && !reader.reads(&root) {
        return Err("this is not valid JavaScript".to_owned());
    }
    outline.children(&root);
    for item in &mut outline.items {
        item.unmark(marks);
    }
    Ok(Outlined {
        items: outline.items,
        starts: outline.starts,
    })
}

#[derive(Clone, Copy)]
struct Marks {
    blank_line: char,
    open: char,
    close: char,
    marker: char,
    outside: char,
}

impl Marks {
    fn unused_in(source: &str) -> Option<Self> {
        let mut unused = ('\u{E000}'..='\u{F8FF}').filter(|mark| !source.contains(*mark));
        Some(Self {
            blank_line: unused.next()?,
            open: unused.next()?,
            close: unused.next()?,
            marker: unused.next()?,
            outside: unused.next()?,
        })
    }

    fn put(self, body: &str) -> Result<String, String> {
        let mut body = self.prepared(body)?;
        for quote in ['"', '\'', '`'] {
            for (brace, mark) in [('{', self.open), ('}', self.close)] {
                body = body.replace(
                    &format!("{{{quote}{brace}{quote}}}"),
                    &format!("{{{quote}{mark}{quote}}}"),
                );
            }
        }
        Ok(body)
    }

    fn attributes(self, text: &str) -> String {
        let end = text.trim_end();
        let start = end.find("]{").map(|at| at + 1).or_else(|| end.find('{'));
        let attributes = start.and_then(|at| text.split_at_checked(at));
        match attributes {
            Some((before, attributes))
                if end.ends_with('}')
                    && before.ends_with(|c: char| c == ']' || c.is_alphanumeric()) =>
            {
                let attributes = attributes
                    .replace('{', &self.open.to_string())
                    .replace('}', &self.close.to_string());
                format!("{before}{attributes}")
            }
            _ => text.to_owned(),
        }
    }

    fn with_lost_columns(self, line: &str) -> Cow<'static, str> {
        let text = line.trim_end();
        let end = line.strip_prefix(text).unwrap_or_default();
        let mark = (!text.is_empty()).then_some(self.blank_line);
        Cow::Owned(text.chars().chain(mark).chain(end.chars()).collect())
    }

    fn prepared(self, body: &str) -> Result<String, String> {
        let mut out = String::with_capacity(body.len());
        let mut admonitions = Admonitions::default();
        let mut starts = true;
        let mut rest = body;
        while !rest.is_empty() {
            if starts
                && !admonitions.is_in_code()
                && (rest.starts_with("import ") || rest.starts_with("export "))
                && let Some(end) = module_end(rest)
                && let Some((code, after)) = rest.split_at_checked(end)
            {
                for (index, line) in code.split('\n').enumerate() {
                    if index > 0 {
                        out.push('\n');
                    }
                    out.push_str(line);
                    if line.trim().is_empty() {
                        out.push(self.blank_line);
                    }
                }
                rest = after;
                starts = false;
                continue;
            }
            let (line, after) = rest.split_at(rest.find('\n').map_or(rest.len(), |at| at + 1));
            starts = line.trim().is_empty();
            let was_in_code = admonitions.is_in_code();
            let read = admonitions.read(line)?;
            let is_code = was_in_code && admonitions.is_in_code();
            let line = match admonitions.dedented(line) {
                Cow::Owned(line) if is_code => self.with_lost_columns(&line),
                line => line,
            };
            let line = &*line;
            match read {
                Line::Marker { before, text } => {
                    out.extend([&*admonitions.dedented(&before), "###### "]);
                    out.push(self.marker);
                    out.push_str(&self.attributes(text));
                }
                Line::Outside => {
                    let text = line.trim_end();
                    out.push_str(text);
                    out.push(self.outside);
                    out.push_str(line.strip_prefix(text).unwrap_or_default());
                }
                Line::Code => out.push_str(line),
                Line::Plain => match heading_id(line).and_then(|at| line.split_at_checked(at)) {
                    Some((before, id)) => out.extend([before, "\\", id]),
                    None => out.push_str(line),
                },
            }
            rest = after;
        }
        Ok(out)
    }
}

fn unmarked(text: &str, marks: Option<Marks>) -> Cow<'_, str> {
    match marks {
        Some(marks) if text.contains([marks.blank_line, marks.open, marks.close, marks.marker]) => {
            Cow::Owned(
                text.replace(&format!("###### {}", marks.marker), "")
                    .replace([marks.blank_line, marks.marker], "")
                    .replace(marks.open, "{")
                    .replace(marks.close, "}"),
            )
        }
        _ => Cow::Borrowed(text),
    }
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
        lost_columns: bool,
    },
    Leaf(String),
    Text(String),
    Code(Code, String),
    Element {
        name: Option<String>,
        attributes: Vec<Attribute>,
    },
}

impl Item {
    fn unmark(&mut self, marks: Option<Marks>) {
        let clean = |text: &mut String| {
            if let Cow::Owned(clean) = unmarked(text, marks) {
                *text = clean;
            }
        };
        match self {
            Self::Close => {}
            Self::Fence {
                code, lost_columns, ..
            } => {
                *lost_columns = marks.is_some_and(|marks| code.contains(marks.blank_line));
                clean(code);
            }
            Self::Open(text) | Self::Leaf(text) | Self::Text(text) | Self::Code(_, text) => {
                clean(text);
            }
            Self::Element { attributes, .. } => {
                for attribute in attributes {
                    match attribute {
                        Attribute::Flag(_) => {}
                        Attribute::Text(_, text)
                        | Attribute::Code(_, text)
                        | Attribute::Spread(text) => clean(text),
                    }
                }
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Attribute {
    Flag(String),
    Text(String, String),
    Code(String, String),
    Spread(String),
}

struct Outlined {
    items: Vec<Item>,
    starts: Vec<(usize, usize)>,
}

impl Outlined {
    fn line_of(&self, item: usize) -> Option<usize> {
        let after = self.starts.partition_point(|(start, _)| *start <= item);
        Some(self.starts.get(after.checked_sub(1)?)?.1)
    }
}

#[derive(Default)]
struct Outline {
    items: Vec<Item>,
    starts: Vec<(usize, usize)>,
    space: Option<char>,
    inline: bool,
    keeps_lines: bool,
    blank_lines: Vec<bool>,
    source: String,
    labels: OnceCell<Vec<(usize, usize)>>,
    quotes: usize,
    keeps_breaks: bool,
}

fn labels(source: &str) -> Vec<(usize, usize)> {
    let mut open = Vec::new();
    let mut labels = Vec::new();
    for (index, mark) in source.match_indices(['[', ']', '\n']) {
        match mark {
            "[" => open.push(index),
            "]" => labels.extend(open.pop().map(|start| (start, index))),
            _ => open.clear(),
        }
    }
    labels
}

enum Nested {
    Code(usize),
    Template,
}

fn tabs_in_templates(code: &str) -> Vec<usize> {
    let mut open = vec![Nested::Code(0)];
    let mut tabs = Vec::new();
    let mut rest = code;
    while let Some(c) = rest.chars().next() {
        let mut len = c.len_utf8();
        let is_nested = open.len() > 1;
        match (open.last_mut(), c) {
            (Some(Nested::Template), '\\') => {
                len += rest
                    .get(len..)
                    .and_then(|rest| rest.chars().next())
                    .map_or(0, char::len_utf8);
            }
            (Some(Nested::Template), '`') => drop(open.pop()),
            (Some(Nested::Template), '$') if rest.starts_with("${") => {
                open.push(Nested::Code(0));
                len = 2;
            }
            (Some(Nested::Template), '\n') => {
                let indent = rest
                    .chars()
                    .skip(1)
                    .take_while(|c| matches!(c, ' ' | '\t' | '>'));
                tabs.push(indent.filter(|c| *c == '\t').count());
            }
            (Some(Nested::Code(_)), '`') => open.push(Nested::Template),
            (Some(Nested::Code(depth)), '{') => *depth += 1,
            (Some(Nested::Code(0)), '}') if is_nested => drop(open.pop()),
            (Some(Nested::Code(depth)), '}') => *depth = depth.saturating_sub(1),
            (Some(Nested::Code(_)), '/') if rest.starts_with("//") => {
                len = rest.find('\n').unwrap_or(rest.len());
            }
            (Some(Nested::Code(_)), '/') if rest.starts_with("/*") => {
                len = rest
                    .get(2..)
                    .and_then(|inside| inside.find("*/"))
                    .map_or(rest.len(), |end| end + 4);
            }
            (Some(Nested::Code(_)), quote @ ('"' | '\'')) => len = string_len(rest, quote),
            _ => {}
        }
        rest = rest.get(len..).unwrap_or_default();
    }
    tabs
}

fn string_len(text: &str, quote: char) -> usize {
    let line = text.lines().next().unwrap_or_default();
    line.char_indices()
        .skip(1)
        .find(|(index, c)| {
            *c == quote
                && !line
                    .get(..*index)
                    .is_some_and(|before| before.ends_with('\\'))
        })
        .map_or(1, |(index, _)| index + 1)
}

const fn is_outside_bmp(c: char) -> bool {
    c.len_utf16() > 1
}

fn unclear_marks(text: &str) -> Vec<String> {
    let mut marks = Vec::new();
    let mut before = ' ';
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if !matches!(c, '*' | '_' | '~') {
            before = c;
            rest = rest.get(c.len_utf8()..).unwrap_or_default();
            continue;
        }
        let after = rest.trim_start_matches(c);
        let run = rest.len() - after.len();
        let next = after.chars().next().unwrap_or(' ');
        if (is_outside_bmp(before) || is_outside_bmp(next))
            && !before.is_whitespace()
            && !next.is_whitespace()
        {
            marks.push(format!("{before}{c}{run}{next}"));
        }
        before = c;
        rest = after;
    }
    marks
}

const LINE_ELEMENTS: [&str; 11] = [
    "code", "console", "diagram", "katex", "latex", "listing", "math", "mermaid", "shell",
    "snippet", "terminal",
];

fn keeps_lines(name: Option<&str>, attributes: &[AttributeContent]) -> bool {
    let name = name.unwrap_or_default();
    let is_component = name.contains(|c: char| c.is_ascii_uppercase());
    let name = name.to_ascii_lowercase();
    matches!(name.as_str(), "code" | "pre" | "textarea")
        || is_component && LINE_ELEMENTS.iter().any(|element| name.contains(element))
        || attributes.iter().any(|attribute| {
            let value = match attribute {
                AttributeContent::Expression(spread) => Some(&spread.value),
                AttributeContent::Property(property) => match &property.value {
                    Some(AttributeValue::Literal(value)) => Some(value),
                    Some(AttributeValue::Expression(expression)) => Some(&expression.value),
                    None => None,
                },
            };
            value.is_some_and(|value| {
                ["whitespace-pre", "white-space", "whiteSpace"]
                    .iter()
                    .any(|style| value.contains(style))
            })
        })
}

fn attribute(attribute: &AttributeContent) -> Attribute {
    let property = match attribute {
        AttributeContent::Expression(spread) => return Attribute::Spread(spread.value.clone()),
        AttributeContent::Property(property) => property,
    };
    let name = property.name.clone();
    let text = match &property.value {
        None => return Attribute::Flag(name),
        Some(AttributeValue::Literal(literal)) => literal.clone(),
        Some(AttributeValue::Expression(expression)) => {
            match same_js::string_value(&expression.value) {
                Some(text) => text,
                None => return Attribute::Code(name, expression.value.clone()),
            }
        }
    };
    let text = if same_js::holds_class_names(&name) {
        same_js::class_names(&text)
    } else {
        text
    };
    Attribute::Text(name, text)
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

fn is_space(expression: &str) -> bool {
    matches!(expression.trim(), "\" \"" | "' '")
}

fn is_blank_text(node: &Node) -> bool {
    matches!(node, Node::Text(text) if text.value.trim_ascii().is_empty())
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
        if let Some(space) = self.space.take()
            && self.inline
        {
            self.text(space);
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

    fn explicit_space(&mut self) {
        self.inline = true;
        self.space = Some(' ');
        self.flush();
    }

    const fn edge(&mut self) {
        self.space = None;
        self.inline = false;
    }

    fn leaf(&mut self, leaf: String) {
        self.flush();
        self.items.push(Item::Leaf(leaf));
    }

    fn fence(&mut self, lang: Option<&str>, meta: Option<&str>, code: &str) {
        self.items.push(Item::Fence {
            lang: lang.map(str::to_owned),
            meta: meta.map(str::to_owned),
            code: code.to_owned(),
            lost_columns: false,
        });
    }

    fn prose(&mut self, value: &str) {
        if self.keeps_lines {
            self.leaf(format!("lines {value}"));
            return;
        }
        for c in value.chars() {
            if c.is_ascii_whitespace() {
                if c == '\n' && self.keeps_breaks {
                    self.space = Some(c);
                }
                let _ = self.space.get_or_insert(' ');
                continue;
            }
            self.flush();
            self.text(c);
        }
    }

    fn children(&mut self, node: &Node) {
        let mut below_table = false;
        let mut above = None;
        for child in node.children().into_iter().flatten() {
            if above.is_some_and(|above| self.ends_no_paragraph(above, child)) {
                self.items
                    .push(Item::Leaf("a line of the paragraph".to_owned()));
            }
            above = Some(child);
            if below_table && matches!(child, Node::Paragraph(_)) && !self.follows_blank_line(child)
            {
                let rows = self.text_of(child).map_or(0, |text| text.lines().count());
                self.items
                    .push(Item::Leaf(format!("{rows} rows of the table")));
            }
            below_table = matches!(child, Node::Table(_));
            self.node(child);
        }
    }

    fn is_outside_quote(&self, node: &Node) -> bool {
        self.quotes > 0
            && node
                .position()
                .and_then(|position| self.source.get(..position.start.offset))
                .and_then(|before| before.rsplit('\n').next())
                .is_some_and(|line| line.matches('>').count() < self.quotes)
    }

    fn is_of_a_directive(&self, node: &Node) -> bool {
        let before = node
            .position()
            .and_then(|position| self.source.get(..position.start.offset))
            .unwrap_or_default();
        let labels = self.labels.get_or_init(|| labels(&self.source));
        let named = before
            .strip_suffix(']')
            .and_then(|label| {
                labels
                    .binary_search_by_key(&label.len(), |label| label.1)
                    .ok()
            })
            .and_then(|label| before.get(..labels.get(label)?.0))
            .unwrap_or(before);
        let head = named.trim_end_matches(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_'));
        head.len() < named.len() && head.ends_with(':')
    }

    fn template_tabs(&self, node: &Node) -> Option<Item> {
        let position = node.position()?;
        let end = node
            .children()
            .and_then(|children| children.first()?.position())
            .map_or(position.end.offset, |child| child.start.offset);
        let code = self.source.get(position.start.offset..end)?;
        let tabs = tabs_in_templates(code);
        tabs.iter()
            .any(|count| *count > 0)
            .then(|| Item::Leaf(format!("tabs {tabs:?}")))
    }

    fn open(&mut self, node: &Node, opening: Item, block: bool) {
        if block {
            self.items.push(opening);
            self.edge();
            self.children(node);
            self.edge();
        } else {
            self.flush();
            self.items.push(opening);
            self.children(node);
            self.flush();
        }
        self.items.push(Item::Close);
    }

    fn text_of(&self, node: &Node) -> Option<&str> {
        let position = node.position()?;
        self.source.get(position.start.offset..position.end.offset)
    }

    fn ends_no_paragraph(&self, above: &Node, node: &Node) -> bool {
        let Node::List(list) = node else {
            return false;
        };
        let first = self
            .text_of(node)
            .and_then(|text| text.trim_start().lines().next());
        let is_empty = first.is_none_or(|line| !line.trim_end().contains([' ', '\t']));
        let is_text = match above {
            Node::Paragraph(_) => is_empty || list.start.is_some_and(|start| start != 1),
            Node::List(_) => is_empty,
            _ => false,
        };
        is_text && !self.follows_blank_line(node)
    }

    fn loses_a_tab(&self, fence: &Node, code: &str) -> bool {
        let text = self.text_of(fence).unwrap_or_default();
        if self.quotes > 0 || !text.contains('\t') {
            return false;
        }
        let before = fence
            .position()
            .and_then(|position| self.source.get(..position.start.offset))
            .and_then(|before| before.rsplit('\n').next())
            .unwrap_or_default();
        let column = width_from(0, before);
        let indent = |line: &str, start| {
            let blank = line.len() - line.trim_start_matches([' ', '\t']).len();
            width_from(start, line.get(..blank).unwrap_or_default())
        };
        text.lines().skip(1).zip(code.lines()).any(|(line, read)| {
            !line.trim().is_empty() && indent(line, 0).max(column) != indent(read, column)
        })
    }

    fn is_alert(&self, node: &Node) -> bool {
        matches!(node, Node::Paragraph(_))
            && self
                .text_of(node)
                .and_then(|text| marker(text.lines().next()?, true))
                .is_some_and(|(marker, _)| marker == Marker::Alert)
    }

    fn node(&mut self, node: &Node) {
        if let Some(position) = node.position() {
            self.starts.push((self.items.len(), position.start.line));
        }
        let block = is_block(node);
        if block {
            self.edge();
            self.keeps_breaks = self.is_alert(node);
            if self.is_outside_quote(node) {
                self.items
                    .push(Item::Leaf("outside of the quote".to_owned()));
            }
        }
        if stands_alone(node) {
            for child in node.children().into_iter().flatten() {
                match child {
                    Node::MdxTextExpression(expression) if is_space(&expression.value) => {
                        self.explicit_space();
                    }
                    child if is_blank_text(child) => {}
                    child => self.node(child),
                }
            }
            self.edge();
            return;
        }
        match node {
            Node::Text(text) => self.prose(&text.value),
            Node::Break(_) => {
                self.edge();
                self.items.push(Item::Leaf("break".to_owned()));
            }
            Node::ThematicBreak(_) => self.leaf("rule".to_owned()),
            Node::InlineCode(inline) => {
                let value = if self.keeps_breaks {
                    inline.value.clone()
                } else {
                    inline.value.replace('\n', " ")
                };
                self.leaf(format!("code {value}"));
            }
            Node::Code(fence) => {
                if self.loses_a_tab(node, &fence.value) {
                    self.items
                        .push(Item::Leaf("a part of a tab in code".to_owned()));
                }
                self.fence(fence.lang.as_deref(), fence.meta.as_deref(), &fence.value);
            }
            Node::MdxjsEsm(module) => {
                self.flush();
                self.items
                    .push(Item::Code(Code::Module, module.value.clone()));
            }
            Node::MdxFlowExpression(expression) if is_space(&expression.value) => {
                self.explicit_space();
            }
            Node::MdxFlowExpression(markdown::mdast::MdxFlowExpression { value, .. })
            | Node::MdxTextExpression(markdown::mdast::MdxTextExpression { value, .. }) => {
                if is_space(value) {
                    let _ = self.space.get_or_insert(' ');
                } else if !value.contains('\n') && self.is_of_a_directive(node) {
                    self.leaf(format!("attributes {value}"));
                } else {
                    self.flush();
                    self.items.extend(self.template_tabs(node));
                    self.items.push(Item::Code(Code::Expression, value.clone()));
                }
            }
            Node::Image(image) => self.leaf(format!(
                "image {} {} {:?}",
                image.alt,
                image.url,
                image.title.as_deref()
            )),
            Node::ImageReference(image) => {
                self.leaf(format!("image {} [{}]", image.alt, image.identifier));
            }
            Node::FootnoteReference(reference) => {
                self.leaf(format!("footnote {}", reference.identifier));
            }
            Node::Definition(definition) => self.leaf(format!(
                "definition {} {} {:?}",
                definition.identifier,
                definition.url,
                definition.title.as_deref()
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
                let element = Item::Element {
                    name: name.clone(),
                    attributes: attributes.iter().map(attribute).collect(),
                };
                let outer = self.keeps_lines;
                self.keeps_lines |= keeps_lines(name.as_deref(), attributes);
                self.items.extend(self.template_tabs(node));
                self.open(node, element, false);
                self.keeps_lines = outer;
            }
            Node::Blockquote(_) => {
                self.quotes += 1;
                self.open(node, Item::Open(self.container(node)), block);
                self.quotes -= 1;
            }
            _ => self.open(node, Item::Open(self.container(node)), block),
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

    fn unclear_marks(&self, node: &Node) -> Vec<String> {
        node.position()
            .and_then(|position| self.source.get(position.start.offset..position.end.offset))
            .filter(|text| text.contains(is_outside_bmp))
            .map_or_default(unclear_marks)
    }

    fn is_parted(&self, nodes: &[Node]) -> bool {
        nodes
            .iter()
            .skip(1)
            .any(|node| self.follows_blank_line(node))
            || nodes.iter().any(|node| self.is_parted_element(node))
    }

    fn is_parted_element(&self, node: &Node) -> bool {
        let Node::MdxJsxFlowElement(element) = node else {
            return false;
        };
        let above_closing_tag = element
            .position
            .as_ref()
            .filter(|position| position.end.line > position.start.line)
            .and_then(|position| self.blank_lines.get(position.end.line.checked_sub(2)?))
            .is_some_and(|blank| *blank);
        above_closing_tag
            || element
                .children
                .iter()
                .any(|child| self.follows_blank_line(child) || self.is_parted_element(child))
    }

    fn is_loose(&self, items: &[Node]) -> bool {
        items
            .iter()
            .skip(1)
            .any(|item| self.follows_blank_line(item))
            || items.iter().any(|item| {
                item.children()
                    .is_some_and(|children| self.is_parted(children))
            })
    }

    fn container(&self, node: &Node) -> String {
        match node {
            Node::Heading(heading) => {
                format!("heading {} {:?}", heading.depth, self.unclear_marks(node))
            }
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
            Node::Link(link) => format!("link {} {:?}", link.url, link.title.as_deref()),
            Node::LinkReference(link) => format!("link [{}]", link.identifier),
            Node::FootnoteDefinition(footnote) => format!("footnote {}", footnote.identifier),
            Node::Blockquote(_) => "quote".to_owned(),
            Node::Paragraph(_) => format!("paragraph {:?}", self.unclear_marks(node)),
            Node::Emphasis(_) => "emphasis".to_owned(),
            Node::Strong(_) => "strong".to_owned(),
            Node::Delete(_) => "delete".to_owned(),
            Node::TableRow(_) => "row".to_owned(),
            Node::TableCell(_) => format!("cell {:?}", self.unclear_marks(node)),
            _ => format!("other {}", node.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_comes_once_its_thread_has_ended() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        struct Last(Arc<AtomicBool>);

        impl Drop for Last {
            fn drop(&mut self) {
                std::thread::sleep(std::time::Duration::from_millis(50));
                self.0.store(true, Ordering::Release);
            }
        }

        thread_local! {
            static LAST: Cell<Option<Last>> = const { Cell::new(None) };
        }

        let has_ended = Arc::new(AtomicBool::new(false));
        let last = Last(Arc::clone(&has_ended));
        assert_eq!(
            contained(move || {
                LAST.set(Some(last));
                7
            }),
            Some(7)
        );
        assert!(has_ended.load(Ordering::Acquire));
    }

    #[test]
    fn only_the_tabs_in_the_text_of_a_template_count() {
        for (code, tabs) in [
            ("{`\n\ta\n\t\tb\n`}", vec![1, 2, 0]),
            ("{`a ${\n\t\tx ? '`' : `c`\n\t}`}", vec![]),
            ("{`a ${{\n\tb: {}\n\t}.b}\n\t`}", vec![1]),
            ("{\n\t\"it`s\" + // a ` b\n\t/* ` */ `\\`\n\t`}", vec![1]),
            ("<B\n\ta='it`s'\n\tb\n/>", vec![]),
            ("{/*/`*/\n\ta}", vec![]),
        ] {
            assert_eq!(tabs_in_templates(code), tabs, "{code:?}");
        }
    }

    #[test]
    fn code_without_an_end_is_given_up_after_its_budget() {
        let reader = Reader {
            braces: Braces::AnyCount,
            left: Rc::new(Cell::new(20)),
            marks: None,
        };
        let read = |code| reader.expression(code, &MdxExpressionKind::Expression);
        assert!(matches!(read("{ a: {"), MdxSignal::Eof(..)));
        assert!(matches!(read("a + 1"), MdxSignal::Ok));
        assert!(matches!(read("{ a: { b"), MdxSignal::Eof(..)));
        assert!(matches!(read("{ a: { b, c"), MdxSignal::Error(..)));
        assert_eq!(reader.left.get(), 0);
    }
}
