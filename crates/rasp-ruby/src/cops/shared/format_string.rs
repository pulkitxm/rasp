use std::sync::LazyLock;

use crate::ruby_regex::Regexp;
use crate::source::RubyStr;

static SEQUENCE: LazyLock<Regexp> = LazyLock::new(|| {
    let flag = |name: &str| format!(r"(?<{name}>(?:[ #0+-]|\d+\$)*)");
    let number = r"\d+|\*(?:\d+\$)?|\#\{.*?\}";
    let width = |index: u8| format!("(?<width{index}>{number})?");
    let precision = |index: u8| format!(r"(?:\.(?<precision{index}>(?:{number})?))?");
    let name = |index: u8| format!(r"<(?<name{index}>\w+)>");
    let annotated = [
        format!("{}{}(?:{})?", width(1), precision(1), name(1)),
        format!("{}{}{}", width(2), name(2), precision(2)),
        format!("{}{}{}{}", name(3), flag("more"), width(3), precision(3)),
    ]
    .join("|");
    let template = format!(r"{}{}(?<!\#)\{{(?<name4>\w+)\}}", width(4), precision(4));
    Regexp::new(
        &format!(
            r"%(?<percent>%)|%{}(?:(?:{annotated})(?<type>[bBdiouxXeEfgGaAcps])|{template})",
            flag("flags")
        ),
        "",
    )
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenStyle {
    Annotated,
    Template,
    Unannotated,
}

impl TokenStyle {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Annotated => "annotated",
            Self::Template => "template",
            Self::Unannotated => "unannotated",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FormatSequence<'t> {
    pub source: &'t str,
    pub begin: usize,
    pub end: usize,
    pub flags: String,
    pub width: Option<&'t str>,
    pub precision: Option<&'t str>,
    pub name: Option<&'t str>,
    pub kind: Option<&'t str>,
}

impl<'t> FormatSequence<'t> {
    fn new(text: &'t str, found: &fancy_regex::Captures<'t, str>) -> Option<Self> {
        let whole = found.get(0)?;
        let group = |name: &str| found.name(name).map(|m| m.as_str());
        let last = |names: [&str; 4]| names.into_iter().rev().find_map(group);
        let begin = text[..whole.start()].char_len();
        Some(Self {
            source: whole.as_str(),
            begin,
            end: begin + whole.as_str().char_len(),
            flags: ["flags", "more"]
                .map(|name| group(name).unwrap_or_default())
                .concat(),
            width: last(["width1", "width2", "width3", "width4"]),
            precision: last(["precision1", "precision2", "precision3", "precision4"]),
            name: last(["name1", "name2", "name3", "name4"]),
            kind: group("type").or_else(|| group("percent")),
        })
    }

    #[must_use]
    pub fn is_percent(&self) -> bool {
        self.kind == Some("%")
    }

    #[must_use]
    pub fn style(&self) -> TokenStyle {
        if self.name.is_some() && self.source.contains('<') {
            TokenStyle::Annotated
        } else if self.name.is_some() && self.source.contains('{') {
            TokenStyle::Template
        } else {
            TokenStyle::Unannotated
        }
    }
}

#[must_use]
pub fn format_sequences(text: &str) -> Vec<FormatSequence<'_>> {
    SEQUENCE
        .captures_iter(text)
        .filter_map(|found| FormatSequence::new(text, &found))
        .collect()
}
