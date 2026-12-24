use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::OnceLock;

use scraper::{ElementRef, Selector};

use super::assets::without_comments;
use super::length::{closing, is_length};

const TRACKED: [&str; 74] = [
    "align-items",
    "align-self",
    "all",
    "animation",
    "animation-name",
    "aspect-ratio",
    "block-size",
    "border",
    "border-style",
    "box-sizing",
    "column-count",
    "columns",
    "contain",
    "container",
    "container-type",
    "content",
    "content-visibility",
    "display",
    "flex",
    "flex-basis",
    "flex-direction",
    "flex-flow",
    "flex-grow",
    "flex-shrink",
    "flex-wrap",
    "font",
    "font-size",
    "grid-template",
    "grid-template-columns",
    "height",
    "image-orientation",
    "inline-size",
    "justify-items",
    "justify-self",
    "left",
    "letter-spacing",
    "margin",
    "margin-inline",
    "margin-inline-end",
    "margin-inline-start",
    "margin-left",
    "margin-right",
    "max-block-size",
    "max-height",
    "max-inline-size",
    "max-width",
    "min-block-size",
    "min-height",
    "min-inline-size",
    "min-width",
    "object-fit",
    "object-view-box",
    "overflow",
    "overflow-wrap",
    "overflow-x",
    "overflow-y",
    "padding",
    "place-items",
    "place-self",
    "position",
    "right",
    "scale",
    "text-indent",
    "text-transform",
    "text-wrap",
    "transform",
    "translate",
    "visibility",
    "white-space",
    "width",
    "word-break",
    "word-wrap",
    "writing-mode",
    "zoom",
];

pub(crate) const ALIGNS: [&str; 14] = [
    "align-items",
    "align-self",
    "all",
    "flex",
    "flex-basis",
    "flex-grow",
    "flex-shrink",
    "justify-items",
    "justify-self",
    "overflow",
    "overflow-x",
    "overflow-y",
    "place-items",
    "place-self",
];

const DEEPEST: usize = 50;
const MOBILE_WIDTH: f64 = 412.0;
const DESKTOP_WIDTH: f64 = 1350.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Screens {
    mobile: bool,
    desktop: bool,
    every: bool,
}

impl Screens {
    const ALL: Self = Self {
        mobile: true,
        desktop: true,
        every: true,
    };

    const NONE: Self = Self {
        mobile: false,
        desktop: false,
        every: false,
    };

    const SOMETIMES: Self = Self {
        mobile: true,
        desktop: true,
        every: false,
    };

    const fn and(self, other: Self) -> Self {
        Self {
            mobile: self.mobile && other.mobile,
            desktop: self.desktop && other.desktop,
            every: self.every && other.every,
        }
    }

    const fn or(self, other: Self) -> Self {
        Self {
            mobile: self.mobile || other.mobile,
            desktop: self.desktop || other.desktop,
            every: self.every || other.every,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Declaration {
    property: &'static str,
    value: String,
}

#[derive(Debug)]
pub(crate) struct Given {
    pub(crate) property: &'static str,
    pub(crate) value: String,
    pub(crate) always: bool,
}

#[derive(Debug)]
struct Rule {
    text: Option<Box<str>>,
    selector: Selector,
    declarations: Arc<[Declaration]>,
    screens: Screens,
    settles_here: Option<bool>,
}

#[derive(Debug, Default)]
pub(crate) struct Sheet {
    text: String,
    rules: Vec<Rule>,
    by_id: HashMap<String, Vec<usize>>,
    by_class: HashMap<String, Vec<usize>>,
    by_tag: HashMap<String, Vec<usize>>,
    anywhere: Vec<usize>,
    unclear: Vec<Declaration>,
    drawn: Vec<Declaration>,
    sizing: Vec<String>,
    placed: BTreeSet<(String, bool)>,
    places: OnceLock<Vec<(Selector, bool)>>,
    boxing: Vec<String>,
    shifting: bool,
    pub(crate) partly: bool,
    blocks: usize,
    pub(crate) cased: usize,
    moving: Vec<String>,
    depth: usize,
    fluid: bool,
    pub(crate) imports: Vec<String>,
}

pub(crate) fn string_end(bytes: &[u8], at: usize) -> usize {
    let quote = bytes.get(at).copied();
    let mut next = at + 1;
    while let Some(byte) = bytes.get(next) {
        if *byte == b'\\' {
            next += 2;
        } else if Some(*byte) == quote || *byte == b'\n' {
            return next + 1;
        } else {
            next += 1;
        }
    }
    bytes.len()
}

fn block_end(bytes: &[u8], open: usize) -> usize {
    let mut depth = 0_usize;
    let mut at = open;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' | b'\'' => {
                at = string_end(bytes, at);
                continue;
            }
            b'\\' => at += 1,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at;
                }
            }
            _ => {}
        }
        at += 1;
    }
    bytes.len()
}

pub(crate) fn length(value: &str) -> Option<f64> {
    let value = value.trim();
    [
        ("px", 1.0),
        ("rem", 16.0),
        ("em", 16.0),
        ("ch", 8.0),
        ("pt", 96.0 / 72.0),
        ("pc", 16.0),
        ("in", 96.0),
        ("cm", 96.0 / 2.54),
        ("mm", 96.0 / 25.4),
    ]
    .iter()
    .find_map(|(unit, pixels)| {
        let number = value.strip_suffix(unit)?.trim().parse::<f64>().ok()?;
        Some(number * pixels)
    })
}

fn feature_matches(feature: &str, width: f64) -> Option<bool> {
    let (name, value) = feature.split_once(':')?;
    let limit = length(value)?;
    match name.trim() {
        "min-width" => Some(width >= limit),
        "max-width" => Some(width <= limit),
        _ => None,
    }
}

fn only_print(query: &str) -> bool {
    query.split(',').all(|part| {
        let part = part.trim().to_ascii_lowercase();
        part.starts_with("print") || part.starts_with("only print")
    })
}

fn query_matches(query: &str, width: f64) -> bool {
    if only_print(query) {
        return false;
    }
    query
        .trim()
        .to_ascii_lowercase()
        .split(" and ")
        .map(|part| part.trim().trim_matches(['(', ')']))
        .filter_map(|feature| feature_matches(feature, width))
        .all(|matches| matches)
}

fn screens_of(query: &str) -> Screens {
    if matches!(query.trim(), "" | "all" | "screen") {
        return Screens::ALL;
    }
    query.split(',').fold(Screens::NONE, |found, query| {
        found.or(Screens {
            mobile: query_matches(query, MOBILE_WIDTH),
            desktop: query_matches(query, DESKTOP_WIDTH),
            every: false,
        })
    })
}

fn shorthand(name: &str) -> &str {
    if name.ends_with("-writing-mode") {
        return "writing-mode";
    }
    let name = name
        .strip_prefix("-webkit-")
        .filter(|name| name.starts_with("align-"))
        .unwrap_or(name);
    let part = name.rsplit('-').next().unwrap_or_default();
    if name.starts_with("padding-") {
        "padding"
    } else if name.starts_with("border-") && part == "style" {
        "border-style"
    } else if name.starts_with("border-")
        && matches!(
            part,
            "width" | "top" | "right" | "bottom" | "left" | "inline" | "block"
        )
    {
        "border"
    } else {
        name
    }
}

fn aligns(declaration: &Declaration) -> bool {
    match declaration.property {
        "display" => declaration.value.contains("flex") || declaration.value.contains("grid"),
        property => ALIGNS.contains(&property),
    }
}

fn sizes_or_auto(declaration: &Declaration) -> bool {
    let name = declaration.property;
    ["width", "height", "-size"]
        .iter()
        .any(|end| name.ends_with(end))
        || matches!(name, "all" | "aspect-ratio" | "content" | "zoom")
}

fn sizes(declaration: &Declaration) -> bool {
    sizes_or_auto(declaration)
        && !matches!(
            declaration.value.as_str(),
            "auto" | "none" | "initial" | "unset"
        )
}

fn settles_both(found: &[Declaration]) -> bool {
    let sets = |names: [&str; 2]| {
        found.iter().any(|declaration| {
            names.contains(&declaration.property)
                && (declaration.value == "auto" || is_length(&declaration.value))
        })
    };
    sets(["width", "inline-size"])
        && sets(["height", "block-size"])
        && !found
            .iter()
            .any(|found| matches!(found.property, "all" | "content" | "zoom"))
}

fn without_blocks(body: &str) -> String {
    let bytes = body.as_bytes();
    let mut out = String::with_capacity(body.len());
    let (mut from, mut at) = (0, 0);
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' | b'\'' => at = string_end(bytes, at),
            b'\\' => at += 2,
            b';' => {
                at += 1;
                out.push_str(body.get(from..at).unwrap_or_default());
                from = at;
            }
            b'{' => {
                at = block_end(bytes, at) + 1;
                from = at;
            }
            _ => at += 1,
        }
    }
    out.push_str(body.get(from..).unwrap_or_default());
    out
}

fn without_not(selector: &str, loose: &dyn Fn(&str) -> bool) -> String {
    let mut out = String::with_capacity(selector.len());
    let mut rest = selector;
    while let Some((before, after)) = rest.split_once(":not(") {
        out.push_str(before);
        let mut depth = 1_usize;
        let end = after
            .char_indices()
            .find(|(_, c)| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                depth == 0
            })
            .map_or(after.len(), |(at, _)| at);
        let inside = after.get(..end).unwrap_or_default();
        rest = after.get(end + 1..).unwrap_or_default();
        if !loose(inside) {
            out.push_str(":not(");
            out.push_str(inside);
            out.push(')');
        } else if opens_compound(&out) {
            out.push('*');
        }
    }
    out.push_str(rest);
    out
}

fn opens_compound(before: &str) -> bool {
    before.is_empty() || before.ends_with([' ', '>', '+', '~', '(', ','])
}

type Switched<'a> = &'a dyn Fn(&str) -> bool;

fn relaxed(selector: &str, switched: Switched<'_>) -> Option<String> {
    let open = without_not(selector, &|inside| relaxed(inside, switched).is_some());
    let any = open != selector;
    let selector = open.as_str();
    let mut out = String::with_capacity(selector.len());
    let mut rest = selector;
    let (mut any, mut dropped, mut bare) = (any, false, true);
    while let Some(c) = rest.chars().next() {
        let after = rest.get(c.len_utf8()..).unwrap_or_default();
        let (part, name) = match c {
            '.' | '#' => {
                let mut end = 0;
                let mut name = String::from(c);
                let mut letters = after.char_indices();
                while let Some((at, letter)) = letters.next() {
                    if letter == '\\' {
                        let Some((next, escaped)) = letters.next() else {
                            break;
                        };
                        name.push(escaped);
                        end = next + escaped.len_utf8();
                    } else if letter.is_alphanumeric() || matches!(letter, '-' | '_') {
                        name.push(letter);
                        end = at + letter.len_utf8();
                    } else {
                        break;
                    }
                }
                (1 + end, name)
            }
            '[' => {
                let end = after.find(']').map_or(after.len(), |end| end + 1);
                let name: String = after
                    .trim_start()
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':'))
                    .collect();
                (1 + end, format!("[{name}"))
            }
            '\\' => {
                let escaped = after.chars().next().map_or(0, char::len_utf8);
                (1 + escaped, String::new())
            }
            _ => (c.len_utf8(), String::new()),
        };
        if !name.is_empty() && switched(&name) {
            (any, dropped) = (true, true);
            rest = rest.get(part..).unwrap_or_default();
            continue;
        }
        let ends = c.is_whitespace() || matches!(c, '>' | '+' | '~' | ',' | ')' | ':');
        if ends && dropped && bare {
            out.push('*');
        }
        if ends || c == '(' {
            dropped = false;
        }
        bare = (ends && !matches!(c, ':' | ')')) || c == '(';
        out.push_str(rest.get(..part).unwrap_or_default());
        rest = rest.get(part..).unwrap_or_default();
    }
    if dropped && bare {
        out.push('*');
    }
    any.then_some(out)
}

fn declarations(body: &str) -> Vec<Declaration> {
    split_top(body, b';')
        .into_iter()
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            let name = name.trim().to_ascii_lowercase();
            let name = shorthand(&name);
            let property = TRACKED.into_iter().find(|tracked| *tracked == name)?;
            let value = value.trim().to_ascii_lowercase();
            let value = value
                .strip_suffix("!important")
                .map_or(value.as_str(), str::trim)
                .to_owned();
            Some(Declaration { property, value })
        })
        .collect()
}

fn split_top(text: &str, separator: u8) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let mut from = 0;
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' | b'\'' => {
                at = string_end(bytes, at);
                continue;
            }
            b'\\' => at += 1,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b if *b == separator && depth == 0 => {
                parts.push(text.get(from..at).unwrap_or_default());
                from = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    parts.push(text.get(from..).unwrap_or_default());
    parts
}

const LONGEST_SELECTOR: usize = 20_000;

fn nested(parent: &str, prelude: &str) -> Option<String> {
    let parent = format!(":is({parent})");
    let mut whole = String::new();
    for part in split_top(prelude, b',') {
        if !whole.is_empty() {
            whole.push_str(", ");
        }
        let start = whole.len();
        let bytes = part.as_bytes();
        let (mut from, mut at, mut named) = (0, 0, false);
        while let Some(byte) = bytes.get(at) {
            match byte {
                b'"' | b'\'' => at = string_end(bytes, at),
                b'\\' => at += 2,
                b'&' => {
                    whole.push_str(part.get(from..at).unwrap_or_default());
                    whole.push_str(&parent);
                    if whole.len() > LONGEST_SELECTOR {
                        return None;
                    }
                    named = true;
                    at += 1;
                    from = at;
                }
                _ => at += 1,
            }
        }
        whole.push_str(part.get(from..).unwrap_or_default().trim_end());
        if !named {
            whole.insert(start, ' ');
            whole.insert_str(start, &parent);
        }
        if whole.len() > LONGEST_SELECTOR {
            return None;
        }
    }
    Some(whole)
}

#[derive(Debug, PartialEq, Eq)]
enum Key {
    Id(String),
    Class(String),
    Tag(String),
    Anywhere,
}

fn key_of(selector: &str) -> Key {
    let mut depth = 0_usize;
    let mut start = 0;
    for (at, c) in selector.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 && (c.is_whitespace() || matches!(c, '>' | '+' | '~')) => {
                start = at + 1;
            }
            _ => {}
        }
    }
    let last = selector.get(start..).unwrap_or_default();
    if last.contains('\\') {
        return Key::Anywhere;
    }
    let simple = last.split([':', '[']).next().unwrap_or_default();
    let ident = |marker: char| {
        simple
            .split_once(marker)
            .map(|(_, rest)| rest.split(['.', '#']).next().unwrap_or_default().to_owned())
            .filter(|name| !name.is_empty())
    };
    if let Some(key) = ident('#')
        .map(Key::Id)
        .or_else(|| ident('.').map(Key::Class))
    {
        return key;
    }
    if simple.is_empty() || simple == "*" || simple.contains('|') {
        return Key::Anywhere;
    }
    Key::Tag(simple.to_ascii_lowercase())
}

impl Sheet {
    pub(crate) fn parse(css: &str) -> Self {
        let mut sheet = Self::default();
        let clean = without_comments(css.trim_start_matches('\u{feff}'));
        sheet.block(&clean, Screens::ALL, None);
        sheet.partly |= !is_balanced(&clean);
        sheet.text = clean;
        sheet
    }

    fn block(&mut self, css: &str, screens: Screens, parent: Option<&str>) {
        let bytes = css.as_bytes();
        let mut from = 0;
        let mut at = 0;
        while let Some(byte) = bytes.get(at) {
            match byte {
                b'"' | b'\'' => at = string_end(bytes, at),
                b'\\' => at += 2,
                b';' => {
                    let line = css.get(from..at).unwrap_or_default().trim();
                    self.statement(line);
                    at += 1;
                    if parent.is_some() || line.starts_with('@') {
                        from = at;
                    }
                }
                b'{' => {
                    let end = block_end(bytes, at);
                    let prelude = css.get(from..at).unwrap_or_default().trim();
                    let body = css.get(at + 1..end).unwrap_or_default();
                    self.blocks += 1;
                    self.rule(prelude, body, screens, parent);
                    at = end + 1;
                    from = at;
                }
                _ => at += 1,
            }
        }
        self.statement(css.get(from..).unwrap_or_default().trim());
    }

    fn statement(&mut self, line: &str) {
        if let Some(import) = after_name(line, "@import") {
            self.import(import);
        }
        self.partly |= after_name(line, "@namespace").is_some();
    }

    fn import(&mut self, text: &str) {
        let text = text.trim();
        let target = text
            .strip_prefix("url(")
            .and_then(|rest| rest.split_once(')'))
            .map_or(text, |(url, _)| url)
            .trim();
        let target = target
            .trim_start_matches(['"', '\''])
            .split(['"', '\''])
            .next()
            .unwrap_or_default();
        self.partly |= self.blocks > 0 || !is_plain_import(text);
        self.imports.push(target.to_owned());
    }

    fn rule(&mut self, prelude: &str, body: &str, screens: Screens, parent: Option<&str>) {
        if parent.is_none() && split_top(prelude, b';').len() > 1 {
            return;
        }
        if let Some(query) = after_name(prelude, "@media") {
            if !only_print(query) {
                self.fluid |= query.to_ascii_lowercase().contains("width");
                self.inside(body, screens.and(screens_of(query)), parent);
            }
            return;
        }
        if let Some(rest) = prelude.strip_prefix('@') {
            let name = rest
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            match name.as_str() {
                "layer" => {
                    self.partly |= !is_a_layer(prelude);
                    self.inside(body, screens, parent);
                }
                "supports" | "container" | "scope" | "document" | "-moz-document"
                | "starting-style" => {
                    self.inside(body, screens.and(Screens::SOMETIMES), parent);
                }
                "keyframes" | "-webkit-keyframes" => self.moves(rest, body),
                _ => {}
            }
            return;
        }
        let selector = parent.map_or_else(
            || Some(prelude.to_owned()),
            |parent| nested(parent, prelude),
        );
        match selector {
            Some(selector) => self.inside(body, screens, Some(&selector)),
            None => self.partly = true,
        }
    }

    fn moves(&mut self, prelude: &str, body: &str) {
        self.shifting |= body
            .split('}')
            .filter_map(|step| step.rsplit_once('{'))
            .any(|(_, step)| {
                declarations(step)
                    .iter()
                    .any(|found| aligns(found) || found.property == "display")
            });
        let resizes = body
            .split('}')
            .filter_map(|step| step.rsplit_once('{'))
            .any(|(_, step)| declarations(step).iter().any(sizes_or_auto));
        if resizes && let Some(name) = prelude.split_whitespace().nth(1) {
            self.moving.push(name.trim_matches(['"', '\'']).to_owned());
        }
    }

    fn inside(&mut self, body: &str, screens: Screens, selector: Option<&str>) {
        let nested = body.contains('{');
        if nested && self.depth >= DEEPEST {
            self.partly = true;
            return;
        }
        if nested {
            self.depth += 1;
            self.block(body, screens, selector);
            self.depth -= 1;
        }
        let Some(selector) = selector else {
            return;
        };
        let own = if nested {
            Cow::Owned(without_blocks(body))
        } else {
            Cow::Borrowed(body)
        };
        let found = declarations(&own);
        self.partly |= has_escaped_name(&own);
        if found.is_empty() {
            return;
        }
        let screens = if may_be_dropped(selector) {
            screens.and(Screens::SOMETIMES)
        } else {
            screens
        };
        let found: Arc<[Declaration]> = found.into();
        for part in split_top(selector, b',') {
            self.add(part.trim(), &found, screens);
        }
    }

    fn add(&mut self, text: &str, found: &Arc<[Declaration]>, screens: Screens) {
        if text.contains("::") || [":before", ":after"].iter().any(|p| text.ends_with(p)) {
            self.drawn.extend(found.iter().cloned());
            return;
        }
        let plain = without_states(&without_open(text));
        let readable = Some(&plain)
            .filter(|plain| !plain.contains(":scope") && plain.matches('(').count() <= 2 * DEEPEST);
        let Some(selector) = readable.and_then(|plain| Selector::parse(plain).ok()) else {
            self.unclear.extend(found.iter().cloned());
            return;
        };
        self.cased += usize::from(names_in_capitals(&plain));
        if plain.contains("[open")
            && found
                .iter()
                .any(|found| sizes_or_auto(found) || aligns(found) || makes_a_box(found))
        {
            self.unclear.extend(found.iter().cloned());
        }
        let by_name = plain.contains(['.', '[', '#']);
        if found.iter().any(makes_a_box) {
            self.boxing.push(plain.clone());
        }
        let named = by_name && found.iter().any(sizes_or_auto);
        let settled = settles_both(found);
        if named && !settled && found.iter().any(sizes) {
            self.sizing.push(plain.clone());
        }
        let place = place_of(&plain).filter(|_| found.iter().any(sizes_or_auto));
        let settles_here = place.as_ref().filter(|_| settled).map(|(_, near)| *near);
        self.placed.extend(place.filter(|_| !settled));
        let index = self.rules.len();
        self.rules.push(Rule {
            text: named.then(|| plain.clone().into()),
            selector,
            declarations: Arc::clone(found),
            settles_here,
            screens: Screens {
                every: screens.every && plain == text,
                ..screens
            },
        });
        match key_of(&plain) {
            Key::Id(id) => self.by_id.entry(id).or_default(),
            Key::Class(class) => self.by_class.entry(class).or_default(),
            Key::Tag(tag) => self.by_tag.entry(tag).or_default(),
            Key::Anywhere => &mut self.anywhere,
        }
        .push(index);
    }

    fn matching(&self, element: &ElementRef<'_>) -> Vec<usize> {
        let value = element.value();
        let by_id = value.id().and_then(|id| self.by_id.get(id));
        let by_class = value.classes().filter_map(|class| self.by_class.get(class));
        by_id
            .into_iter()
            .chain(by_class)
            .chain(self.by_tag.get(value.name()))
            .flatten()
            .chain(&self.anywhere)
            .copied()
            .filter(|index| {
                self.rules
                    .get(*index)
                    .is_some_and(|rule| rule.selector.matches(element))
            })
            .collect()
    }
}

fn is_plain_import(text: &str) -> bool {
    let end = if text
        .get(..4)
        .is_some_and(|start| start.eq_ignore_ascii_case("url("))
    {
        text.find(')')
    } else {
        text.get(1..)
            .and_then(|rest| rest.find(['"', '\'']))
            .map(|at| at + 1)
    };
    let rest = end
        .and_then(|end| text.get(end + 1..))
        .unwrap_or(".")
        .trim()
        .to_ascii_lowercase();
    matches!(rest.as_str(), "" | "all" | "layer")
        || rest
            .strip_prefix("layer(")
            .is_some_and(|name| name.find(')') == Some(name.len().saturating_sub(1)))
}

fn has_escaped_name(body: &str) -> bool {
    body.split(';').any(|declaration| {
        declaration
            .split_once(':')
            .is_some_and(|(name, _)| name.contains('\\'))
    })
}

fn makes_a_box(found: &Declaration) -> bool {
    found.property == "display"
        && ["flex", "grid", "var(", "\\"]
            .iter()
            .any(|kind| found.value.contains(kind))
}

fn names_in_capitals(selector: &str) -> bool {
    selector.split(['.', '#']).skip(1).any(|name| {
        name.chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
            .any(char::is_uppercase)
    })
}

fn may_be_dropped(selector: &str) -> bool {
    split_top(selector, b',').into_iter().any(is_odd)
}

fn is_odd(part: &str) -> bool {
    const LEGACY: [&str; 4] = ["after", "before", "first-letter", "first-line"];
    const PLAIN: [&str; 7] = [
        "backdrop",
        "cue",
        "details-content",
        "file-selector-button",
        "marker",
        "placeholder",
        "selection",
    ];
    const FILLED: [&str; 4] = ["cue", "highlight", "part", "slotted"];
    const WITH_STATES: [&str; 2] = ["file-selector-button", "part"];
    const FOLLOW: [&str; 5] = ["active", "focus", "focus-visible", "focus-within", "hover"];
    let bytes = part.as_bytes();
    let starts_name = |at: usize| {
        bytes
            .get(at)
            .is_some_and(|c| c.is_ascii_alphabetic() || !c.is_ascii() || b"-_\\".contains(c))
    };
    if part.contains(">>>") || part.contains("/deep/") {
        return true;
    }
    let (mut at, mut depth) = (0, 0_usize);
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' | b'\'' => {
                at = string_end(bytes, at);
                continue;
            }
            b'\\' => at += 1,
            b'[' => {
                while bytes.get(at).is_some_and(|c| *c != b']') {
                    at = if matches!(bytes.get(at), Some(b'"' | b'\'')) {
                        string_end(bytes, at)
                    } else {
                        at + 1
                    };
                }
            }
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b'.' | b'#' if !starts_name(at + 1) => return true,
            b':' => {
                let double = bytes.get(at + 1) == Some(&b':');
                let from = at + 1 + usize::from(double);
                let (name, mut after) = first_name(part.get(from..).unwrap_or_default());
                let name = name.to_ascii_lowercase();
                if name.is_empty() || name.starts_with('-') {
                    return true;
                }
                if !double && !LEGACY.contains(&name.as_str()) {
                    at = from;
                    continue;
                }
                let filled = after
                    .strip_prefix('(')
                    .and_then(|inside| Some((inside, closing(inside)?)));
                let known = if let Some((inside, end)) = filled {
                    after = inside.get(end + 1..).unwrap_or_default();
                    double
                        && FILLED.contains(&name.as_str())
                        && inside.get(..end).is_some_and(|inside| {
                            is_a_name(inside, if name == "part" { " -_" } else { "-_" })
                        })
                } else {
                    LEGACY.contains(&name.as_str()) || PLAIN.contains(&name.as_str())
                };
                let states = after.trim_end();
                return !known
                    || depth > 0
                    || !(states.is_empty()
                        || WITH_STATES.contains(&name.as_str())
                            && states.strip_prefix(':').is_some_and(|states| {
                                states.split(':').all(|state| FOLLOW.contains(&state))
                            }));
            }
            _ => {}
        }
        at += 1;
    }
    false
}

fn is_a_name(text: &str, marks: &str) -> bool {
    text.trim()
        .starts_with(|c: char| c.is_ascii_alphabetic() || c == '-' || c == '_')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || marks.contains(c))
}

fn first_name(text: &str) -> (&str, &str) {
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(text.len());
    text.split_at(end)
}

fn is_a_layer(prelude: &str) -> bool {
    let name = after_name(prelude.trim(), "@layer")
        .unwrap_or(prelude)
        .trim();
    name.is_empty()
        || name.split('.').all(|part| {
            part.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '-')
                && !part.starts_with("-0")
                && part
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        })
}

fn is_balanced(css: &str) -> bool {
    let bytes = css.as_bytes();
    let mut open = Vec::new();
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' | b'\'' => {
                at = string_end(bytes, at);
                continue;
            }
            b'\\' => at += 1,
            b'(' | b'[' | b'{' => open.push(*byte),
            b')' | b']' | b'}' => {
                let fits = match open.pop() {
                    Some(b'(') => *byte == b')',
                    Some(b'[') => *byte == b']',
                    Some(_) => *byte == b'}',
                    None => false,
                };
                if !fits {
                    return false;
                }
            }
            _ => {}
        }
        at += 1;
    }
    open.is_empty()
}

fn after_name<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.get(..name.len())
        .filter(|start| start.eq_ignore_ascii_case(name))
        .and_then(|_| text.get(name.len()..))
}

const STATES: [&str; 12] = [
    "active",
    "any-link",
    "checked",
    "disabled",
    "enabled",
    "focus",
    "focus-visible",
    "focus-within",
    "hover",
    "link",
    "target",
    "visited",
];

fn before_states(part: &str) -> &str {
    let mut letters = part.char_indices();
    let mut depth = 0_usize;
    while let Some((at, c)) = letters.next() {
        match c {
            '\\' => _ = letters.next(),
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => return part.get(..at).unwrap_or_default(),
            _ => {}
        }
    }
    part
}

fn place_of(selector: &str) -> Option<(String, bool)> {
    const NEAR: [&str; 7] = [
        ":empty", ":first-", ":has(", ":last-", ":nth-", ":only-", ":root",
    ];
    let by_name = |text: &str| NEAR.iter().any(|name| text.contains(name));
    let mut depth = 0_usize;
    let mut start = 0;
    let mut near = by_name(selector);
    let selector = selector.trim();
    for (at, c) in selector.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ' ' | '\t' | '\n' | '>' | '+' | '~' if depth == 0 => {
                start = at + 1;
                near |= matches!(c, '+' | '~');
            }
            _ => {}
        }
    }
    let part = selector.get(start..).filter(|part| !part.is_empty())?;
    if by_name(part) {
        let named = before_states(part);
        let named = if named.is_empty() { "*" } else { named };
        return Some((named.to_owned(), true));
    }
    (start > 0).then(|| (part.to_owned(), near))
}

fn without_open(selector: &str) -> String {
    let mut out = String::with_capacity(selector.len());
    let selector = without_not(selector, &|inside| inside.contains("[open"));
    let mut parts = selector.split("[open]");
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        if opens_compound(&out) {
            out.push('*');
        }
        out.push_str(part);
    }
    out
}

fn without_states(selector: &str) -> String {
    let selector = without_not(selector, &|inside| {
        STATES
            .iter()
            .any(|state| inside.contains(&format!(":{state}")))
    });
    let selector = selector.as_str();
    let mut out = String::with_capacity(selector.len());
    let mut rest = selector;
    while let Some((before, after)) = rest.split_once(':') {
        out.push_str(before);
        let name: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let known = matches!(
            name.as_str(),
            "not"
                | "is"
                | "where"
                | "has"
                | "root"
                | "empty"
                | "first-child"
                | "last-child"
                | "only-child"
                | "nth-child"
                | "nth-last-child"
                | "first-of-type"
                | "last-of-type"
                | "only-of-type"
                | "nth-of-type"
                | "nth-last-of-type"
        );
        let state = STATES.contains(&name.as_str());
        if known || !state || before.ends_with('\\') {
            out.push(':');
            rest = after;
            continue;
        }
        if opens_compound(&out) {
            out.push('*');
        }
        rest = after.get(name.len()..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

type Matches = Rc<[(usize, usize)]>;

#[derive(Debug, Clone, Default)]
pub(crate) struct Styles {
    sheets: Vec<Arc<Sheet>>,
    pub(crate) complete: bool,
    matched: RefCell<HashMap<usize, Matches>>,
}

impl Styles {
    pub(crate) fn new(sheets: Vec<Arc<Sheet>>, complete: bool) -> Self {
        Self {
            sheets,
            complete,
            matched: RefCell::default(),
        }
    }

    fn rules(&self, element: &ElementRef<'_>) -> impl Iterator<Item = &Rule> {
        let key = std::ptr::from_ref(element.value()).addr();
        let known = self.matched.borrow().get(&key).cloned();
        let found = known.unwrap_or_else(|| {
            let found: Matches = self
                .sheets
                .iter()
                .enumerate()
                .flat_map(|(at, sheet)| {
                    sheet
                        .matching(element)
                        .into_iter()
                        .map(move |rule| (at, rule))
                })
                .collect();
            drop(self.matched.borrow_mut().insert(key, Rc::clone(&found)));
            found
        });
        (0..found.len()).filter_map(move |at| {
            let (sheet, rule) = found.get(at)?;
            self.sheets.get(*sheet)?.rules.get(*rule)
        })
    }

    pub(crate) fn given_on_a_phone(&self, element: &ElementRef<'_>) -> Vec<Given> {
        let given = |declaration: &Declaration, always| Given {
            property: declaration.property,
            value: declaration.value.clone(),
            always,
        };
        let style = declarations(element.attr("style").unwrap_or_default());
        self.rules(element)
            .filter(|rule| rule.screens.mobile)
            .flat_map(|rule| {
                rule.declarations
                    .iter()
                    .map(|declaration| given(declaration, rule.screens.every))
            })
            .chain(style.iter().map(|declaration| given(declaration, true)))
            .collect()
    }

    pub(crate) fn values(&self, element: &ElementRef<'_>, property: &str) -> Vec<String> {
        let mut found: Vec<String> = self
            .rules(element)
            .flat_map(|rule| rule.declarations.iter())
            .filter(|declaration| declaration.property == property)
            .map(|declaration| declaration.value.clone())
            .collect();
        found.extend(
            declarations(element.attr("style").unwrap_or_default())
                .into_iter()
                .filter(|declaration| declaration.property == property)
                .map(|declaration| declaration.value),
        );
        found
    }

    pub(crate) fn animates_size(&self, element: &ElementRef<'_>) -> bool {
        let used: Vec<String> = ["animation", "animation-name"]
            .iter()
            .flat_map(|property| self.values(element, property))
            .collect();
        !used.is_empty()
            && self
                .sheets
                .iter()
                .flat_map(|sheet| &sheet.moving)
                .any(|name| {
                    let name = name.to_ascii_lowercase();
                    used.iter().any(|value| {
                        value.contains("var(")
                            || value
                                .to_ascii_lowercase()
                                .split([' ', ','])
                                .any(|word| word.trim_matches(['"', '\'']) == name)
                    })
                })
    }

    pub(crate) fn texts(&self) -> impl Iterator<Item = &String> {
        self.sheets.iter().map(|sheet| &sheet.text)
    }

    pub(crate) fn always_sets(&self, element: &ElementRef<'_>, property: &str) -> bool {
        let undone = self
            .values(element, property)
            .iter()
            .any(|value| value == "revert-layer");
        if undone {
            return false;
        }
        self.rules(element)
            .filter(|rule| rule.screens.every)
            .flat_map(|rule| rule.declarations.iter())
            .any(|declaration| declaration.property == property && is_length(&declaration.value))
            || declarations(element.attr("style").unwrap_or_default())
                .iter()
                .any(|declaration| {
                    declaration.property == property && is_length(&declaration.value)
                })
    }

    pub(crate) fn sets_everywhere(&self, element: &ElementRef<'_>, property: &str) -> bool {
        let sets = |found: &[Declaration]| found.iter().any(|found| found.property == property);
        sets(&declarations(element.attr("style").unwrap_or_default()))
            || self
                .rules(element)
                .any(|rule| rule.screens.every && sets(&rule.declarations))
    }

    pub(crate) fn shifts(&self) -> bool {
        self.sheets.iter().any(|sheet| sheet.shifting)
    }

    pub(crate) fn sets_only_when(
        &self,
        element: &ElementRef<'_>,
        property: &str,
        switched: Switched<'_>,
    ) -> bool {
        let inline = declarations(element.attr("style").unwrap_or_default())
            .iter()
            .any(|declaration| declaration.property == property);
        !inline
            && !self
                .rules(element)
                .filter(|rule| {
                    rule.screens.every
                        && rule.declarations.iter().any(|declaration| {
                            declaration.property == property && is_length(&declaration.value)
                        })
                })
                .any(|rule| {
                    rule.text
                        .as_ref()
                        .is_none_or(|text| relaxed(text, switched).is_none())
                })
    }

    pub(crate) fn sized_when(&self, switched: Switched<'_>) -> Option<Vec<Selector>> {
        self.when(|sheet| &sheet.sizing, switched)
    }

    fn is_settled_by_place(&self, element: &ElementRef<'_>, by_neighbours: bool) -> bool {
        let leaves = |rule: &&Rule| rule.settles_here.is_some_and(|near| near || !by_neighbours);
        if !self.rules(element).any(|rule| leaves(&rule)) {
            return false;
        }
        let own = declarations(element.attr("style").unwrap_or_default());
        let left: Vec<&Declaration> = self
            .rules(element)
            .filter(|rule| !leaves(rule))
            .flat_map(|rule| rule.declarations.iter())
            .chain(&own)
            .collect();
        let sets = |end: &str| {
            left.iter()
                .any(|found| found.property.ends_with(end) && sizes(found))
        };
        let has = |names: [&str; 2]| left.iter().any(|found| names.contains(&found.property));
        ((sets("width") || sets("inline-size")) && !has(["height", "block-size"]))
            || ((sets("height") || sets("block-size")) && !has(["width", "inline-size"]))
    }

    pub(crate) fn sizes_by_place(&self, element: &ElementRef<'_>, by_neighbours: bool) -> bool {
        self.is_settled_by_place(element, by_neighbours)
            || self.has_a_place_for(element, by_neighbours)
    }

    fn has_a_place_for(&self, element: &ElementRef<'_>, by_neighbours: bool) -> bool {
        self.sheets.iter().any(|sheet| {
            sheet
                .places
                .get_or_init(|| {
                    let parsed = sheet
                        .placed
                        .iter()
                        .map(|(part, near)| Some((Selector::parse(part).ok()?, *near)));
                    parsed.flatten().collect()
                })
                .iter()
                .any(|(part, near)| (*near || !by_neighbours) && part.matches(element))
        })
    }

    pub(crate) fn boxes(&self) -> impl Iterator<Item = &str> {
        self.sheets
            .iter()
            .flat_map(|sheet| sheet.boxing.iter().map(String::as_str))
    }

    pub(crate) fn boxed_when(&self, switched: Switched<'_>) -> Option<Vec<Selector>> {
        self.when(|sheet| &sheet.boxing, switched)
    }

    fn when(
        &self,
        texts: impl Fn(&Sheet) -> &Vec<String>,
        switched: Switched<'_>,
    ) -> Option<Vec<Selector>> {
        let texts: BTreeSet<String> = self
            .sheets
            .iter()
            .flat_map(|sheet| texts(sheet))
            .filter_map(|text| relaxed(text, switched))
            .collect();
        texts
            .iter()
            .map(|text| Selector::parse(text).ok())
            .collect()
    }

    pub(crate) fn unclear(&self, properties: &[&str]) -> bool {
        !self.complete
            || self.sheets.iter().any(|sheet| {
                sheet.partly
                    || sheet
                        .unclear
                        .iter()
                        .any(|declaration| properties.contains(&declaration.property))
            })
    }

    pub(crate) fn draws(&self, properties: &[&str]) -> bool {
        self.sheets
            .iter()
            .flat_map(|sheet| &sheet.drawn)
            .any(|declaration| properties.contains(&declaration.property))
    }

    pub(crate) fn react_to(&self, attribute: &str) -> bool {
        self.sheets.iter().any(|sheet| {
            mentions_attribute(&sheet.text, attribute) || prints_attribute(&sheet.text, attribute)
        })
    }

    pub(crate) const fn are_none(&self) -> bool {
        self.complete && self.sheets.is_empty()
    }

    pub(crate) fn are_fluid(&self) -> bool {
        self.sheets.iter().any(|sheet| sheet.fluid)
    }

    pub(crate) fn mentions(&self, text: &str) -> bool {
        self.sheets.iter().any(|sheet| sheet.text.contains(text))
    }
}

fn prints_attribute(css: &str, attribute: &str) -> bool {
    css.split("attr(").skip(1).any(|rest| {
        rest.trim_start()
            .strip_prefix(attribute)
            .is_some_and(|after| after.starts_with([')', ' ', ',']))
    })
}

pub(crate) fn reads_attribute(script: &str, attribute: &str) -> bool {
    ["getAttribute(", "hasAttribute(", "attr("]
        .iter()
        .any(|call| {
            script.split(call).skip(1).any(|rest| {
                rest.trim_start()
                    .strip_prefix(['"', '\'', '`'])
                    .and_then(|rest| rest.strip_prefix(attribute))
                    .is_some_and(|after| after.starts_with(['"', '\'', '`']))
            })
        })
}

fn after_attribute<'a>(rest: &'a str, attribute: &str) -> Option<&'a str> {
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('*').unwrap_or(rest);
    let rest = rest.strip_prefix('|').unwrap_or(rest);
    after_name(rest, attribute)
}

pub(crate) fn selects_attribute(script: &str, attribute: &str) -> bool {
    script.split('[').skip(1).any(|rest| {
        after_attribute(rest, attribute).is_some_and(|after| {
            after
                .trim_start_matches(['~', '|', '^', '$', '*'])
                .starts_with('=')
                || after.strip_prefix(']').is_some_and(|end| {
                    end.starts_with(['"', '\'', '`', ')', ',', ':', '[', '.', ' ', '>'])
                })
        })
    })
}

pub(crate) fn mentions_attribute(text: &str, attribute: &str) -> bool {
    text.split('[').skip(1).any(|rest| {
        after_attribute(rest, attribute)
            .map(str::trim_start)
            .is_some_and(|after| {
                after.starts_with([']', '='])
                    || ["~=", "|=", "^=", "$=", "*="]
                        .iter()
                        .any(|operator| after.starts_with(operator))
            })
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use scraper::{ElementRef, Html, Selector};

    use super::{
        Key, Sheet, Styles, is_balanced, key_of, may_be_dropped, mentions_attribute, place_of,
        relaxed, selects_attribute, without_states,
    };

    #[test]
    fn css_that_browsers_read_in_another_way_is_not_trusted() {
        for css in [
            "p{color:red}@import 'a.css';",
            "@font-face{font-family:x}@import 'a.css';",
            "@import 'a.css' print;",
            "@namespace url(x);img{ height:auto }",
            "@layer a,b{img{ height:auto }}",
            "@layer 1a{img{ height:auto }}",
            "p{background:url(x.png}img{ height:auto }",
            "p[a{}img{ height:auto }",
        ] {
            assert!(Sheet::parse(css).partly, "{css}");
        }
        for css in [
            "@charset 'utf-8';@layer a,b;@import 'a.css';@import url(b.css) layer(x);p{ color:red }",
            "p{background:url(x.png);content:')'}@media print{a{b:c}}",
            "@layer{p{color:red}}@layer base.a-b{p{color:red}}",
        ] {
            assert!(!Sheet::parse(css).partly, "{css}");
        }
        assert_eq!(
            Sheet::parse(".a{width:1px};img{ height:auto }").rules.len(),
            1
        );
        assert_eq!(Sheet::parse(".a{width:1px;;height:auto}").rules.len(), 1);
        assert!(is_balanced("a{b:c('(')}") && !is_balanced("a}"));
    }

    #[test]
    fn a_list_with_an_unknown_part_may_be_dropped() {
        for selector in [
            ".r::nothing,.r",
            ".r,a::-ms-x",
            ".r>>>p,.r",
            ".r /deep/ p,.r",
            ".r:before:after,.r",
            ".r,p::after:hoverr",
            "a::before .x,.r",
            "b::before>i,.r",
            "a::before.x,.r",
            "b::before(x),.r",
            "b::part(),.r",
            "b::slotted,.r",
            "::selection::before,.r",
            "b::after:hover:foo,.r",
            "b:not(:hover..x),.r",
            "b:not(i::before),.r",
            "a::before:hover,.r",
            "::placeholder:hover,.r",
            "b::part(1),.r",
            "b::slotted(b c),.r",
            ".5x,.r",
            "a:,.r",
        ] {
            assert!(may_be_dropped(selector), "{selector}");
        }
        for selector in [
            ".r::before,.r",
            ".r::part(x)",
            "a:hover,.r",
            "a:hover::before,.r::after",
            "b::part(x y):hover,.r",
        ] {
            assert!(!may_be_dropped(selector), "{selector}");
        }
    }

    #[test]
    fn attributes_are_found_in_every_way_to_select_them() {
        for script in [
            "$('img:not([width])')",
            "q('[width],b')",
            "q(\"img[width]\")",
            "q('img[WIDTH=\"1\"]')",
        ] {
            assert!(selects_attribute(script, "width"), "{script}");
        }
        assert!(!selects_attribute("size[width]=1", "width"));
        for css in ["img[*|width]", "img[|width]", "img[WIDTH]"] {
            assert!(mentions_attribute(css, "width"), "{css}");
        }
        assert!(!mentions_attribute("img[data-width]", "width"));
    }

    fn styles(css: &str) -> Styles {
        Styles::new(vec![Arc::new(Sheet::parse(css))], true)
    }

    fn first<'a>(document: &'a Html, selector: &str) -> ElementRef<'a> {
        document
            .select(&Selector::parse(selector).unwrap())
            .next()
            .unwrap()
    }

    #[test]
    fn an_animation_that_sizes_an_element_is_seen() {
        let page = Html::parse_document("<img class=l>");
        let image = first(&page, "img");
        let animated = |css: &str| styles(css).animates_size(&image);
        let pulse = "@keyframes p{0%{width:1px}50%{width:2px}}";
        assert!(animated(&format!("{pulse} .l{{animation:p 1s infinite}}")));
        assert!(animated(&format!("{pulse} .l{{animation-name:x,p}}")));
        assert!(!animated(&format!("{pulse} .b{{animation:p 1s}}")));
        assert!(!animated("@keyframes p{to{opacity:0}} .l{animation:p 1s}"));
        assert_eq!(
            styles("\u{feff}img{ width:3px }")
                .values(&image, "width")
                .len(),
            1
        );
    }

    #[test]
    fn values_come_from_rules_nesting_and_the_style_attribute() {
        let page = Html::parse_document("<div class=card><img style='height: 4px' id=a></div>");
        let styles = styles(
            "@layer base { img, video { max-width: 100%; height: auto } } .card { color: red; & img { width: 50% } } @import url(\"x.css\");",
        );
        let image = first(&page, "img");
        assert_eq!(styles.values(&image, "height"), ["auto", "4px"], "height");
        assert_eq!(styles.values(&image, "width"), ["50%"], "nested");
        assert_eq!(styles.values(&image, "max-width"), ["100%"], "max");
    }

    #[test]
    fn states_are_dropped_and_unknown_parts_are_unclear() {
        assert_eq!(without_states("a:hover > :focus b:not(:active)"), "a > * b");
        let styles = styles("img:somewhere(3) { width: 3px }");
        assert!(styles.unclear(&["width"]), "unclear");
        assert!(!styles.unclear(&["height"]), "other properties are clear");
    }

    #[test]
    fn names_that_a_script_switches_are_taken_out_of_a_selector() {
        let open = |name: &str| matches!(name, ".open" | "[data-on" | ".md:h-1");
        for (selector, relaxed_to) in [
            (".box.open img", Some(".box img")),
            (":is(.box).open img", Some(":is(.box) img")),
            (".open", Some("*")),
            ("a > .open:first-child", Some("a > *:first-child")),
            (":is(.open, .b) img", Some(":is(*, .b) img")),
            ("img[data-on=\"x\"]", Some("img")),
            (".md\\:h-1", Some("*")),
            (".box:not(.open) img", Some(".box img")),
            (":not(:is(.open)) img", Some("* img")),
            (".opened img:not(.b)", None),
            ("img", None),
        ] {
            assert_eq!(
                relaxed(selector, &open).as_deref(),
                relaxed_to,
                "{selector}"
            );
        }
    }

    #[test]
    fn deep_nesting_ends_and_is_unclear() {
        let deep = Styles::new(
            vec![Arc::new(Sheet::parse(&"a{color:red\n".repeat(20_000)))],
            true,
        );
        assert!(deep.unclear(&["width"]), "too deep");
        assert!(!styles("a{b{c{ color:red }}}").unclear(&["width"]), "read");
    }

    #[test]
    fn the_place_of_a_rule_is_its_last_compound() {
        for (selector, place) in [
            ("img", None),
            (".a img", Some(("img", false))),
            ("p + img", Some(("img", true))),
            ("li:first-child img", Some(("img", true))),
            ("img:last-child", Some(("img", true))),
            (":last-child", Some(("*", true))),
            (r".last\:q:last-child", Some((r".last\:q", true))),
            ("img[alt='a:b']:last-child", Some(("img[alt='a:b']", true))),
        ] {
            let place = place.map(|(part, near): (&str, bool)| (part.to_owned(), near));
            assert_eq!(place_of(selector), place, "{selector}");
        }
    }

    #[test]
    fn keys_use_the_last_compound() {
        assert_eq!(
            key_of("#a .b > img.c:first-child"),
            Key::Class("c".to_owned())
        );
        assert_eq!(key_of(".b img[src~=x]"), Key::Tag("img".to_owned()));
        assert_eq!(key_of(".b :first-child"), Key::Anywhere);
        assert_eq!(key_of(":is(.a .b)"), Key::Anywhere);
    }

    #[test]
    fn attribute_mentions() {
        assert!(mentions_attribute("a[ rel ~= x ]", "rel"), "operator");
        assert!(mentions_attribute("[lang]", "lang"), "presence");
        assert!(!mentions_attribute("a[relation]", "rel"), "longer name");
    }
}
