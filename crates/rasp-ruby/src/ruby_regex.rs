use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use fancy_regex::Regex;

#[derive(Clone, Debug)]
pub struct Regexp(Regex);

fn build(text: &str, flags: &str) -> Result<Regex, String> {
    let mut out = String::from("(?m");
    if flags.contains('i') {
        out.push('i');
    }
    if flags.contains('m') {
        out.push('s');
    }
    if flags.contains('x') {
        out.push('x');
    }
    out.push(')');
    translate(text, flags.contains('x'), &mut out);
    Regex::new(&out).map_err(|error| error.to_string())
}

fn translate(text: &str, extended: bool, out: &mut String) {
    let mut chars = text.chars().peekable();
    let mut depth = 0_usize;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(next) = chars.next() else {
                    out.push('\\');
                    return;
                };
                match (next, depth > 0) {
                    ('w', false) => out.push_str("[A-Za-z0-9_]"),
                    ('w', true) => out.push_str("A-Za-z0-9_"),
                    ('W', _) => out.push_str("[^A-Za-z0-9_]"),
                    ('d', false) => out.push_str("[0-9]"),
                    ('d', true) => out.push_str("0-9"),
                    ('D', _) => out.push_str("[^0-9]"),
                    ('s', false) => out.push_str("[ \\t\\r\\n\\x0b\\x0c]"),
                    ('s', true) => out.push_str("\\x20\\t\\r\\n\\x0b\\x0c"),
                    ('S', _) => out.push_str("[^ \\t\\r\\n\\x0b\\x0c]"),
                    ('h', false) => out.push_str("[0-9a-fA-F]"),
                    ('h', true) => out.push_str("0-9a-fA-F"),
                    ('H', _) => out.push_str("[^0-9a-fA-F]"),
                    ('R', false) => out.push_str("(?:\\r\\n|[\\n\\x0b\\x0c\\r])"),
                    ('Z', _) => out.push_str("(?=\\n?\\z)"),
                    ('b', true) => out.push_str("\\x08"),
                    ('e', _) => out.push_str("\\x1b"),
                    (other, _) if other.is_ascii_alphanumeric() => {
                        out.push('\\');
                        out.push(other);
                    }
                    (other, _) if other.is_ascii() && !other.is_ascii_control() => {
                        out.push('\\');
                        out.push(other);
                    }
                    (other, _) => out.push(other),
                }
            }
            '[' => {
                if depth > 0 && chars.peek() == Some(&':') {
                    let name: String =
                        std::iter::from_fn(|| chars.next_if(|&c| c != ']')).collect();
                    _ = chars.next();
                    posix(&name, out);
                } else {
                    depth += 1;
                    out.push('[');
                    if chars.next_if_eq(&'^').is_some() {
                        out.push('^');
                    }
                    if chars.next_if_eq(&']').is_some() {
                        out.push_str("\\]");
                    }
                }
            }
            ']' if depth > 0 => {
                depth -= 1;
                out.push(']');
            }
            ' ' if depth > 0 && extended => out.push_str("\\x20"),
            '#' if depth > 0 && extended => out.push_str("\\#"),
            '&' if depth > 0 => {
                out.push('&');
            }
            '(' if depth == 0 && chars.peek() == Some(&'?') => {
                out.push('(');
                let rest: String = chars.clone().take(12).collect();
                let options = rest[1..]
                    .find([':', ')'])
                    .map(|end| &rest[1..=end])
                    .filter(|o| o.chars().all(|c| "mix-".contains(c)) && o.contains('m'));
                if let Some(options) = options {
                    out.push('?');
                    out.push_str(&options.replace('m', "s"));
                    for _ in 0..=options.len() {
                        _ = chars.next();
                    }
                }
            }
            _ => out.push(c),
        }
    }
}

fn posix(name: &str, out: &mut String) {
    let (negated, name) = name
        .strip_prefix(":^")
        .map_or((false, name.trim_start_matches(':')), |rest| (true, rest));
    let class = match name.trim_end_matches(':') {
        "alpha" => "\\p{Alphabetic}",
        "digit" => "\\p{Nd}",
        "alnum" => "\\p{Alphabetic}\\p{Nd}",
        "upper" => "\\p{Uppercase}",
        "lower" => "\\p{Lowercase}",
        "space" => "\\p{White_Space}",
        "blank" => "\\p{Zs}\\t",
        "punct" => "\\p{P}\\p{S}",
        "word" => "\\p{Alphabetic}\\p{M}\\p{Nd}\\p{Pc}",
        "cntrl" => "\\p{Cc}",
        "xdigit" => "0-9a-fA-F",
        _ => "\\x21-\\x7e",
    };
    if negated {
        out.push_str("[^");
        out.push_str(class);
        out.push(']');
    } else {
        out.push_str(class);
    }
}

impl Regexp {
    pub fn compile(text: &str, flags: &str) -> Result<Self, String> {
        type Compiled = HashMap<(String, String), Result<Regexp, String>>;
        static COMPILED: LazyLock<Mutex<Compiled>> = LazyLock::new(Mutex::default);
        COMPILED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry((text.to_owned(), flags.to_owned()))
            .or_insert_with(|| build(text, flags).map(Self))
            .clone()
    }

    #[must_use]
    pub fn literal(text: &str) -> Self {
        Self::new(&fancy_regex::escape(text), "")
    }

    #[must_use]
    pub fn new(text: &str, flags: &str) -> Self {
        Self(build(text, flags).unwrap_or_else(|error| panic!("{text}: {error}")))
    }

    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        self.0.is_match(text).unwrap_or(false)
    }

    #[must_use]
    pub fn find<'t>(&self, text: &'t str) -> Option<fancy_regex::Match<'t>> {
        self.0.find(text).ok().flatten()
    }

    #[must_use]
    pub fn captures<'t>(&self, text: &'t str) -> Option<fancy_regex::Captures<'t, str>> {
        self.0.captures(text).ok().flatten()
    }

    pub fn find_iter<'t>(&self, text: &'t str) -> impl Iterator<Item = fancy_regex::Match<'t>> {
        self.0.find_iter(text).filter_map(Result::ok)
    }

    pub fn captures_iter<'t>(
        &self,
        text: &'t str,
    ) -> impl Iterator<Item = fancy_regex::Captures<'t, str>> {
        self.0.captures_iter(text).filter_map(Result::ok)
    }

    #[must_use]
    pub fn replace_all(
        &self,
        text: &str,
        with: impl Fn(&fancy_regex::Captures<'_, str>) -> String,
    ) -> String {
        self.0
            .replace_all(text, |captures: &fancy_regex::Captures<'_, str>| {
                with(captures)
            })
            .into_owned()
    }
}

#[macro_export]
macro_rules! regexes {
    ($($name:ident = $text:expr $(, $flags:expr)?;)*) => {
        $(static $name: std::sync::LazyLock<$crate::ruby_regex::Regexp> =
            std::sync::LazyLock::new(|| $crate::ruby_regex::Regexp::new($text, concat!($($flags)?)));)*
    };
}
