mod events;
mod reader;
mod tokens;

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use regex::Regex;

use super::ast::Pos;
use super::go;
use events::{Data, Event, Events, Properties};
use tokens::{Fault, Mark, Stage, Style};

pub(crate) const MAX_DEPTH: usize = 1_000;
const LONG_TAG_PREFIX: &str = "tag:yaml.org,2002:";

pub(crate) type NodeId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Document,
    Sequence,
    Mapping,
    Scalar,
    Alias(NodeId),
}

impl Kind {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Sequence => "sequence",
            Self::Mapping => "mapping",
            Self::Scalar => "scalar",
            Self::Alias(_) => "alias",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) kind: Kind,
    pub(crate) tag: Cow<'static, str>,
    pub(crate) value: Arc<str>,
    pub(crate) quoted: bool,
    pub(crate) indicated: bool,
    pub(crate) pos: Pos,
    pub(crate) anchor: Option<String>,
    pub(crate) content: Vec<NodeId>,
}

impl Node {
    pub(crate) fn is(&self, tag: &str) -> bool {
        self.tag == tag
    }

    pub(crate) fn is_scalar(&self) -> bool {
        self.kind == Kind::Scalar
    }
}

#[derive(Debug)]
pub(crate) struct Document {
    nodes: Vec<Node>,
    pub(crate) root: NodeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct YamlError {
    pub(crate) message: String,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) positioned: bool,
}

impl YamlError {
    fn plain(message: &str) -> Self {
        Self {
            message: format!("yaml: {message}"),
            line: 0,
            column: 0,
            positioned: false,
        }
    }

    pub(crate) fn describe(&self) -> String {
        if !self.positioned {
            self.message.clone()
        } else if self.line == 0 {
            format!("yaml: {}", self.message)
        } else {
            format!("yaml: line {}: {}", self.line, self.message)
        }
    }
}

pub(crate) fn too_deep() -> YamlError {
    YamlError::plain(&format!(
        "collections are nested more than {MAX_DEPTH} levels deep"
    ))
}

static EMPTY: LazyLock<Node> = LazyLock::new(|| Node {
    kind: Kind::Scalar,
    tag: Cow::Borrowed("!!null"),
    value: Arc::from(""),
    quoted: false,
    indicated: false,
    pos: Pos { line: 1, col: 1 },
    anchor: None,
    content: Vec::new(),
});

impl Document {
    pub(crate) const fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn node(&self, id: NodeId) -> &Node {
        self.nodes.get(id).unwrap_or(&EMPTY)
    }

    pub(crate) fn pairs(&self, id: NodeId) -> Vec<(NodeId, NodeId)> {
        self.node(id)
            .content
            .as_chunks::<2>()
            .0
            .iter()
            .filter_map(|pair| Some((*pair.first()?, *pair.get(1)?)))
            .collect()
    }

    pub(crate) fn replace_child(&mut self, parent: NodeId, index: usize, child: NodeId) {
        if let Some(slot) = self
            .nodes
            .get_mut(parent)
            .and_then(|node| node.content.get_mut(index))
        {
            *slot = child;
        }
    }
}

pub(crate) fn short_tag(tag: &str) -> String {
    tag.strip_prefix(LONG_TAG_PREFIX)
        .map_or_else(|| tag.to_owned(), |rest| format!("!!{rest}"))
}

pub(crate) fn resolve_tag(value: &str) -> &'static str {
    match value {
        "" | "~" | "null" | "Null" | "NULL" => return "!!null",
        "true" | "True" | "TRUE" | "false" | "False" | "FALSE" => return "!!bool",
        ".nan" | ".NaN" | ".NAN" | ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF"
        | "-.inf" | "-.Inf" | "-.INF" | "-0" | "-0.0" => return "!!float",
        "<<" => return "!!merge",
        _ => {}
    }
    match value.as_bytes().first() {
        Some(b'.') if go::parse_float(value).is_ok() => "!!float",
        Some(b'+' | b'-' | b'0'..=b'9') => resolve_number(value),
        _ => "!!str",
    }
}

fn resolve_number(value: &str) -> &'static str {
    static FLOAT: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"^[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?$").ok());
    if is_timestamp(value) {
        return "!!timestamp";
    }
    let plain = value.replace('_', "");
    if go::parse_signed(&plain, 1 << 63).is_ok() || go::parse_unsigned(&plain).is_ok() {
        return "!!int";
    }
    let float = FLOAT.as_ref().is_some_and(|re| re.is_match(&plain));
    if float && go::parse_float(&plain).is_ok() {
        return "!!float";
    }
    "!!str"
}

fn is_timestamp(value: &str) -> bool {
    static SHAPE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(\d{4})-(\d{1,2})-(\d{1,2})",
            r"(?:[Tt](\d{1,2}):(\d{1,2}):(\d{1,2})(?:[.,]\d+)?(?:Z|[+-]\d{2}:\d{2})",
            r"| +(\d{1,2}):(\d{1,2}):(\d{1,2})(?:[.,]\d+)?)?$"
        ))
        .ok()
    });
    let Some(found) = SHAPE.as_ref().and_then(|re| re.captures(value)) else {
        return false;
    };
    let number = |index: usize| {
        found
            .get(index)
            .and_then(|m| m.as_str().parse::<u32>().ok())
    };
    let (year, month, day) = (
        number(1).unwrap_or(0),
        number(2).unwrap_or(0),
        number(3).unwrap_or(0),
    );
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        1..=12 => 31,
        _ => return false,
    };
    let time = |first: usize, limit: u32| {
        number(first)
            .or_else(|| number(first + 3))
            .is_none_or(|v| v < limit)
    };
    (1..=days).contains(&day) && time(4, 24) && time(5, 60) && time(6, 60)
}

fn failure(fault: Fault) -> YamlError {
    let first = |a: usize, b: usize| if a == 0 { b } else { a };
    let line = first(fault.context.line, fault.mark.line);
    let bump = usize::from(line != 0 && fault.stage == Stage::Scanner);
    YamlError {
        message: fault.problem,
        line: line + bump,
        column: first(fault.context.column, fault.mark.column),
        positioned: true,
    }
}

const fn position(mark: Mark) -> Pos {
    Pos {
        line: mark.line + 1,
        col: mark.column + 1,
    }
}

#[derive(Default)]
struct Composer {
    nodes: Vec<Node>,
    open: Vec<NodeId>,
    anchors: HashMap<String, NodeId>,
}

impl Composer {
    fn add(
        &mut self,
        kind: Kind,
        tag: Cow<'static, str>,
        event_start: Mark,
        anchor: Option<String>,
    ) -> NodeId {
        let id = self.nodes.len();
        if let Some(name) = &anchor {
            _ = self.anchors.insert(name.clone(), id);
        }
        self.nodes.push(Node {
            kind,
            tag,
            value: Arc::from(""),
            quoted: false,
            indicated: false,
            pos: position(event_start),
            anchor,
            content: Vec::new(),
        });
        if let Some(parent) = self.open.last().and_then(|p| self.nodes.get_mut(*p)) {
            parent.content.push(id);
        }
        id
    }

    fn open(
        &mut self,
        kind: Kind,
        properties: Properties,
        default: &'static str,
        start: Mark,
    ) -> Result<(), YamlError> {
        let tag = explicit_tag(&properties.tag).unwrap_or(Cow::Borrowed(default));
        let id = self.add(kind, tag, start, properties.anchor);
        self.open.push(id);
        if self.open.len() > MAX_DEPTH {
            return Err(too_deep());
        }
        Ok(())
    }

    fn scalar(&mut self, start: Mark, properties: Properties, value: String, style: Style) {
        let default = if style == Style::Plain {
            resolve_tag(&value)
        } else {
            "!!str"
        };
        let tag = explicit_tag(&properties.tag).unwrap_or(Cow::Borrowed(default));
        let id = self.add(Kind::Scalar, tag, start, properties.anchor);
        if let Some(node) = self.nodes.get_mut(id) {
            node.value = value.into();
            node.quoted = matches!(style, Style::SingleQuoted | Style::DoubleQuoted);
            node.indicated = style != Style::Plain && node.tag == "!!str";
        }
    }

    fn event(&mut self, event: Event) -> Result<bool, YamlError> {
        let start = event.start;
        match event.data {
            Data::StreamStart => {}
            Data::StreamEnd | Data::DocumentEnd => return Ok(true),
            Data::DocumentStart => {
                let id = self.add(Kind::Document, Cow::Borrowed(""), start, None);
                self.open.push(id);
            }
            Data::Alias(anchor) => {
                let Some(target) = self.anchors.get(&anchor).copied() else {
                    return Err(YamlError::plain(&format!(
                        "unknown anchor '{anchor}' referenced"
                    )));
                };
                let id = self.add(Kind::Alias(target), Cow::Borrowed(""), start, None);
                if let Some(node) = self.nodes.get_mut(id) {
                    node.value = anchor.into();
                }
            }
            Data::Scalar(properties, value, style) => {
                self.scalar(start, properties, value, style);
            }
            Data::SequenceStart(properties) => {
                self.open(Kind::Sequence, properties, "!!seq", start)?;
            }
            Data::MappingStart(properties) => {
                self.open(Kind::Mapping, properties, "!!map", start)?;
            }
            Data::CollectionEnd => _ = self.open.pop(),
        }
        Ok(false)
    }
}

fn explicit_tag(tag: &str) -> Option<Cow<'static, str>> {
    (!tag.is_empty() && tag != "!").then(|| Cow::Owned(short_tag(tag)))
}

pub(crate) fn load(source: &[u8]) -> Result<Option<Document>, YamlError> {
    let mut events = Events::new(source);
    let mut composer = Composer::default();
    loop {
        let event = events.next().map_err(failure)?;
        if composer.event(event)? {
            break;
        }
    }
    Ok((!composer.nodes.is_empty()).then_some(Document {
        nodes: composer.nodes,
        root: 0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_resolve_like_the_reference_parser() {
        for (value, tag) in [
            ("", "!!null"),
            ("true", "!!bool"),
            ("yes", "!!str"),
            ("0777", "!!int"),
            ("0o14", "!!int"),
            ("1_000", "!!int"),
            ("089", "!!float"),
            ("3.10", "!!float"),
            ("3.10.1", "!!str"),
            ("2024-01-31", "!!timestamp"),
            ("2024-02-31", "!!str"),
            ("-", "!!str"),
            ("+1", "!!int"),
            ("1e3", "!!float"),
        ] {
            assert_eq!(resolve_tag(value), tag, "{value}");
        }
    }

    #[test]
    fn unknown_anchor_is_an_error() {
        let error = load(b"a: *b\n").unwrap_err();
        assert_eq!(error.describe(), "yaml: unknown anchor 'b' referenced");
    }

    #[test]
    fn deep_nesting_is_refused() {
        assert!(load("[".repeat(5_000).as_bytes()).is_err());
    }
}
