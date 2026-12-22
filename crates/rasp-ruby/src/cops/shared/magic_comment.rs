use std::sync::LazyLock;

use crate::ruby_regex::Regexp;
use crate::source::RubyStr;
use crate::util::split;

const TOKEN: &str = r"([[:alnum:]\-_]+)";

crate::regexes! {
    EMACS = r"-\*-(.+)-\*-";
    VIM = r"#\s*vim:\s*(.+)";
}

static SIMPLE_ENCODING: LazyLock<Regexp> = LazyLock::new(|| {
    let frozen = r"(?:frozen_string_literal:\s*(?:true|false))?";
    Regexp::new(
        &format!(r"\A\s*\#\s*{frozen}\s*(?:en)?coding: {TOKEN}"),
        "i",
    )
});
static VIM_ENCODING: LazyLock<Regexp> =
    LazyLock::new(|| Regexp::new(&format!(r"\Afileencoding\s*=\s*{TOKEN}\z"), ""));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    Encoding,
    FrozenStringLiteral,
    RbsInline,
    WarnIndent,
    ShareableConstantValue,
    Typed,
}

const KEYWORDS: [&str; 6] = [
    "(?:en)?coding",
    "frozen[_-]string[_-]literal",
    "rbs_inline",
    "warn[_-]indent",
    "shareable[_-]constant[_-]value",
    "typed",
];

struct Patterns {
    editor: Regexp,
    editor_start: Regexp,
    simple: Regexp,
    simple_start: Regexp,
}

static PATTERNS: LazyLock<[Patterns; 6]> = LazyLock::new(|| {
    KEYWORDS.map(|keyword| Patterns {
        editor: Regexp::new(&format!(r"\A{keyword}\s*:\s*{TOKEN}\z"), ""),
        editor_start: Regexp::new(&format!(r"\A{keyword}"), ""),
        simple: Regexp::new(&format!(r"\A\s*#\s*{keyword}:\s*{TOKEN}\s*\z"), "i"),
        simple_start: Regexp::new(&format!(r"\A#\s*{keyword}"), "i"),
    })
});

impl Keyword {
    fn patterns(self) -> &'static Patterns {
        &PATTERNS[self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Emacs,
    Vim,
    Simple,
}

#[derive(Clone, Debug)]
pub struct MagicComment<'t> {
    text: &'t str,
    format: Format,
    tokens: Vec<&'t str>,
}

fn capture<'t>(pattern: &Regexp, text: &'t str) -> Option<&'t str> {
    Some(pattern.captures(text)?.get(1)?.as_str())
}

impl<'t> MagicComment<'t> {
    #[must_use]
    pub fn parse(text: &'t str) -> Self {
        let (format, separator, list) = if let Some(list) = capture(&EMACS, text) {
            (Format::Emacs, ";", list)
        } else if let Some(list) = capture(&VIM, text) {
            (Format::Vim, ", ", list)
        } else {
            (Format::Simple, " ", "")
        };
        let tokens = split(list, separator)
            .into_iter()
            .map(RubyStr::strip_ws)
            .collect();
        Self {
            text,
            format,
            tokens,
        }
    }

    fn token(&self, pattern: &Regexp) -> Option<String> {
        self.tokens
            .iter()
            .find_map(|token| capture(pattern, token))
            .map(str::to_lowercase)
    }

    #[must_use]
    pub fn value(&self, keyword: Keyword) -> Option<String> {
        match (self.format, keyword) {
            (Format::Simple, Keyword::Encoding) => {
                capture(&SIMPLE_ENCODING, self.text).map(str::to_owned)
            }
            (Format::Simple, _) => {
                capture(&keyword.patterns().simple, self.text).map(str::to_owned)
            }
            (Format::Vim, Keyword::Encoding) if self.tokens.len() > 1 => self.token(&VIM_ENCODING),
            (Format::Vim, _) | (Format::Emacs, Keyword::RbsInline | Keyword::Typed) => None,
            (Format::Emacs, _) => self.token(&keyword.patterns().editor),
        }
    }

    #[must_use]
    pub fn is_specified(&self, keyword: Keyword) -> bool {
        self.value(keyword)
            .is_some_and(|value| keyword != Keyword::RbsInline || is_rbs_inline_value(&value))
    }

    #[must_use]
    pub fn frozen_string_literal(&self) -> Option<bool> {
        let value = self.value(Keyword::FrozenStringLiteral)?;
        match value.to_lowercase().as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_any(&self) -> bool {
        [
            Keyword::FrozenStringLiteral,
            Keyword::Encoding,
            Keyword::RbsInline,
            Keyword::WarnIndent,
            Keyword::ShareableConstantValue,
            Keyword::Typed,
        ]
        .into_iter()
        .any(|keyword| self.is_specified(keyword))
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.text.starts_with('#') && self.is_any()
    }

    #[must_use]
    pub fn without(&self, keyword: Keyword) -> String {
        if self.format == Format::Simple {
            return if keyword.patterns().simple_start.is_match(self.text) {
                String::new()
            } else {
                self.text.to_owned()
            };
        }
        let is_vim = self.format == Format::Vim;
        let is_keyword = |token: &&&str| {
            if is_vim && keyword == Keyword::Encoding {
                token.starts_with("fileencoding")
            } else {
                keyword.patterns().editor_start.is_match(token)
            }
        };
        let remaining: Vec<_> = self
            .tokens
            .iter()
            .filter(|token| !is_keyword(token))
            .copied()
            .collect();
        if remaining.is_empty() {
            String::new()
        } else if is_vim {
            format!("# vim: {}", remaining.join(", "))
        } else {
            format!("# -*- {} -*-", remaining.join(";"))
        }
    }

    #[must_use]
    pub fn new_frozen_string_literal(&self, value: bool) -> String {
        if self.format == Format::Emacs {
            format!("# -*- frozen_string_literal: {value} -*-")
        } else {
            format!("# frozen_string_literal: {value}")
        }
    }
}

fn is_rbs_inline_value(value: &str) -> bool {
    matches!(value, "enabled" | "disabled")
}

#[must_use]
pub fn is_magic_comment(text: &str) -> bool {
    MagicComment::parse(text).is_any()
}

#[must_use]
pub fn is_encoding_comment(text: &str) -> bool {
    MagicComment::parse(text).is_specified(Keyword::Encoding)
}
