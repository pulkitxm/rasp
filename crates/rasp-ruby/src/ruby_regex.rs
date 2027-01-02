use std::cell::Cell;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use fancy_regex::{Regex, RegexBuilder};
use rustc_hash::FxHashMap;

const SIZE_LIMIT: usize = 256 << 20;

#[derive(Clone, Debug)]
pub struct Regexp(Arc<Regex>);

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
    RegexBuilder::new(&out)
        .delegate_size_limit(SIZE_LIMIT)
        .build()
        .map_err(|error| error.to_string())
}

#[derive(Clone, Copy)]
struct Mode {
    extended: bool,
    ascii: bool,
}

fn options(rest: &str) -> Option<(&str, bool)> {
    let end = rest.find([':', ')'])?;
    let names = &rest[..end];
    let known = names.chars().all(|c| "mixadu-".contains(c));
    (known && !names.is_empty()).then(|| (names, rest[end..].starts_with(')')))
}

fn applied(names: &str, mode: Mode) -> (String, Mode) {
    let (on, off) = names.split_once('-').unwrap_or((names, ""));
    let kept = |names: &str| -> String {
        let names = names.chars().filter(|c| "mix".contains(*c));
        names.map(|c| if c == 'm' { 's' } else { c }).collect()
    };
    let (set, unset) = (kept(on), kept(off));
    let ascii = on.chars().rfind(|c| "adu".contains(*c));
    let mode = Mode {
        extended: (mode.extended || on.contains('x')) && !off.contains('x'),
        ascii: ascii.map_or(mode.ascii, |c| c == 'a'),
    };
    let dash = if unset.is_empty() { "" } else { "-" };
    (format!("{set}{dash}{unset}"), mode)
}

fn property(rest: &str, is_outside: bool) -> Option<(String, usize)> {
    let inner = rest.strip_prefix('{')?;
    let end = inner.find('}')?;
    let name = &inner[..end];
    let (negated, name) = name
        .strip_prefix('^')
        .map_or((false, name), |name| (true, name));
    let is_outside = is_outside != negated;
    let text = match (property_class(name), is_outside) {
        (Some(class), true) => format!("[^{class}]"),
        (Some(class), false) => format!("[{class}]"),
        (None, true) => format!("\\P{{{name}}}"),
        (None, false) => format!("\\p{{{name}}}"),
    };
    Some((text, end + 2))
}

fn property_class(name: &str) -> Option<&'static str> {
    let plain: String = name
        .chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect();
    Some(match plain.as_str() {
        "alnum" => class("alnum", false),
        "blank" => class("blank", false),
        "graph" => class("graph", false),
        "print" => class("print", false),
        "word" => class("word", false),
        "xdigit" => class("xdigit", false),
        "xposixpunct" => class("punct", false),
        _ => return None,
    })
}

fn translate(text: &str, extended: bool, out: &mut String) {
    let mut chars = text.chars().peekable();
    let mut depth = 0_usize;
    let mut mode = Mode {
        extended,
        ascii: false,
    };
    let mut outer = Vec::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(next) = chars.next() else {
                    out.push('\\');
                    return;
                };
                if matches!(next, 'p' | 'P') {
                    let rest: String = chars.clone().take(64).collect();
                    if let Some((class, length)) = property(&rest, next == 'P') {
                        out.push_str(&class);
                        for _ in 0..length {
                            _ = chars.next();
                        }
                        continue;
                    }
                }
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
                    ('X', false) => out.push_str("(?>\\r\\n|\\P{M}\\p{M}*|\\p{M}+)"),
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
                    posix(&name, mode.ascii, out);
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
            ' ' if depth > 0 && mode.extended => out.push_str("\\x20"),
            '#' if depth > 0 && mode.extended => out.push_str("\\#"),
            '&' if depth > 0 => {
                out.push('&');
            }
            '(' if depth == 0 => {
                out.push('(');
                let rest: String = chars.clone().take(12).collect();
                let found = rest.strip_prefix('?').and_then(options);
                let Some((names, for_the_rest)) = found else {
                    outer.push(mode);
                    continue;
                };
                let (names, inner) = applied(names, mode);
                if for_the_rest {
                    if names.is_empty() {
                        out.push_str("?:");
                    }
                } else {
                    outer.push(mode);
                }
                mode = inner;
                if !names.is_empty() {
                    out.push('?');
                    out.push_str(&names);
                }
                let skipped = rest.find([':', ')']).unwrap_or(0);
                for _ in 0..skipped {
                    _ = chars.next();
                }
                if for_the_rest {
                    _ = chars.next();
                    out.push(')');
                } else if names.is_empty() {
                    out.push('?');
                }
            }
            ')' if depth == 0 => {
                out.push(')');
                mode = outer.pop().unwrap_or(mode);
            }
            _ => out.push(c),
        }
    }
}

fn class(name: &str, ascii: bool) -> &'static str {
    match (name, ascii) {
        ("alpha", false) => "\\p{Alphabetic}",
        ("alpha", true) => "a-zA-Z",
        ("digit", false) => "\\p{Nd}",
        ("digit", true) => "0-9",
        ("alnum", false) => "\\p{Alphabetic}\\p{Nd}",
        ("alnum", true) => "a-zA-Z0-9",
        ("upper", false) => "\\p{Uppercase}",
        ("upper", true) => "A-Z",
        ("lower", false) => "\\p{Lowercase}",
        ("lower", true) => "a-z",
        ("space", false) => "\\p{White_Space}",
        ("space", true) => "\\x20\\t\\r\\n\\x0b\\x0c",
        ("blank", false) => "\\p{Zs}\\t",
        ("blank", true) => "\\x20\\t",
        ("punct", false) => "\\p{P}$+<=>\\^`|\\x7e",
        ("punct", true) => "\\x21-/:-@\\[-`{-\\x7e",
        ("word", false) => "\\p{Alphabetic}\\p{M}\\p{Nd}\\p{Pc}",
        ("word", true) => "a-zA-Z0-9_",
        ("cntrl", false) => "\\p{Cc}",
        ("cntrl", true) => "\\x00-\\x1f\\x7f",
        ("xdigit", _) => "0-9a-fA-F",
        ("graph", false) => "\\p{L}\\p{M}\\p{N}\\p{P}\\p{S}\\p{Cf}\\p{Co}",
        ("print", false) => "\\p{L}\\p{M}\\p{N}\\p{P}\\p{S}\\p{Cf}\\p{Co}\\p{Zs}",
        ("print", true) => "\\x20-\\x7e",
        _ => "\\x21-\\x7e",
    }
}

fn posix(name: &str, ascii: bool, out: &mut String) {
    let (negated, name) = name
        .strip_prefix(":^")
        .map_or((false, name.trim_start_matches(':')), |rest| (true, rest));
    let class = class(name.trim_end_matches(':'), ascii);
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
        type Compiled = FxHashMap<(String, String), Result<Regexp, String>>;
        static COMPILED: LazyLock<Mutex<Compiled>> = LazyLock::new(Mutex::default);
        COMPILED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry((text.to_owned(), flags.to_owned()))
            .or_insert_with(|| build(text, flags).map(|regex| Self(Arc::new(regex))))
            .clone()
    }

    #[must_use]
    pub fn literal(text: &str) -> Self {
        Self::new(&fancy_regex::escape(text), "")
    }

    #[must_use]
    pub fn new(text: &str, flags: &str) -> Self {
        let regex = build(text, flags).unwrap_or_else(|error| panic!("{text}: {error}"));
        Self(Arc::new(regex))
    }

    #[must_use]
    pub fn shared(text: &str, flags: &str) -> Self {
        Self::compile(text, flags).unwrap_or_else(|error| panic!("{text}: {error}"))
    }

    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        answer(self.0.is_match(text)).unwrap_or(false)
    }

    #[must_use]
    pub fn find<'t>(&self, text: &'t str) -> Option<fancy_regex::Match<'t>> {
        answer(self.0.find(text)).flatten()
    }

    #[must_use]
    pub fn captures<'t>(&self, text: &'t str) -> Option<fancy_regex::Captures<'t, str>> {
        answer(self.0.captures(text)).flatten()
    }

    pub fn find_iter<'t>(&self, text: &'t str) -> impl Iterator<Item = fancy_regex::Match<'t>> {
        self.0.find_iter(text).filter_map(answer)
    }

    pub fn captures_iter<'t>(
        &self,
        text: &'t str,
    ) -> impl Iterator<Item = fancy_regex::Captures<'t, str>> {
        self.0.captures_iter(text).filter_map(answer)
    }

    #[must_use]
    pub fn replace_all(
        &self,
        text: &str,
        with: impl Fn(&fancy_regex::Captures<'_, str>) -> String,
    ) -> String {
        let replace = |captures: &fancy_regex::Captures<'_, str>| with(captures);
        answer(self.0.try_replacen(text, 0, replace))
            .map_or_else(|| text.to_owned(), std::borrow::Cow::into_owned)
    }
}

thread_local! {
    static GAVE_UP: Cell<bool> = const { Cell::new(false) };
}

pub fn note_given_up() {
    GAVE_UP.set(true);
}

fn answer<T>(result: Result<T, fancy_regex::Error>) -> Option<T> {
    if result.is_err() {
        note_given_up();
    }
    result.ok()
}

#[must_use]
pub fn take_given_up() -> bool {
    GAVE_UP.replace(false)
}

#[macro_export]
macro_rules! regexes {
    ($($name:ident = $text:expr $(, $flags:expr)?;)*) => {
        $(static $name: std::sync::LazyLock<$crate::ruby_regex::Regexp> =
            std::sync::LazyLock::new(|| $crate::ruby_regex::Regexp::new($text, concat!($($flags)?)));)*
    };
}

#[cfg(test)]
mod tests {
    use super::Regexp;

    fn matches(pattern: &str, text: &str) -> bool {
        Regexp::compile(pattern, "").unwrap().is_match(text)
    }

    #[test]
    fn classes_hold_the_characters_that_ruby_puts_there() {
        for line in include_str!("ruby_regex_classes.txt").lines() {
            let mut parts = line.split('\t');
            let pattern = parts.next().unwrap();
            let regexp = Regexp::compile(pattern, "").unwrap();
            let (mut count, mut hash) = (0_u32, 0_u32);
            for code in (0..0x300).chain(0x370..0x800).chain(0x2000..0x2100) {
                let text = char::from_u32(code).unwrap().to_string();
                if regexp.is_match(&text) {
                    count += 1;
                    hash = hash.wrapping_mul(31).wrapping_add(code);
                }
            }
            assert_eq!(line, format!("{pattern}\t{count}\t{hash}"));
        }
    }

    #[test]
    fn patterns_that_ruby_accepts_compile() {
        let long = "e\u{301}".repeat(500);
        assert!(matches(r"\A\p{^Alpha}{300}\z", &"1".repeat(300)));
        assert!(matches(r"(?a)x{100}", &"x".repeat(100)));
        assert!(matches(r"\A\X{500}\z", &long));
        assert!(!matches(r"\A\X{501}\z", &long));
        assert!(matches(r"\A\p{L}{400}\z", &"é".repeat(400)));
        assert!(matches(r"\A[[:word:]]{1,1000}\z", &"é".repeat(1000)));
        assert!(matches(r"\A(?u:\w)[[:alpha:]]\z", "aé"));
        assert!(!matches(r"\A(?a:[[:alpha:]])\z", "é"));
        assert!(matches(r"\A(?a:x)[[:alpha:]]\z", "xé"));
        assert!(matches(r"(?i-mx:AB)c", "abc"));
        assert!(!matches(r"(?i:AB)C", "abc"));
        assert!(matches(r"a(?m).b", "a\nb"));
        assert!(!matches(r"a.b(?m)", "a\nb"));
        assert!(matches(r"(?x) a [ ] b (?-x) c", "a b c"));
        assert!(Regexp::compile("(", "").is_err());
        assert!(Regexp::compile(r"\p{Nonsense}", "").is_err());
    }
}
