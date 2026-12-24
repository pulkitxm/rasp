use std::collections::HashMap;

use scraper::{ElementRef, Selector};

use super::styles::{
    Key, after_name, block_end, key_of, length, split_top, string_end, without_states,
};

pub(crate) const UNKNOWN: &str = "?";
const NARROWEST: f64 = 320.0;
const WIDEST: f64 = 500.0;

const MEASURED: [&str; 28] = [
    "border",
    "border-left",
    "border-left-width",
    "border-right",
    "border-right-width",
    "border-style",
    "border-width",
    "box-sizing",
    "display",
    "float",
    "font",
    "font-size",
    "height",
    "margin",
    "margin-left",
    "margin-right",
    "max-width",
    "min-height",
    "padding",
    "padding-left",
    "padding-right",
    "text-transform",
    "width",
    "border-inline-width",
    "margin-inline",
    "padding-inline",
    "content",
    UNKNOWN,
];

const HARMLESS: [&str; 99] = [
    "-moz-osx-font-smoothing",
    "-webkit-font-smoothing",
    "-webkit-tap-highlight-color",
    "accent-color",
    "align-content",
    "align-items",
    "align-self",
    "backdrop-filter",
    "background",
    "background-attachment",
    "background-clip",
    "background-color",
    "background-image",
    "background-origin",
    "background-position",
    "background-repeat",
    "background-size",
    "border-bottom",
    "border-bottom-color",
    "border-bottom-left-radius",
    "border-bottom-right-radius",
    "border-bottom-width",
    "border-collapse",
    "border-color",
    "border-left-color",
    "border-radius",
    "border-right-color",
    "border-spacing",
    "border-top",
    "border-top-color",
    "border-top-left-radius",
    "border-top-right-radius",
    "border-top-width",
    "bottom",
    "box-shadow",
    "break-after",
    "break-before",
    "break-inside",
    "caption-side",
    "caret-color",
    "clear",
    "color",
    "color-scheme",
    "cursor",
    "fill",
    "filter",
    "flex",
    "flex-basis",
    "flex-direction",
    "flex-flow",
    "flex-grow",
    "flex-shrink",
    "flex-wrap",
    "font-family",
    "font-style",
    "font-weight",
    "gap",
    "grid-gap",
    "grid-template-columns",
    "grid-template-rows",
    "hyphens",
    "justify-content",
    "line-height",
    "list-style-position",
    "margin-bottom",
    "margin-top",
    "max-height",
    "object-fit",
    "object-position",
    "opacity",
    "order",
    "orphans",
    "outline",
    "outline-color",
    "outline-offset",
    "outline-style",
    "outline-width",
    "overflow",
    "overflow-wrap",
    "overflow-x",
    "overflow-y",
    "padding-bottom",
    "padding-top",
    "page-break-after",
    "page-break-before",
    "page-break-inside",
    "pointer-events",
    "scroll-behavior",
    "scroll-margin-top",
    "scroll-padding-top",
    "stroke",
    "text-align",
    "text-overflow",
    "text-shadow",
    "top",
    "user-select",
    "vertical-align",
    "word-wrap",
    "z-index",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Given {
    pub(crate) property: &'static str,
    pub(crate) value: String,
    pub(crate) always: bool,
}

#[derive(Debug)]
struct Rule {
    selector: Selector,
    given: Vec<Given>,
}

#[derive(Debug, Default)]
pub(crate) struct Plain {
    rules: Vec<Rule>,
    by_key: HashMap<Key, Vec<usize>>,
    pub(crate) brings_fonts: bool,
}

fn is_harmless(name: &str, value: &str) -> bool {
    let value = value.trim_end_matches("!important").trim_end();
    match name {
        "list-style" => !value.contains('('),
        "list-style-type" => {
            matches!(value, "circle" | "decimal" | "disc" | "none" | "square")
        }
        "position" => matches!(value, "relative" | "static"),
        "white-space" => matches!(value, "normal" | "pre-line" | "pre-wrap"),
        "word-break" => matches!(value, "break-all" | "break-word" | "normal"),
        "text-wrap" => matches!(value, "balance" | "pretty" | "wrap"),
        "-moz-text-size-adjust"
        | "-ms-text-size-adjust"
        | "-webkit-text-size-adjust"
        | "text-size-adjust" => matches!(value, "100%" | "auto" | "none"),
        name => {
            HARMLESS.contains(&name)
                || ["--", "text-decoration", "transition"]
                    .iter()
                    .any(|start| name.starts_with(start))
        }
    }
}

pub(crate) fn declared(body: &str, always: bool) -> Vec<Given> {
    if body.contains("/*") || body.contains('\\') {
        return vec![Given {
            property: UNKNOWN,
            value: String::new(),
            always,
        }];
    }
    split_top(body, b';')
        .into_iter()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| {
            let (name, value) = line.split_once(':').unwrap_or((UNKNOWN, ""));
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim().to_ascii_lowercase();
            (!is_harmless(&name, &value)).then(|| Given {
                property: MEASURED
                    .into_iter()
                    .find(|known| *known == name)
                    .unwrap_or(UNKNOWN),
                value: value
                    .strip_suffix("!important")
                    .unwrap_or(&value)
                    .trim()
                    .to_owned(),
                always,
            })
        })
        .collect()
}

enum Applies {
    Always,
    Maybe,
    From(f64),
    Never,
}

fn applies(query: &str) -> Applies {
    let query = query.trim().to_ascii_lowercase();
    if query.starts_with("not ") {
        return Applies::Maybe;
    }
    let mut found = Applies::Always;
    for part in query.split(" and ").map(str::trim) {
        let limit = |name: &str| {
            let part = part.strip_prefix('(')?.strip_suffix(')')?;
            let (known, value) = part.split_once(':')?;
            (known.trim() == name).then(|| length(value))?
        };
        let (least, most) = (limit("min-width"), limit("max-width"));
        match part {
            "all" | "only screen" | "screen" => {}
            "only print" | "print" => return Applies::Never,
            _ if least.is_some_and(|width| width > WIDEST) => {
                return Applies::From(least.unwrap_or_default());
            }
            _ if least.is_some_and(|width| width <= NARROWEST)
                || most.is_some_and(|width| width >= WIDEST) => {}
            _ => found = Applies::Maybe,
        }
    }
    found
}

fn fits_from(css: &str, from: f64) -> bool {
    css.split(['{', '}', ';'])
        .filter(|line| line.contains(':'))
        .flat_map(|line| declared(line, false))
        .all(|given| match given.property {
            "max-width" => true,
            "width" => {
                given.value.ends_with('%')
                    || length(&given.value).is_some_and(|width| width <= from)
            }
            property => property != UNKNOWN,
        })
}

impl Plain {
    pub(crate) fn read(css: &str) -> Option<Self> {
        let mut plain = Self::default();
        plain.block(css, true, true)?;
        Some(plain)
    }

    fn block(&mut self, css: &str, always: bool, outside: bool) -> Option<()> {
        let mut rest = css.trim();
        while !rest.is_empty() {
            let bytes = rest.as_bytes();
            let mut at = 0;
            let open = loop {
                match bytes.get(at)? {
                    b'"' | b'\'' => at = string_end(bytes, at),
                    b'\\' => at += 2,
                    b';' => break None,
                    b'{' => break Some(at),
                    _ => at += 1,
                }
            };
            let end = open.map_or(at, |open| block_end(bytes, open));
            if let Some(open) = open {
                let prelude = rest.get(..open)?.trim();
                self.rule(prelude, rest.get(open + 1..end)?, always, outside)?;
            } else {
                let line = rest.get(..at)?;
                let known = after_name(line, "@import").or_else(|| after_name(line, "@charset"));
                self.brings_fonts |= known.filter(|_| outside)?.contains("//");
            }
            rest = rest.get(end + 1..)?.trim_start();
        }
        Some(())
    }

    fn rule(&mut self, prelude: &str, body: &str, always: bool, outside: bool) -> Option<()> {
        if let Some(query) = after_name(prelude, "@media") {
            for query in split_top(query, b',') {
                match applies(query) {
                    Applies::Always => self.block(body, always, false)?,
                    Applies::Maybe => self.block(body, false, false)?,
                    Applies::From(width) => fits_from(body, width).then_some(())?,
                    Applies::Never => {}
                }
            }
            return outside.then_some(());
        }
        if after_name(prelude, "@font-face").is_some() {
            self.brings_fonts = true;
            return (!body.to_ascii_lowercase().contains("size-adjust")).then_some(());
        }
        if ["@keyframes", "@-webkit-keyframes", "@page"]
            .iter()
            .any(|known| after_name(prelude, known).is_some())
        {
            return Some(());
        }
        if prelude.starts_with('@') || body.contains('{') {
            return None;
        }
        let given = declared(body, always);
        if given.is_empty() {
            return Some(());
        }
        split_top(prelude, b',')
            .into_iter()
            .try_for_each(|selector| self.add(selector.trim(), &given))
    }

    fn add(&mut self, text: &str, given: &[Given]) -> Option<()> {
        let part = [":after", ":before", ":first-letter", ":first-line"];
        if text.contains("::") || part.iter().any(|part| text.ends_with(part)) {
            return given
                .iter()
                .all(|given| match given.property {
                    "content" => matches!(given.value.as_str(), "\"\"" | "''" | "none" | "normal"),
                    "display" => matches!(given.value.as_str(), "block" | "none" | "table"),
                    "box-sizing" => true,
                    _ => false,
                })
                .then_some(());
        }
        if text.contains('\\') {
            return None;
        }
        let plain = without_states(text);
        let selector = Selector::parse(&plain).ok()?;
        let same = plain == text;
        self.by_key
            .entry(key_of(&plain))
            .or_default()
            .push(self.rules.len());
        self.rules.push(Rule {
            selector,
            given: given
                .iter()
                .cloned()
                .map(|given| Given {
                    always: given.always && same,
                    ..given
                })
                .collect(),
        });
        Some(())
    }

    pub(crate) fn given(&self, element: &ElementRef<'_>) -> Vec<Given> {
        let value = element.value();
        let id = value.id().map(|id| Key::Id(id.to_owned()));
        let classes = value.classes().map(|class| Key::Class(class.to_owned()));
        id.into_iter()
            .chain(classes)
            .chain([Key::Tag(value.name().to_owned()), Key::Anywhere])
            .filter_map(|key| self.by_key.get(&key))
            .flatten()
            .filter_map(|at| self.rules.get(*at))
            .filter(|rule| rule.selector.matches(element))
            .flat_map(|rule| rule.given.iter().cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Applies, HARMLESS, MEASURED, Plain, applies, is_harmless};

    #[test]
    fn a_query_applies_to_every_phone_to_some_or_from_a_width() {
        let kind = |query: &str| match applies(query) {
            Applies::Always => "always",
            Applies::Maybe => "maybe",
            Applies::From(_) => "from",
            Applies::Never => "never",
        };
        for (query, expected) in [
            ("screen", "always"),
            (" only screen and (max-width: 600px)", "always"),
            ("(min-width:20em)", "always"),
            ("(max-width:400px)", "maybe"),
            ("(min-width:400px)", "maybe"),
            ("(min-width:48em)", "from"),
            ("not all and (min-width:600px)", "maybe"),
            ("(width >= 600px)", "maybe"),
            ("(prefers-color-scheme:dark)", "maybe"),
            ("print", "never"),
        ] {
            assert_eq!(kind(query), expected, "{query}");
        }
    }

    #[test]
    fn a_property_is_either_harmless_or_measured() {
        assert!(!MEASURED.iter().any(|name| HARMLESS.contains(name)));
        assert!(is_harmless("position", "static !important"));
        assert!(!is_harmless("position", "absolute"));
        assert!(!is_harmless("list-style", "inside url(a.png)"));
    }

    #[test]
    fn a_sheet_that_is_not_plain_is_not_read() {
        for (css, plain) in [
            ("a{ color:red }", true),
            ("@charset \"utf-8\";a{ color:red }", true),
            ("a{ color:red", false),
            ("a{b{ color:red }}", false),
            ("@layer x{a{ color:red }}", false),
            ("@namespace x;", false),
            (":lang(en) p{ width:9px }", false),
            (".\\31 0{ width:9px }", false),
            ("p::after{ content:'x' }", false),
            ("p::after{ content:'' }", true),
        ] {
            assert_eq!(Plain::read(css).is_some(), plain, "{css}");
        }
    }
}
