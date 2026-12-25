/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.

The error messages come from the package regexp/syntax of Go.
Copyright 2009 The Go Authors.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

mod translate;

use regex::Regex;

pub(super) use translate::compile;

const MAX_REPEAT: u64 = 1000;
const MAX_CHARACTER: u32 = 0x0010_ffff;
const CLASSES: &[&str] = &[
    "alnum", "alpha", "ascii", "blank", "cntrl", "digit", "graph", "lower", "print", "punct",
    "space", "upper", "word", "xdigit",
];

type Outcome<T> = Result<T, String>;

struct Group {
    last: Option<u64>,
    most: u64,
}

impl Group {
    fn new() -> Self {
        Self {
            last: None,
            most: 1,
        }
    }

    fn operand(&mut self, cost: u64) {
        self.last = Some(cost);
        self.most = self.most.max(cost);
    }
}

fn problem<T>(code: &str, text: &str) -> Outcome<T> {
    Err(format!("error parsing regexp: {code}: `{text}`"))
}

fn up_to<'p>(whole: &'p str, rest: &str) -> &'p str {
    whole.strip_suffix(rest).unwrap_or(whole)
}

fn take(text: &str) -> Option<(char, &str)> {
    let mut chars = text.chars();
    let first = chars.next()?;
    Some((first, chars.as_str()))
}

fn integer(text: &str) -> Option<(u64, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, rest) = text.split_at_checked(end)?;
    if digits.is_empty() || (digits.len() > 1 && digits.starts_with('0')) {
        return None;
    }
    Some((digits.parse().unwrap_or(u64::MAX), rest))
}

fn counts(text: &str) -> Option<((u64, Option<u64>), &str)> {
    let (least, rest) = integer(text.strip_prefix('{')?)?;
    let (most, rest) = match rest.strip_prefix(',') {
        None => (Some(least), rest),
        Some(rest) if rest.starts_with('}') => (None, rest),
        Some(rest) => {
            let (most, rest) = integer(rest)?;
            (Some(most), rest)
        }
    };
    Some(((least, most), rest.strip_prefix('}')?))
}

fn hex(text: &str) -> Option<(u32, &str)> {
    let (first, rest) = take(text)?;
    if first != '{' {
        let (second, rest) = take(rest)?;
        return Some((first.to_digit(16)? * 16 + second.to_digit(16)?, rest));
    }
    let (digits, rest) = rest.split_once('}')?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    (number <= MAX_CHARACTER && !digits.starts_with('+')).then_some((number, rest))
}

fn after_bad_hex(rest: &str) -> &str {
    let Some(mut digits) = rest.strip_prefix('{') else {
        let mut chars = rest.chars();
        chars.by_ref().take(2).for_each(drop);
        return chars.as_str();
    };
    let mut value = 0;
    while let Some((digit, after)) = take(digits) {
        digits = after;
        let Some(digit) = digit.to_digit(16) else {
            break;
        };
        value = value * 16 + digit;
        if value > MAX_CHARACTER {
            break;
        }
    }
    digits
}

fn octal(first: u32, mut rest: &str) -> (u32, &str) {
    let mut value = first;
    for _ in 0..2 {
        let Some((digit, after)) = take(rest).and_then(|(c, rest)| Some((c.to_digit(8)?, rest)))
        else {
            break;
        };
        value = value * 8 + digit;
        rest = after;
    }
    (value, rest)
}

fn escape(text: &str) -> Outcome<(u32, &str)> {
    let Some((letter, rest)) = text.strip_prefix('\\').and_then(take) else {
        return problem("trailing backslash at end of expression", "");
    };
    let simple = match letter {
        'a' => Some(7),
        'f' => Some(12),
        'n' => Some(10),
        'r' => Some(13),
        't' => Some(9),
        'v' => Some(11),
        c if c.is_ascii() && !c.is_ascii_alphanumeric() => Some(u32::from(c)),
        _ => None,
    };
    if let Some(value) = simple {
        return Ok((value, rest));
    }
    if let Some(digit) = letter.to_digit(8)
        && (digit == 0 || rest.starts_with(|c: char| c.is_digit(8)))
    {
        return Ok(octal(digit, rest));
    }
    if letter == 'x' {
        return hex(rest).map_or_else(
            || problem("invalid escape sequence", up_to(text, after_bad_hex(rest))),
            Ok,
        );
    }
    problem("invalid escape sequence", up_to(text, rest))
}

fn set(text: &str) -> Outcome<Option<&str>> {
    if let Some(rest) = text
        .strip_prefix('\\')
        .and_then(|rest| rest.strip_prefix(['d', 'D', 's', 'S', 'w', 'W']))
    {
        return Ok(Some(rest));
    }
    let Some(rest) = text
        .strip_prefix('\\')
        .and_then(|rest| rest.strip_prefix(['p', 'P']))
    else {
        return Ok(None);
    };
    let Some((first, after)) = take(rest) else {
        return Ok(None);
    };
    let (name, rest) = if first == '{' {
        let Some((name, rest)) = after.split_once('}') else {
            return problem("invalid character class range", text);
        };
        (name.strip_prefix('^').unwrap_or(name), rest)
    } else {
        (up_to(rest, after), after)
    };
    let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' ');
    let known = name.chars().all(is_plain) && Regex::new(&format!(r"\p{{{name}}}")).is_ok();
    if known {
        Ok(Some(rest))
    } else {
        problem("invalid character class range", up_to(text, rest))
    }
}

fn class_char<'p>(text: &'p str, whole: &str) -> Outcome<(u32, &'p str)> {
    match take(text) {
        None => problem("missing closing ]", whole),
        Some(('\\', _)) => escape(text),
        Some((c, rest)) => Ok((u32::from(c), rest)),
    }
}

fn class(text: &str) -> Outcome<&str> {
    let mut rest = text.strip_prefix('[').unwrap_or(text);
    rest = rest.strip_prefix('^').unwrap_or(rest);
    let mut first = true;
    while first || !rest.starts_with(']') {
        first = false;
        if let Some(named) = rest.strip_prefix("[:")
            && let Some((name, after)) = named.split_once(":]")
        {
            let known = CLASSES.contains(&name.strip_prefix('^').unwrap_or(name));
            if !known {
                return problem("invalid character class range", up_to(rest, after));
            }
            rest = after;
            continue;
        }
        if let Some(after) = set(rest)? {
            rest = after;
            continue;
        }
        let (low, after) = class_char(rest, text)?;
        let mut end = after;
        if let Some(high) = after.strip_prefix('-')
            && !high.is_empty()
            && !high.starts_with(']')
        {
            let (high, after) = class_char(high, text)?;
            if high < low {
                return problem("invalid character class range", up_to(rest, after));
            }
            end = after;
        }
        rest = end;
    }
    Ok(rest.strip_prefix(']').unwrap_or(rest))
}

fn is_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
}

enum Flags<'p> {
    Group(&'p str),
    Inline(&'p str),
}

fn flags(text: &str) -> Outcome<Flags<'_>> {
    let inner = text.strip_prefix("(?").unwrap_or_default();
    let named = inner.strip_prefix("P<").or_else(|| inner.strip_prefix('<'));
    if let Some(named) = named.filter(|named| !named.is_empty()) {
        let Some((name, rest)) = named.split_once('>') else {
            return problem("invalid named capture", text);
        };
        if !is_name(name) {
            return problem("invalid named capture", up_to(text, rest));
        }
        return Ok(Flags::Group(rest));
    }
    let mut rest = inner;
    let (mut negative, mut saw) = (false, false);
    while let Some((letter, after)) = take(rest) {
        rest = after;
        match letter {
            'i' | 'm' | 's' | 'U' => saw = true,
            '-' if !negative => {
                negative = true;
                saw = false;
            }
            ':' | ')' if saw || !negative => {
                return Ok(if letter == ':' {
                    Flags::Group(rest)
                } else {
                    Flags::Inline(rest)
                });
            }
            _ => break,
        }
    }
    problem("invalid or unsupported Perl syntax", up_to(text, rest))
}

struct Checker<'p> {
    groups: Vec<Group>,
    group: Group,
    repeat: Option<&'p str>,
}

impl<'p> Checker<'p> {
    fn repeat(&mut self, text: &'p str, rest: &'p str, count: Option<u64>) -> Outcome<&'p str> {
        let rest = rest.strip_prefix('?').unwrap_or(rest);
        if let Some(before) = self.repeat.take() {
            return problem("invalid nested repetition operator", up_to(before, rest));
        }
        let Some(cost) = self.group.last else {
            return problem("missing argument to repetition operator", up_to(text, rest));
        };
        let total = cost.saturating_mul(count.unwrap_or(1).max(1));
        if count.is_some_and(|count| count > 1) && total > MAX_REPEAT {
            return problem("invalid repeat count", up_to(text, rest));
        }
        self.group.operand(total);
        self.repeat = Some(text);
        Ok(rest)
    }

    fn bounded(&mut self, text: &'p str) -> Outcome<Option<&'p str>> {
        let Some(((least, most), rest)) = counts(text) else {
            return Ok(None);
        };
        if least > MAX_REPEAT || most.is_some_and(|most| most > MAX_REPEAT || most < least) {
            return problem("invalid repeat count", up_to(text, rest));
        }
        self.repeat(text, rest, most.or(Some(least))).map(Some)
    }

    fn escaped(&mut self, text: &'p str) -> Outcome<&'p str> {
        let rest = text.strip_prefix('\\').unwrap_or(text);
        if let Some(rest) = rest.strip_prefix('Q') {
            let (literal, rest) = rest.split_once("\\E").unwrap_or((rest, ""));
            if !literal.is_empty() {
                self.group.operand(1);
            }
            return Ok(rest);
        }
        self.group.operand(1);
        if let Some(rest) = rest.strip_prefix(['A', 'b', 'B', 'z']) {
            return Ok(rest);
        }
        match set(text)? {
            Some(rest) => Ok(rest),
            None => escape(text).map(|(_, rest)| rest),
        }
    }

    fn step(&mut self, text: &'p str, whole: &str) -> Outcome<&'p str> {
        let Some((first, rest)) = take(text) else {
            return Ok(text);
        };
        if matches!(first, '*' | '+' | '?') {
            return self.repeat(text, rest, None);
        }
        if first == '{'
            && let Some(rest) = self.bounded(text)?
        {
            return Ok(rest);
        }
        self.repeat = None;
        match first {
            '(' => {
                let rest = if text.starts_with("(?") {
                    match flags(text)? {
                        Flags::Inline(rest) => return Ok(rest),
                        Flags::Group(rest) => rest,
                    }
                } else {
                    rest
                };
                let outer = std::mem::replace(&mut self.group, Group::new());
                self.groups.push(outer);
                return Ok(rest);
            }
            ')' => {
                let Some(outer) = self.groups.pop() else {
                    return problem("unexpected )", whole);
                };
                let inner = std::mem::replace(&mut self.group, outer);
                self.group.operand(inner.most);
            }
            '|' => self.group.last = None,
            '[' => {
                self.group.operand(1);
                return class(text);
            }
            '\\' => return self.escaped(text),
            _ => self.group.operand(1),
        }
        Ok(rest)
    }
}

pub(super) fn check(pattern: &str) -> Outcome<()> {
    let mut checker = Checker {
        groups: Vec::new(),
        group: Group::new(),
        repeat: None,
    };
    let mut rest = pattern;
    while !rest.is_empty() {
        rest = checker.step(rest, pattern)?;
    }
    if checker.groups.is_empty() {
        Ok(())
    } else {
        problem("missing closing )", pattern)
    }
}
