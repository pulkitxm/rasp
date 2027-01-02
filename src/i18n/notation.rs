use std::sync::LazyLock;

use regex::Regex;

use super::message::pattern;

pub(crate) const OPEN: char = '\u{0}';
pub(crate) const CLOSE: char = '\u{1}';

static DOUBLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\{\{\s*[\w.$-]+\s*\}\}"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notation {
    Single,
    Double,
}

impl Notation {
    pub(crate) fn of<'t>(
        framework: Option<&str>,
        texts: impl IntoIterator<Item = &'t String>,
    ) -> Self {
        let is_double = match framework {
            Some("i18next") => true,
            None => texts.into_iter().any(|text| DOUBLE.is_match(text)),
            Some(_) => false,
        };
        if is_double {
            Self::Double
        } else {
            Self::Single
        }
    }

    pub(crate) fn spelled(self, marked: &str) -> String {
        let (open, close) = match self {
            Self::Single => ("{", "}"),
            Self::Double => ("{{", "}}"),
        };
        marked.replace(OPEN, open).replace(CLOSE, close)
    }
}
