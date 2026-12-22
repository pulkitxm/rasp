/*! POSIX extended regular expressions with the rules of `llvm/lib/Support/regcomp.c` of LLVM
23.1.8, translated to the syntax of the `regex` crate.
That file is derived from the regular expressions of Henry Spencer and the University of
California, see LICENSE-REGEX.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cell::RefCell;
use std::fmt::Write;

use regex::bytes::{Regex, RegexBuilder};
use rustc_hash::FxHashMap;

const MAX_REPEAT: u32 = 255;
const MAX_DEPTH: u32 = 100;
const MAX_CACHED: usize = 256;

#[derive(Debug, Clone, Default)]
pub struct PosixRegex(Option<Regex>);

thread_local! {
    static CACHE: RefCell<FxHashMap<(String, bool), PosixRegex>> = RefCell::default();
}

impl PosixRegex {
    #[must_use]
    pub fn new(pattern: &str, ignore_case: bool) -> Self {
        let mut translator = Translator {
            rest: pattern.as_bytes(),
            out: String::with_capacity(pattern.len() * 4),
            ignore_case,
            depth: 0,
        };
        if translator.alternation(None).is_none() {
            return Self(None);
        }
        Self(
            RegexBuilder::new(&translator.out)
                .unicode(false)
                .dot_matches_new_line(true)
                .build()
                .ok(),
        )
    }

    #[must_use]
    pub fn cached(pattern: &str, ignore_case: bool) -> Self {
        CACHE.with_borrow_mut(|cache| {
            let key = (pattern.to_owned(), ignore_case);
            if let Some(regex) = cache.get(&key) {
                return regex.clone();
            }
            if cache.len() >= MAX_CACHED {
                cache.clear();
            }
            let regex = Self::new(pattern, ignore_case);
            cache.insert(key, regex.clone());
            regex
        })
    }

    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.0.is_some()
    }

    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        self.0
            .as_ref()
            .is_some_and(|regex| regex.is_match(text.as_bytes()))
    }

    #[must_use]
    pub fn captures<'t>(&self, text: &'t str) -> Option<Vec<&'t str>> {
        let captures = self.0.as_ref()?.captures(text.as_bytes())?;
        Some(
            captures
                .iter()
                .map(|group| {
                    group
                        .and_then(|group| text.get(group.range()))
                        .unwrap_or("")
                })
                .collect(),
        )
    }
}

struct Translator<'p> {
    rest: &'p [u8],
    out: String,
    ignore_case: bool,
    depth: u32,
}

impl Translator<'_> {
    const fn peek(&self) -> Option<u8> {
        self.rest.first().copied()
    }

    fn next(&mut self) -> Option<u8> {
        let (&byte, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(byte)
    }

    fn eat(&mut self, text: &[u8]) -> bool {
        match self.rest.strip_prefix(text) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn sees_repetition(&self) -> bool {
        match self.rest {
            [b'*' | b'+' | b'?', ..] => true,
            [b'{', next, ..] => next.is_ascii_digit(),
            _ => false,
        }
    }

    fn alternation(&mut self, stop: Option<u8>) -> Option<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        loop {
            let mut is_empty = true;
            while let Some(byte) = self.peek()
                && byte != b'|'
                && Some(byte) != stop
            {
                is_empty &= !self.expression()?;
            }
            if is_empty {
                return None;
            }
            if !self.eat(b"|") {
                self.depth -= 1;
                return Some(());
            }
            self.out.push('|');
        }
    }

    fn expression(&mut self) -> Option<bool> {
        let start = self.out.len();
        let byte = self.next()?;
        match byte {
            b'(' => {
                self.out.push('(');
                if self.peek()? != b')' {
                    self.alternation(Some(b')'))?;
                }
                if !self.eat(b")") {
                    return None;
                }
                self.out.push(')');
            }
            b'^' => {
                self.out.push('^');
                if self.sees_repetition() {
                    return None;
                }
            }
            b'$' => self.out.push_str("(?:$)"),
            b'.' => self.out.push('.'),
            b'[' => self.bracket()?,
            b'\\' => match self.next()? {
                b'1'..=b'9' | b'g' => return None,
                escaped => self.ordinary(escaped),
            },
            b')' | b'|' | b'*' | b'+' | b'?' => return None,
            b'{' if self.peek().is_some_and(|next| next.is_ascii_digit()) => return None,
            _ => self.ordinary(byte),
        }
        if !self.sees_repetition() {
            return Some(true);
        }
        let mut is_kept = true;
        match self.next()? {
            b'{' => {
                let from = self.count()?;
                let mut to = Some(from);
                if self.eat(b",") {
                    to = None;
                    if self.peek().is_some_and(|next| next.is_ascii_digit()) {
                        to = Some(self.count().filter(|to| from <= *to)?);
                    }
                }
                if !self.eat(b"}") {
                    return None;
                }
                match to {
                    Some(0) => {
                        self.out.truncate(start);
                        is_kept = false;
                    }
                    Some(to) => write!(self.out, "{{{from},{to}}}").ok()?,
                    None => write!(self.out, "{{{from},}}").ok()?,
                }
            }
            operator => self.out.push(char::from(operator)),
        }
        if self.sees_repetition() {
            return None;
        }
        Some(is_kept)
    }

    fn count(&mut self) -> Option<u32> {
        let mut count = 0;
        while let Some(digit) = self.peek().filter(u8::is_ascii_digit)
            && count <= MAX_REPEAT
        {
            count = count * 10 + u32::from(digit - b'0');
            self.next();
        }
        (count <= MAX_REPEAT).then_some(count)
    }

    fn ordinary(&mut self, byte: u8) {
        let written = if self.ignore_case && byte.is_ascii_alphabetic() {
            let lower = byte.to_ascii_lowercase();
            let upper = byte.to_ascii_uppercase();
            write!(self.out, "[\\x{lower:02x}\\x{upper:02x}]")
        } else {
            write!(self.out, "\\x{byte:02x}")
        };
        debug_assert!(written.is_ok());
    }

    fn bracket(&mut self) -> Option<()> {
        if self.eat(b"[:<:]]") {
            self.out.push_str(r"(?:\b{start})");
            return Some(());
        }
        if self.eat(b"[:>:]]") {
            self.out.push_str(r"(?:\b{end})");
            return Some(());
        }
        let mut set = [false; 256];
        let is_inverted = self.eat(b"^");
        if self.eat(b"]") {
            set[usize::from(b']')] = true;
        } else if self.eat(b"-") {
            set[usize::from(b'-')] = true;
        }
        while self.peek()? != b']' && !self.rest.starts_with(b"-]") {
            self.bracket_term(&mut set)?;
        }
        if self.eat(b"-") {
            set[usize::from(b'-')] = true;
        }
        if !self.eat(b"]") {
            return None;
        }
        if self.ignore_case {
            for lower in b'a'..=b'z' {
                let upper = lower.to_ascii_uppercase();
                let is_set = set[usize::from(lower)] || set[usize::from(upper)];
                set[usize::from(lower)] = is_set;
                set[usize::from(upper)] = is_set;
            }
        }
        if is_inverted {
            for member in &mut set {
                *member = !*member;
            }
        }
        self.write_set(&set)
    }

    fn write_set(&mut self, set: &[bool; 256]) -> Option<()> {
        if !set.contains(&true) {
            self.out.push_str(r"[^\x00-\xff]");
            return Some(());
        }
        self.out.push('[');
        let mut start = 0;
        while start < set.len() {
            if !set[start] {
                start += 1;
                continue;
            }
            let end = set[start..]
                .iter()
                .position(|member| !member)
                .map_or(set.len(), |length| start + length);
            write!(self.out, "\\x{start:02x}-\\x{:02x}", end - 1).ok()?;
            start = end;
        }
        self.out.push(']');
        Some(())
    }

    fn bracket_term(&mut self, set: &mut [bool; 256]) -> Option<()> {
        if self.peek()? == b'-' {
            return None;
        }
        if self.eat(b"[:") {
            return self.class(set);
        }
        if self.eat(b"[=") {
            if matches!(self.peek()?, b'-' | b']') {
                return None;
            }
            set[usize::from(self.collating_element(b"=]")?)] = true;
            return Some(());
        }
        let first = self.symbol()?.cast_signed();
        let mut last = first;
        if self.rest.len() > 1 && self.rest[0] == b'-' && self.rest[1] != b']' {
            self.next();
            last = if self.eat(b"-") {
                b'-'.cast_signed()
            } else {
                self.symbol()?.cast_signed()
            };
        }
        if first > last {
            return None;
        }
        for member in first..=last {
            set[usize::from(member.cast_unsigned())] = true;
        }
        Some(())
    }

    fn class(&mut self, set: &mut [bool; 256]) -> Option<()> {
        let length = self
            .rest
            .iter()
            .position(|byte| !byte.is_ascii_alphabetic())?;
        let (name, rest) = self.rest.split_at(length);
        let is_member: fn(&u8) -> bool = match name {
            b"alnum" => u8::is_ascii_alphanumeric,
            b"alpha" => u8::is_ascii_alphabetic,
            b"blank" => |byte| matches!(byte, b' ' | b'\t'),
            b"cntrl" => |byte| matches!(byte, 1..=31 | 127),
            b"digit" => u8::is_ascii_digit,
            b"graph" => u8::is_ascii_graphic,
            b"lower" => u8::is_ascii_lowercase,
            b"print" => |byte| matches!(byte, b' '..=b'~'),
            b"punct" => u8::is_ascii_punctuation,
            b"space" => |byte| matches!(byte, b'\t'..=b'\r' | b' '),
            b"upper" => u8::is_ascii_uppercase,
            b"xdigit" => u8::is_ascii_hexdigit,
            _ => return None,
        };
        self.rest = rest;
        for byte in 0..=u8::MAX {
            set[usize::from(byte)] |= is_member(&byte);
        }
        self.eat(b":]").then_some(())
    }

    fn symbol(&mut self) -> Option<u8> {
        if self.eat(b"[.") {
            self.collating_element(b".]")
        } else {
            self.next()
        }
    }

    fn collating_element(&mut self, end: &[u8; 2]) -> Option<u8> {
        let length = self.rest.windows(2).position(|window| window == end)?;
        let (name, rest) = self.rest.split_at(length);
        let &[byte] = name else { return None };
        self.rest = &rest[2..];
        Some(byte)
    }
}

#[cfg(test)]
mod tests {
    use super::PosixRegex;

    fn matches(pattern: &str, text: &str) -> bool {
        PosixRegex::new(pattern, false).is_match(text)
    }

    #[test]
    fn rejects_what_llvm_rejects() {
        for pattern in [
            "",
            "a||b",
            "|a",
            "a|",
            "(",
            ")",
            "(|a)",
            "*a",
            "a**",
            "a+?",
            "^*",
            "a{2,1}",
            "a{256}",
            "a{1",
            "[a",
            "[z-a]",
            "[a-c-e]",
            "[[:nope:]]",
            "a\\",
            "{1}",
            "a{0}",
            "(a)\\1",
        ] {
            assert!(!PosixRegex::new(pattern, false).is_valid(), "{pattern}");
        }
    }

    #[test]
    fn follows_posix_syntax() {
        assert!(matches("^<.*\\.h>", "<a/b.h>"));
        assert!(!matches("^<.*\\.h>", "<a/bxh>"));
        assert!(matches("^\\d$", "d"));
        assert!(!matches("^\\d$", "1"));
        assert!(matches("^[\\d]+$", "\\d"));
        assert!(matches("a{", "a{"));
        assert!(matches("a{,2}", "a{,2}"));
        assert!(matches("^a{2,}$", "aaa"));
        assert!(matches("^()b$", "b"));
        assert!(matches("^[]a]+$", "]a"));
        assert!(matches("^[^]a]$", "b"));
        assert!(matches("^[a-]+$", "a-"));
        assert!(matches("[[:<:]]b", "a b"));
        assert!(!matches("[[:<:]]b", "ab"));
        assert!(matches("^[[:digit:][:upper:]_]+$", "A_1"));
        assert!(matches("^a.b$", "a\nb"));
        assert!(!matches("^a$", "a\n"));
        assert!(matches("^..$", "\u{e9}"));
        assert!(matches("\u{e9}", "th\u{e9}"));
    }

    #[test]
    fn ignores_ascii_case_only() {
        let regex = PosixRegex::new("^[^q]k\\s$", true);
        assert!(regex.is_match("aKS"));
        assert!(!regex.is_match("QKS"));
        assert!(!regex.is_match("a\u{212a}s"));
        assert!(!regex.is_match("ak\u{17f}"));
    }
}
