use regex::{Regex, RegexBuilder};

use std::fmt::Write as _;

pub(crate) const ROOM: usize = 256 << 20;
const FIRST_SIZE: usize = 1 << 10;
const NEST_LIMIT: u32 = 2500;
const MAX_OPEN: usize = 2000;
const MAX_GROUPS: usize = 1000;
const DEEP: usize = 100;
const STACK: usize = 64 << 20;
const EMPTY_CLASS: &str = "[^\\x{0}-\\x{10ffff}]";
const ANY_CLASS: &str = "[\\x{0}-\\x{10ffff}]";
const PROPERTIES: &str = include_str!("data/regexp_properties.txt");
const MAX_REPEAT: u32 = 1000;
const POSIX_CLASSES: [&str; 14] = [
    "alnum", "alpha", "ascii", "blank", "cntrl", "digit", "graph", "lower", "print", "punct",
    "space", "upper", "word", "xdigit",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operand {
    Missing,
    Ready,
    Repeated,
}

struct Translator<'a> {
    rest: &'a str,
    fault: Option<String>,
    operand: Operand,
    weight: u32,
    heaviest: u32,
    outer: Vec<u32>,
    out: String,
    flags: std::ops::Range<usize>,
    item: usize,
    open: Vec<(usize, bool)>,
}

const fn perl_class(c: char) -> Option<&'static str> {
    Some(match c {
        'd' => "[0-9]",
        'D' => "[^0-9]",
        'w' => "[0-9A-Za-z_]",
        'W' => "[^0-9A-Za-z_]",
        's' => "[\\t\\n\\f\\r ]",
        'S' => "[^\\t\\n\\f\\r ]",
        _ => return None,
    })
}

const fn control(c: char) -> Option<char> {
    Some(match c {
        'a' => '\u{7}',
        'f' => '\u{c}',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'v' => '\u{b}',
        _ => return None,
    })
}

struct Repeat {
    length: usize,
    weight: u32,
    valid: bool,
}

fn repeat_count(digits: &str) -> Option<u32> {
    let valid = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'));
    valid.then(|| digits.parse().unwrap_or(u32::MAX))
}

fn counted_repeat(rest: &str) -> Option<Repeat> {
    let inside = rest.strip_prefix('{')?;
    let rest = inside.trim_start_matches(|c: char| c.is_ascii_digit() || c == ',');
    let body = inside
        .strip_suffix(rest)
        .filter(|_| rest.starts_with('}'))?;
    let (least, most) = body.split_once(',').unwrap_or((body, body));
    let least = repeat_count(least)?;
    let most_is_open = most.is_empty();
    let most = if most_is_open {
        least
    } else {
        repeat_count(most)?
    };
    let valid = least <= most && most <= MAX_REPEAT;
    Some(Repeat {
        length: body.len() + 2,
        weight: if most_is_open && least == 0 { 1 } else { most },
        valid,
    })
}

fn flags(text: &str) -> Option<String> {
    let (on, off) = text
        .split_once('-')
        .map_or((text, None), |(on, off)| (on, Some(off)));
    let known = |flags: &str| flags.chars().all(|c| "imsU".contains(c));
    if !known(on) || off.is_some_and(|off| off.is_empty() || !known(off)) {
        return None;
    }
    let off = off.unwrap_or_default();
    let has = |flags: &str| -> String { "imsU".chars().filter(|c| flags.contains(*c)).collect() };
    let on: String = has(on).chars().filter(|c| !off.contains(*c)).collect();
    let off = has(off);
    Some(if off.is_empty() {
        on
    } else {
        format!("{on}-{off}")
    })
}

impl<'a> Translator<'a> {
    fn refuse(&mut self, reason: &str, text: &str) {
        let fault = || format!("error parsing regexp: {reason}: `{text}`");
        let _ = self.fault.get_or_insert_with(fault);
    }

    fn literal(&mut self, c: char) {
        if c.is_ascii_alphanumeric() || c == '_' {
            self.out.push(c);
        } else {
            let written = write!(self.out, "\\x{{{:x}}}", u32::from(c));
            debug_assert!(written.is_ok(), "writing to a string cannot fail");
        }
    }

    fn code(&mut self, code: u32, surrogate: &str) {
        match char::from_u32(code) {
            Some(c) => self.literal(c),
            None => self.out.push_str(surrogate),
        }
    }

    fn take(&mut self, length: usize) -> &'a str {
        let (taken, rest) = self
            .rest
            .split_at_checked(length)
            .unwrap_or((self.rest, ""));
        self.rest = rest;
        taken
    }

    fn next(&mut self) -> Option<char> {
        self.take(self.rest.chars().next()?.len_utf8())
            .chars()
            .next()
    }

    fn unicode_class(&mut self, kind: char) {
        let whole = self.rest;
        let name = if self.rest.starts_with('{') {
            let length = self.rest.find('}').map_or(self.rest.len(), |end| end + 1);
            self.take(length).trim_matches(['{', '}'])
        } else {
            let length = self.rest.chars().next().map_or(0, char::len_utf8);
            self.take(length)
        };
        let (name, negated) = name
            .strip_prefix('^')
            .map_or((name, kind == 'P'), |name| (name, kind == 'p'));
        let known: String = name
            .chars()
            .filter(|c| !matches!(c, '_' | '-' | ' '))
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let is_open = whole.starts_with('{') && !whole.contains('}');
        if is_open || !PROPERTIES.lines().any(|property| property == known) {
            self.refuse("invalid character class range", whole);
        }
        if matches!(known.as_str(), "cs" | "surrogate") {
            self.out
                .push_str(if negated { ANY_CLASS } else { EMPTY_CLASS });
            return;
        }
        self.out.push_str(if negated { "\\P{" } else { "\\p{" });
        self.out.push_str(&known);
        self.out.push('}');
    }

    fn escaped_char(&mut self, c: char) -> Option<u32> {
        if let Some(control) = control(c) {
            return Some(control.into());
        }
        let (radix, digits) = match c {
            'x' if self.rest.starts_with('{') => {
                let length = self.rest.find('}')? + 1;
                (16, self.take(length).trim_matches(['{', '}']).to_owned())
            }
            'x' => (
                16,
                Some(self.take(2))
                    .filter(|digits| digits.len() == 2)?
                    .to_owned(),
            ),
            '0'..='7' => {
                let more = self
                    .rest
                    .bytes()
                    .take(2)
                    .take_while(|b| matches!(b, b'0'..=b'7'))
                    .count();
                if c != '0' && more == 0 {
                    return None;
                }
                (8, format!("{c}{}", self.take(more)))
            }
            c => return (c.is_ascii() && !c.is_ascii_alphanumeric()).then_some(c.into()),
        };
        digits
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
            .then(|| u32::from_str_radix(&digits, radix).ok())?
            .filter(|code| *code <= u32::from(char::MAX))
    }

    fn unknown_escape(&mut self, c: Option<char>) {
        let text: String = std::iter::once('\\').chain(c).collect();
        self.refuse("invalid escape sequence", &text);
    }

    fn escape(&mut self) {
        let Some(c) = self.next() else {
            return self.unknown_escape(None);
        };
        match c {
            'Q' => {
                let (text, rest) = self.rest.split_once("\\E").unwrap_or((self.rest, ""));
                self.rest = rest;
                for c in text.chars() {
                    self.item = self.out.len();
                    self.next_item();
                    self.literal(c);
                }
            }
            'p' | 'P' => self.unicode_class(c),
            'A' | 'z' => self.out.extend(['\\', c]),
            'b' => self.out.push_str("(?-u:\\b)"),
            'B' => self.out.push_str("(?-u:\\B)"),
            _ => match (perl_class(c), self.escaped_char(c)) {
                (Some(class), _) => self.out.push_str(class),
                (None, Some(code)) => self.code(code, EMPTY_CLASS),
                (None, None) => self.unknown_escape(Some(c)),
            },
        }
    }

    fn open_group(&mut self, start: usize, captures: bool) {
        self.open.push((start, captures));
        if self.open.len() >= MAX_GROUPS && self.fault.is_none() && self.is_too_deep() {
            self.refuse("expression nests too deeply", "");
        }
        self.next_item();
        self.outer.push(std::mem::take(&mut self.heaviest));
        self.operand = Operand::Missing;
    }

    fn is_too_deep(&self) -> bool {
        let captures = self.open.iter().filter(|(_, captures)| *captures).count();
        self.open.len() > MAX_OPEN || captures >= MAX_GROUPS
    }

    fn next_item(&mut self) {
        self.heaviest = self.heaviest.max(self.weight);
        self.weight = 1;
        self.operand = Operand::Ready;
    }

    fn close_group(&mut self) {
        self.item = self.open.pop().unwrap_or_default().0;
        self.weight = self.weight.max(self.heaviest);
        self.heaviest = self.outer.pop().unwrap_or_default();
        self.operand = Operand::Ready;
    }

    fn group(&mut self) {
        let opened = self.out.len();
        let outer = self.operand;
        self.operand = Operand::Missing;
        self.out.push('(');
        let whole = self.rest;
        let Some(special) = self.rest.strip_prefix('?') else {
            self.out.push_str("?:");
            self.open_group(opened, true);
            return;
        };
        let name = special
            .strip_prefix("P<")
            .or_else(|| special.strip_prefix('<'));
        if let Some((name, rest)) = name.and_then(|name| name.split_once('>')) {
            self.rest = rest;
            self.out.push_str("?:");
            self.open_group(opened, true);
            let valid =
                !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
            if !valid {
                self.refuse("invalid named capture", name);
            }
            return;
        }
        let header = special
            .find([':', ')'])
            .and_then(|end| Some((flags(special.get(..end)?)?, special.get(end..)?)));
        let Some((flags, rest)) = header else {
            self.refuse("invalid or unsupported Perl syntax", whole);
            return;
        };
        self.rest = rest;
        if self.next() == Some(':') {
            self.open_group(opened, false);
            self.out.push('?');
            self.out.push_str(&flags);
            self.out.push(':');
            return;
        }
        if flags.is_empty() {
            self.out.truncate(opened);
        } else {
            self.out.push('?');
            self.out.push_str(&flags);
            self.out.push(')');
        }
        self.operand = match outer {
            Operand::Repeated => Operand::Ready,
            other => other,
        };
        self.flag_group(opened);
    }

    fn flag_group(&mut self, opened: usize) {
        if self.flags.end != opened {
            self.flags.start = opened;
        }
        let repeat = self.repeat();
        if !repeat.is_empty() {
            self.out.insert_str(self.flags.start, &format!("){repeat}"));
            self.out.insert_str(self.item, "(?:");
            self.flags.start += repeat.len() + 4;
        }
        self.flags.end = self.out.len();
    }

    fn repeat(&mut self) -> &'a str {
        let counted = counted_repeat(self.rest);
        let length = counted
            .as_ref()
            .map(|repeat| repeat.length)
            .or_else(|| self.rest.starts_with(['*', '+', '?']).then_some(1))
            .unwrap_or_default();
        if length == 0 {
            return "";
        }
        let lazy = self
            .rest
            .get(length..)
            .is_some_and(|rest| rest.starts_with('?'));
        let text = self.take(length + usize::from(lazy));
        let weight = counted.as_ref().map_or(1, |repeat| repeat.weight);
        self.weight = self.weight.saturating_mul(weight);
        match self.operand {
            _ if counted.is_some_and(|repeat| !repeat.valid) || self.weight > MAX_REPEAT => {
                self.refuse("invalid repeat count", text);
            }
            Operand::Missing => {
                self.refuse("missing argument to repetition operator", text);
            }
            Operand::Repeated => self.refuse("invalid nested repetition operator", text),
            Operand::Ready => {}
        }
        self.operand = Operand::Repeated;
        text
    }

    fn class_end(&mut self) -> Option<u32> {
        let end = match self.next() {
            Some('\\') => self.next().and_then(|c| self.escaped_char(c)),
            other => other.map(u32::from),
        };
        if end.is_none() {
            self.refuse("invalid character class range", self.rest);
        }
        end
    }

    fn class_item(&mut self, c: char) {
        let start = if c == '\\' {
            let Some(next) = self.next() else {
                return self.unknown_escape(None);
            };
            if matches!(next, 'p' | 'P') {
                return self.unicode_class(next);
            }
            if let Some(class) = perl_class(next) {
                return self.out.push_str(class);
            }
            match self.escaped_char(next) {
                Some(code) => code,
                None => return self.unknown_escape(Some(next)),
            }
        } else {
            u32::from(c)
        };
        let range = self.rest.strip_prefix('-');
        if !range.is_some_and(|after| !after.is_empty() && !after.starts_with(']')) {
            return self.code(start, EMPTY_CLASS);
        }
        _ = self.next();
        let Some(end) = self.class_end() else {
            return;
        };
        if start > end {
            self.refuse("invalid character class range", self.rest);
        }
        let first = char::from_u32(start).unwrap_or('\u{e000}');
        let last = char::from_u32(end).unwrap_or('\u{d7ff}');
        if first > last {
            self.out.push_str(EMPTY_CLASS);
            return;
        }
        self.literal(first);
        self.out.push('-');
        self.literal(last);
    }

    fn class(&mut self) {
        self.out.push('[');
        if self.rest.starts_with('^') {
            _ = self.next();
            self.out.push('^');
        }
        let mut first = true;
        while let Some(c) = self.next() {
            if c == ']' && !first {
                self.out.push(']');
                return;
            }
            first = false;
            let named = self.rest.strip_prefix(':').filter(|_| c == '[');
            if let Some(end) = named.and_then(|name| name.find(":]")) {
                self.out.push('[');
                let name = self.take(end + 3);
                let known = name.trim_matches(':').trim_end_matches(":]");
                let known = known.strip_prefix('^').unwrap_or(known);
                if !POSIX_CLASSES.contains(&known) {
                    self.refuse("invalid character class range", name);
                }
                self.out.push_str(name);
            } else {
                self.class_item(c);
            }
        }
    }

    fn token(&mut self, c: char) {
        let start = self.out.len();
        match c {
            '(' => return self.group(),
            ')' => {
                self.out.push(c);
                self.close_group();
                return;
            }
            '|' => {
                self.out.push(c);
                self.operand = Operand::Missing;
                return;
            }
            '\\' if self.rest.starts_with('Q') => return self.escape(),
            '\\' => self.escape(),
            '[' => self.class(),
            '.' | '^' | '$' => self.out.push(c),
            _ => self.literal(c),
        }
        self.item = start;
        self.next_item();
    }
}

fn translate(pattern: &str) -> Result<String, String> {
    let mut translator = Translator {
        rest: pattern,
        fault: None,
        operand: Operand::Missing,
        weight: 1,
        heaviest: 0,
        outer: Vec::new(),
        out: String::with_capacity(pattern.len()),
        flags: 0..0,
        item: 0,
        open: Vec::new(),
    };
    while !translator.rest.is_empty() && translator.fault.is_none() {
        let repeat = translator.repeat();
        if !repeat.is_empty() {
            translator.out.push_str(repeat);
        } else if let Some(c) = translator.next() {
            translator.token(c);
        }
    }
    translator.fault.map_or(Ok(translator.out), Err)
}

fn build(translated: &str, room: &mut usize) -> Result<Regex, String> {
    let mut size = FIRST_SIZE.min(*room);
    loop {
        let built = RegexBuilder::new(translated)
            .size_limit(size)
            .nest_limit(NEST_LIMIT)
            .build();
        match built {
            Err(regex::Error::CompiledTooBig(_)) if size < *room => size = (size * 2).min(*room),
            Err(regex::Error::CompiledTooBig(_)) => {
                return Err(format!(
                    "the patterns of this file need more than {} MiB",
                    ROOM >> 20
                ));
            }
            Err(error) => {
                let reason = error.to_string();
                return Err(reason.lines().last().unwrap_or_default().to_owned());
            }
            Ok(regex) => {
                *room -= size;
                return Ok(regex);
            }
        }
    }
}

pub(crate) fn compile(pattern: &str, room: &mut usize) -> Result<Regex, String> {
    let translated = translate(pattern)?;
    if translated.matches('(').count() < DEEP {
        return build(&translated, room);
    }
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, rasp_crash::carried(|| build(&translated, room)))
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|_| "the pattern cannot be read".to_owned())?
    })
}
