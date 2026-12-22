use std::collections::HashMap;
use std::sync::Arc;

use scraper::{ElementRef, Selector};

const TRACKED: [&str; 28] = [
    "align-self",
    "all",
    "aspect-ratio",
    "block-size",
    "border",
    "box-sizing",
    "content-visibility",
    "display",
    "flex",
    "flex-basis",
    "flex-grow",
    "height",
    "image-orientation",
    "inline-size",
    "max-block-size",
    "max-height",
    "max-inline-size",
    "max-width",
    "min-block-size",
    "min-height",
    "min-inline-size",
    "min-width",
    "object-fit",
    "padding",
    "position",
    "visibility",
    "width",
    "zoom",
];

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

    const fn both(self) -> bool {
        self.mobile && self.desktop
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Declaration {
    property: &'static str,
    value: String,
}

#[derive(Debug)]
struct Rule {
    selector: Selector,
    declarations: Arc<[Declaration]>,
    screens: Screens,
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
    pub(crate) imports: Vec<String>,
}

fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some((before, after)) = rest.split_once("/*") {
        out.push_str(before);
        out.push(' ');
        rest = after.split_once("*/").map_or("", |(_, tail)| tail);
    }
    out.push_str(rest);
    out
}

fn string_end(bytes: &[u8], at: usize) -> usize {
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

fn length(value: &str) -> Option<f64> {
    let value = value.trim();
    if let Some(px) = value.strip_suffix("px") {
        return px.trim().parse().ok();
    }
    value
        .strip_suffix("rem")
        .or_else(|| value.strip_suffix("em"))
        .and_then(|em| em.trim().parse::<f64>().ok())
        .map(|em| em * 16.0)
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
    let part = name.rsplit('-').next().unwrap_or_default();
    if name.starts_with("padding-") {
        "padding"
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
        let clean = without_comments(css);
        sheet.block(&clean, Screens::ALL, None);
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
                    if let Some(import) = line.strip_prefix("@import") {
                        self.import(import);
                    }
                    at += 1;
                    from = at;
                }
                b'{' => {
                    let end = block_end(bytes, at);
                    let prelude = css.get(from..at).unwrap_or_default().trim();
                    let body = css.get(at + 1..end).unwrap_or_default();
                    self.rule(prelude, body, screens, parent);
                    at = end + 1;
                    from = at;
                }
                _ => at += 1,
            }
        }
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
        self.imports.push(target.to_owned());
    }

    fn rule(&mut self, prelude: &str, body: &str, screens: Screens, parent: Option<&str>) {
        if let Some(query) = prelude.strip_prefix("@media") {
            if !only_print(query) {
                self.block(body, screens.and(screens_of(query)), parent);
            }
            return;
        }
        if let Some(rest) = prelude.strip_prefix('@') {
            let name = rest
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .next()
                .unwrap_or_default();
            match name {
                "layer" => self.block(body, screens, parent),
                "supports" | "container" | "scope" | "document" | "-moz-document" => {
                    self.block(body, screens.and(Screens::SOMETIMES), parent);
                }
                _ => {}
            }
            return;
        }
        let selector = match parent {
            Some(parent) if prelude.contains('&') => {
                prelude.replace('&', &format!(":is({parent})"))
            }
            Some(parent) => format!(":is({parent}) {prelude}"),
            None => prelude.to_owned(),
        };
        if body.contains('{') {
            self.block(body, screens, Some(&selector));
        }
        let found = declarations(body);
        if found.is_empty() {
            return;
        }
        let found: Arc<[Declaration]> = found.into();
        for part in split_top(&selector, b',') {
            self.add(part.trim(), &found, screens);
        }
    }

    fn add(&mut self, text: &str, found: &Arc<[Declaration]>, screens: Screens) {
        if text.contains("::") || [":before", ":after"].iter().any(|p| text.ends_with(p)) {
            return;
        }
        let plain = without_states(text);
        let Ok(selector) = Selector::parse(&plain) else {
            self.unclear.extend(found.iter().cloned());
            return;
        };
        let index = self.rules.len();
        self.rules.push(Rule {
            selector,
            declarations: Arc::clone(found),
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

    fn matching<'a>(&'a self, element: &'a ElementRef<'_>) -> impl Iterator<Item = &'a Rule> {
        let value = element.value();
        let by_id = value.id().and_then(|id| self.by_id.get(id));
        let by_class = value.classes().filter_map(|class| self.by_class.get(class));
        by_id
            .into_iter()
            .chain(by_class)
            .chain(self.by_tag.get(value.name()))
            .flatten()
            .chain(&self.anywhere)
            .filter_map(|index| self.rules.get(*index))
            .filter(|rule| rule.selector.matches(element))
    }
}

fn without_states(selector: &str) -> String {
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
        let state = matches!(
            name.as_str(),
            "hover"
                | "focus"
                | "focus-visible"
                | "focus-within"
                | "active"
                | "visited"
                | "link"
                | "any-link"
                | "disabled"
                | "enabled"
                | "checked"
                | "target"
        );
        if known || !state || before.ends_with('\\') {
            out.push(':');
            rest = after;
            continue;
        }
        if out.is_empty() || out.ends_with([' ', '>', '+', '~', '(', ',']) {
            out.push('*');
        }
        rest = after.get(name.len()..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Styles {
    sheets: Vec<Arc<Sheet>>,
    pub(crate) complete: bool,
}

impl Styles {
    pub(crate) const fn new(sheets: Vec<Arc<Sheet>>, complete: bool) -> Self {
        Self { sheets, complete }
    }

    pub(crate) fn values(&self, element: &ElementRef<'_>, property: &str) -> Vec<String> {
        let mut found: Vec<String> = self
            .sheets
            .iter()
            .flat_map(|sheet| sheet.matching(element))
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

    pub(crate) fn always_sets(&self, element: &ElementRef<'_>, property: &str) -> bool {
        self.sheets
            .iter()
            .flat_map(|sheet| sheet.matching(element))
            .filter(|rule| rule.screens.every)
            .flat_map(|rule| rule.declarations.iter())
            .any(|declaration| declaration.property == property)
            || declarations(element.attr("style").unwrap_or_default())
                .iter()
                .any(|declaration| declaration.property == property)
    }

    pub(crate) fn unclear(&self, properties: &[&str]) -> bool {
        !self.complete
            || self.sheets.iter().any(|sheet| {
                sheet
                    .unclear
                    .iter()
                    .any(|declaration| properties.contains(&declaration.property))
            })
    }

    pub(crate) fn react_to(&self, attribute: &str) -> bool {
        self.sheets.iter().any(|sheet| {
            mentions_attribute(&sheet.text, attribute) || prints_attribute(&sheet.text, attribute)
        })
    }

    pub(crate) fn mentions(&self, text: &str) -> bool {
        self.sheets.iter().any(|sheet| sheet.text.contains(text))
    }

    fn hides_itself(&self, element: &ElementRef<'_>) -> Screens {
        let value = element.value();
        if value.attr("hidden").is_some()
            || matches!(
                value.name(),
                "template" | "script" | "style" | "noscript" | "head"
            )
            || (value.name() == "dialog" && value.attr("open").is_none())
            || (value.name() == "input" && value.attr("type") == Some("hidden"))
            || declarations(value.attr("style").unwrap_or_default())
                .iter()
                .any(hides)
        {
            return Screens::ALL;
        }
        self.sheets
            .iter()
            .flat_map(|sheet| sheet.matching(element))
            .filter(|rule| rule.declarations.iter().any(hides))
            .fold(Screens::NONE, |found, rule| found.or(rule.screens))
    }

    pub(crate) fn may_be_hidden(&self, element: &ElementRef<'_>) -> bool {
        let mut hidden = self.hides_itself(element);
        for parent in element.ancestors().filter_map(ElementRef::wrap) {
            if hidden.both() {
                return true;
            }
            hidden = hidden.or(self.hides_itself(&parent));
            if parent.value().name() == "details" && parent.value().attr("open").is_none() {
                return true;
            }
        }
        hidden.both()
    }
}

fn hides(declaration: &Declaration) -> bool {
    match declaration.property {
        "display" => declaration.value == "none",
        "visibility" => matches!(declaration.value.as_str(), "hidden" | "collapse"),
        "content-visibility" => declaration.value == "hidden",
        _ => false,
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

pub(crate) fn selects_attribute(script: &str, attribute: &str) -> bool {
    script.split('[').skip(1).any(|rest| {
        rest.trim_start()
            .strip_prefix(attribute)
            .is_some_and(|after| {
                after
                    .trim_start_matches(['~', '|', '^', '$', '*'])
                    .starts_with('=')
                    || ["]\"", "]'", "]`"].iter().any(|end| after.starts_with(end))
            })
    })
}

pub(crate) fn mentions_attribute(text: &str, attribute: &str) -> bool {
    text.split('[').skip(1).any(|rest| {
        rest.trim_start()
            .strip_prefix(attribute)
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

    use super::{Key, Sheet, Styles, key_of, mentions_attribute, without_states};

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
    fn hidden_through_a_parent_a_media_query_and_a_state() {
        let page = Html::parse_document(
            "<div class=menu><a>x</a></div><p class=wide>y</p><i class=phone>z</i><b>b</b>",
        );
        let styles = styles(
            "/* .b{} */ .menu:not(.open) { display: none !important } @media (max-width: 600px) { .wide { display: none } } @media (min-width:300px){.phone{visibility:hidden}} @media print { b { display:none } }",
        );
        assert!(styles.may_be_hidden(&first(&page, "a")), "parent");
        assert!(
            !styles.may_be_hidden(&first(&page, "p")),
            "desktop shows it"
        );
        assert!(styles.may_be_hidden(&first(&page, "i")), "both widths");
        assert!(!styles.may_be_hidden(&first(&page, "b")), "print only");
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
        assert_eq!(
            without_states("a:hover > :focus b:not(:active)"),
            "a > * b:not(*)"
        );
        let styles = styles("img:somewhere(3) { width: 3px }");
        assert!(styles.unclear(&["width"]), "unclear");
        assert!(!styles.unclear(&["height"]), "other properties are clear");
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
