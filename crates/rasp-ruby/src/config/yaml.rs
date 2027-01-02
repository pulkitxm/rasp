use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;
use rustc_hash::{FxBuildHasher, FxHashMap};
use saphyr_parser::{Event, Input, Parser, ScalarStyle, ScanError, Span};

use super::ConfigError;
use super::value::{Map, Regexp, Value};

const MAX_DEPTH: usize = 200;
const DEEP: usize = 80;

struct Node<'a> {
    line: usize,
    anchor: usize,
    tag: Option<String>,
    kind: Kind<'a>,
}

enum Kind<'a> {
    Scalar { text: Cow<'a, str>, plain: bool },
    Sequence(Vec<Node<'a>>),
    Mapping(Vec<(Node<'a>, Node<'a>)>),
    Alias(usize),
}

pub(super) struct Duplicate {
    pub(super) key: String,
    pub(super) first: usize,
    pub(super) second: usize,
}

pub(super) struct Document {
    pub(super) value: Value,
    pub(super) duplicates: Vec<Duplicate>,
}

pub(super) fn parse(text: &str) -> Result<Document, ConfigError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut text = Cow::Borrowed(text);
    loop {
        match read(&text) {
            Err(ReadError::Scan(error)) => match deepen(&text, &error) {
                Some(deeper) => text = Cow::Owned(deeper),
                None => {
                    let marker = error.marker();
                    return Err(ConfigError::Syntax(format!(
                        "{} at line {} column {}",
                        error.info(),
                        marker.line(),
                        marker.col() + 1
                    )));
                }
            },
            Err(ReadError::Config(error)) => return Err(error),
            Ok(document) => return Ok(document),
        }
    }
}

fn deepen(text: &str, error: &ScanError) -> Option<String> {
    let line = error.marker().line().checked_sub(1)?;
    let first = match error.info() {
        "invalid indentation" | "invalid indentation in flow construct" => line,
        "invalid indentation in quoted scalar" => line + 1,
        _ => return None,
    };
    let shallow = |line: &str| {
        !line.trim().is_empty() && line.len() - line.trim_start_matches(' ').len() < DEEP
    };
    let mut lines: Vec<Cow<'_, str>> = text.split_inclusive('\n').map(Cow::Borrowed).collect();
    let target = lines.iter_mut().skip(first).find(|line| shallow(line))?;
    *target = Cow::Owned(format!(
        "{:DEEP$}{}",
        "",
        target.trim_start_matches([' ', '\t'])
    ));
    Some(lines.concat())
}

enum ReadError {
    Scan(ScanError),
    Config(ConfigError),
}

impl From<ConfigError> for ReadError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

fn syntax(message: impl Into<String>) -> ReadError {
    ReadError::Config(ConfigError::Syntax(message.into()))
}

fn read(text: &str) -> Result<Document, ReadError> {
    let last_line = text.rsplit('\n').next().unwrap_or(text);
    let open_end = (!last_line.trim().is_empty()).then(|| text.chars().count());
    let mut reader = Reader {
        parser: Parser::new_from_str(text),
        duplicates: Vec::new(),
        open_end,
    };
    let mut root = None;
    let mut documents = 0;
    while let Some((event, span)) = reader.next()? {
        match event {
            Event::DocumentStart(_) => documents += 1,
            Event::Nothing | Event::StreamStart | Event::StreamEnd | Event::DocumentEnd => {}
            event => {
                let node = reader.node(event, span, 0)?;
                if documents == 1 {
                    root = Some(node);
                }
            }
        }
    }
    let value = match root {
        Some(node) => Builder {
            anchors: FxHashMap::default(),
            copied: 0,
        }
        .value(&node)?,
        None => Value::Nil,
    };
    Ok(Document {
        value,
        duplicates: reader.duplicates,
    })
}

struct Reader<'a, T: Input> {
    parser: Parser<'a, T>,
    duplicates: Vec<Duplicate>,
    open_end: Option<usize>,
}

impl<'a, T: Input> Reader<'a, T> {
    fn next(&mut self) -> Result<Option<(Event<'a>, Span)>, ReadError> {
        self.parser
            .next_event()
            .transpose()
            .map_err(ReadError::Scan)
    }

    fn child(&mut self) -> Result<(Event<'a>, Span), ReadError> {
        self.next()?
            .ok_or_else(|| syntax("unexpected end of the document"))
    }

    fn node(&mut self, event: Event<'a>, span: Span, depth: usize) -> Result<Node<'a>, ReadError> {
        let line = span.start.line();
        if depth > MAX_DEPTH {
            return Err(syntax(format!("nesting is too deep at line {line}")));
        }
        let (anchor, tag, kind) = match event {
            Event::Alias(id) => (0, None, Kind::Alias(id)),
            Event::Scalar(text, style, anchor, tag) => {
                (anchor, tag, self.scalar(text, style, span))
            }
            Event::SequenceStart(anchor, tag) => {
                let mut items = Vec::new();
                loop {
                    let (event, span) = self.child()?;
                    if event == Event::SequenceEnd {
                        break;
                    }
                    items.push(self.node(event, span, depth + 1)?);
                }
                (anchor, tag, Kind::Sequence(items))
            }
            Event::MappingStart(anchor, tag) => {
                let mut pairs = Vec::new();
                loop {
                    let (event, span) = self.child()?;
                    if event == Event::MappingEnd {
                        break;
                    }
                    let key = self.node(event, span, depth + 1)?;
                    let (event, span) = self.child()?;
                    pairs.push((key, self.node(event, span, depth + 1)?));
                }
                self.check_duplicates(&pairs)?;
                (anchor, tag, Kind::Mapping(pairs))
            }
            _ => {
                return Err(syntax(format!("unexpected structure at line {line}")));
            }
        };
        let tag = tag.map(|tag| format!("{}{}", tag.handle, tag.suffix));
        Ok(Node {
            line,
            anchor,
            tag,
            kind,
        })
    }

    fn scalar(&self, mut text: Cow<'a, str>, style: ScalarStyle, span: Span) -> Kind<'a> {
        let block = matches!(style, ScalarStyle::Literal | ScalarStyle::Folded);
        if block && self.open_end.is_some_and(|end| span.end.index() >= end) && text.ends_with('\n')
        {
            text.to_mut().pop();
        }
        Kind::Scalar {
            text,
            plain: style == ScalarStyle::Plain,
        }
    }

    fn check_duplicates(&mut self, pairs: &[(Node<'a>, Node<'a>)]) -> Result<(), ReadError> {
        let mut lines: FxHashMap<&str, usize> = FxHashMap::default();
        for (key, _) in pairs {
            let Kind::Scalar { text, .. } = &key.kind else {
                return Err(syntax(format!(
                    "the mapping key at line {} is not a scalar",
                    key.line
                )));
            };
            if let Some(first) = lines.insert(text, key.line) {
                self.duplicates.push(Duplicate {
                    key: text.clone().into_owned(),
                    first,
                    second: key.line,
                });
            }
        }
        Ok(())
    }
}

const MOST_COPIED: usize = 10_000_000;

struct Builder {
    anchors: FxHashMap<usize, (Value, usize)>,
    copied: usize,
}

fn size(value: &Value) -> usize {
    match value {
        Value::Str(text) | Value::Sym(text) => 1 + text.len(),
        Value::Array(items) => 1 + items.iter().map(size).sum::<usize>(),
        Value::Map(map) => {
            1 + map
                .iter()
                .map(|(key, value)| key.len() + size(value))
                .sum::<usize>()
        }
        _ => 1,
    }
}

impl Builder {
    fn value(&mut self, node: &Node<'_>) -> Result<Value, ConfigError> {
        let value = match &node.kind {
            Kind::Alias(id) => {
                let Some((value, size)) = self.anchors.get(id) else {
                    return Err(ConfigError::Syntax(format!(
                        "the alias at line {} refers to itself",
                        node.line
                    )));
                };
                self.copied += size;
                if self.copied > MOST_COPIED {
                    return Err(ConfigError::Syntax(format!(
                        "the alias at line {} repeats too much text",
                        node.line
                    )));
                }
                return Ok(value.clone());
            }
            Kind::Scalar { text, plain } => scalar(text, *plain, node.tag.as_deref())?,
            Kind::Sequence(items) => {
                if let Some(tag) = &node.tag
                    && tag != "tag:yaml.org,2002:seq"
                    && tag != "!"
                {
                    return Err(unknown_class(tag));
                }
                Value::Array(
                    items
                        .iter()
                        .map(|item| self.value(item))
                        .collect::<Result<_, _>>()?,
                )
            }
            Kind::Mapping(pairs) => {
                if let Some(tag) = &node.tag
                    && tag != "tag:yaml.org,2002:map"
                    && tag != "!"
                {
                    return Err(unknown_class(tag));
                }
                Value::Map(self.mapping(pairs)?)
            }
        };
        if node.anchor != 0 {
            self.anchors
                .insert(node.anchor, (value.clone(), size(&value)));
        }
        Ok(value)
    }

    fn mapping(&mut self, pairs: &[(Node<'_>, Node<'_>)]) -> Result<Map, ConfigError> {
        let mut map = Map::with_capacity_and_hasher(pairs.len(), FxBuildHasher);
        for (key_node, value_node) in pairs {
            let key = key_text(&self.value(key_node)?);
            let value = self.value(value_node)?;
            let merge = key == "<<" && key_node.tag.as_deref() != Some("tag:yaml.org,2002:str");
            match (&value_node.kind, &value) {
                (Kind::Alias(_) | Kind::Mapping(_), Value::Map(other)) if merge => {
                    map.extend(other.clone());
                }
                (Kind::Sequence(_), Value::Array(items))
                    if merge && items.iter().all(|item| item.as_map().is_some()) =>
                {
                    let mut merged = Map::default();
                    for item in items.iter().rev().filter_map(Value::as_map) {
                        merged.extend(item.clone());
                    }
                    map.extend(merged);
                }
                _ => {
                    map.insert(key, value);
                }
            }
        }
        Ok(map)
    }
}

fn key_text(key: &Value) -> String {
    match key {
        Value::Sym(name) => format!(":{name}"),
        other => other.to_string(),
    }
}

fn unknown_class(name: &str) -> ConfigError {
    ConfigError::Syntax(format!("Tried to load unspecified class: {name}"))
}

fn scalar(text: &str, plain: bool, tag: Option<&str>) -> Result<Value, ConfigError> {
    let Some(tag) = tag else {
        return if plain {
            tokenize(text)
        } else {
            Ok(Value::Str(text.to_owned()))
        };
    };
    match tag {
        "tag:yaml.org,2002:str" | "!str" | "!ruby/string" => Ok(Value::Str(text.to_owned())),
        "tag:yaml.org,2002:float" | "!float" => tokenize(text)?
            .as_float()
            .map(Value::Float)
            .ok_or_else(|| ConfigError::Syntax(format!("invalid value for Float(): \"{text}\""))),
        "!ruby/regexp" => regexp(text),
        _ if tag.starts_with("!ruby/sym") => Ok(Value::Sym(text.to_owned())),
        _ if tag.starts_with("!ruby/")
            || tag.starts_with("!str:")
            || matches!(tag, "tag:yaml.org,2002:binary" | "!binary") =>
        {
            Err(unknown_class(tag))
        }
        _ => tokenize(text),
    }
}

fn regexp(text: &str) -> Result<Value, ConfigError> {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| re(r"(?sm)^/(.*)/([mixn]*)$"));
    let captures = PATTERN
        .captures(text)
        .ok_or_else(|| ConfigError::Syntax(format!("invalid regular expression {text}")))?;
    let flags = &captures[2];
    Ok(Value::Regexp(Regexp {
        source: captures[1].to_owned(),
        ignore_case: flags.contains('i'),
        extended: flags.contains('x'),
        multiline: flags.contains('m'),
    }))
}

pub(super) fn re(pattern: &str) -> Regex {
    #[expect(
        clippy::unwrap_used,
        reason = "every caller passes a literal that tests compile"
    )]
    Regex::new(pattern).unwrap()
}

fn looks_like_text(text: &str) -> bool {
    let in_class = |c: char| {
        c.is_alphabetic() || matches!(c, '\t'..='\r' | ' ') || "_!@#$%^&*(){}<>|/\\~;=".contains(c)
    };
    text.contains('\n') || {
        let mut chars = text.chars();
        let first = chars.next();
        let skippable = first.is_some_and(|c| !c.is_ascii_digit() && !matches!(c, '.' | ':' | '-'));
        first.is_some_and(in_class) || (skippable && chars.next().is_some_and(in_class))
    }
}

fn tokenize(text: &str) -> Result<Value, ConfigError> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^-?[0-9]{4}-[0-9]{1,2}-[0-9]{1,2}(?:[Tt]|\s+)[0-9]{1,2}:[0-9]{2}:[0-9]{2}",
            r"(?:\.[0-9]*)?(?:\s*(?:Z|[-+][0-9]{1,2}:?(?:[0-9]{2})?))?$"
        ))
    });
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^[0-9]{4}-(?:1[012]|0[0-9]|[0-9])-(?:[12][0-9]|3[01]|0[0-9]|[0-9])$")
    });
    static BASE_60: LazyLock<Regex> =
        LazyLock::new(|| re(r"^[-+]?[0-9][0-9_]*(:[0-5]?[0-9]){1,2}(\.[0-9_]*)?$"));
    static FLOAT: LazyLock<Regex> =
        LazyLock::new(|| re(r"^[-+]?([0-9][0-9_,]*)?\.[0-9]*([eE][-+][0-9]+)?$"));

    let string = || Ok(Value::Str(text.to_owned()));
    if text.is_empty() {
        return Ok(Value::Nil);
    }
    if looks_like_text(text) {
        return Ok(match text.to_ascii_lowercase().as_str() {
            "~" | "null" => Value::Nil,
            "yes" | "true" | "on" => Value::Bool(true),
            "no" | "false" | "off" => Value::Bool(false),
            _ => Value::Str(text.to_owned()),
        });
    }
    match text.to_ascii_lowercase().as_str() {
        ".inf" | "+.inf" => return Ok(Value::Float(f64::INFINITY)),
        "-.inf" => return Ok(Value::Float(f64::NEG_INFINITY)),
        ".nan" => return Ok(Value::Float(f64::NAN)),
        _ => {}
    }
    if let Some(name) = text.strip_prefix(':').filter(|name| !name.is_empty()) {
        return Ok(Value::Sym(symbol_name(name)));
    }
    if !text.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.')) {
        return string();
    }
    if TIME.is_match(text) {
        return Err(unknown_class("Time"));
    }
    if DATE.is_match(text) {
        return Err(unknown_class("Date"));
    }
    if BASE_60.is_match(text) {
        return Ok(base_60(text));
    }
    if FLOAT.is_match(text) {
        if matches!(text, "." | "+." | "-.") {
            return string();
        }
        return float(text).map_or_else(
            || {
                Err(ConfigError::Syntax(format!(
                    "invalid value for Float(): \"{text}\""
                )))
            },
            |number| Ok(Value::Float(number)),
        );
    }
    integer(text)
}

fn symbol_name(name: &str) -> String {
    let quote = name.chars().next().filter(|c| matches!(c, '"' | '\''));
    if let Some(quote) = quote
        && let Some(end) = name.rfind(quote).filter(|end| *end > 0)
    {
        let inner = &name[1..end];
        return inner.strip_prefix(':').unwrap_or(inner).to_owned();
    }
    name.to_owned()
}

fn base_60(text: &str) -> Value {
    let digits = text.replace('_', "");
    let parts = digits.split(':').enumerate();
    let weight = |index: usize| 60_i64.pow(index.abs_diff(2) as u32);
    if text.contains('.') {
        let number = parts
            .map(|(i, part)| part.parse().unwrap_or(0.0) * weight(i) as f64)
            .sum();
        Value::Float(number)
    } else {
        let number = parts
            .map(|(i, part)| part.parse::<i64>().unwrap_or(0).saturating_mul(weight(i)))
            .sum();
        Value::Int(number)
    }
}

fn float(text: &str) -> Option<f64> {
    text.replace([',', '_'], "").parse().ok()
}

fn integer(text: &str) -> Result<Value, ConfigError> {
    static INTEGER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^[-+]?(?:0b(?P<binary>[01_,]+)|0(?P<octal>[0-7_,]+)|0x(?P<hex>[0-9a-fA-F_,]+)",
            r"|(?P<decimal>0|[1-9](?:[0-9]|,[0-9]|_[0-9])*))$"
        ))
    });
    let Some(captures) = INTEGER.captures(text) else {
        return Ok(Value::Str(text.to_owned()));
    };
    let (digits, radix) = [("binary", 2), ("octal", 8), ("hex", 16), ("decimal", 10)]
        .iter()
        .find_map(|(name, radix)| Some((captures.name(name)?.as_str(), *radix)))
        .unwrap_or_default();
    let digits = digits.replace([',', '_'], "");
    if digits.is_empty() && radix == 8 {
        return Ok(Value::Int(0));
    }
    let sign = if text.starts_with('-') { "-" } else { "" };
    i64::from_str_radix(&format!("{sign}{digits}"), radix)
        .map(Value::Int)
        .map_err(|_| ConfigError::Syntax(format!("invalid value for Integer(): \"{text}\"")))
}
