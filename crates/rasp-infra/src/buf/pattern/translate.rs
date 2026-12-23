/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.

The error messages come from the package regexp/syntax of Go.
Copyright 2009 The Go Authors.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

use std::fmt::Write as _;

use regex::bytes::Regex;

use super::{CLASSES, Flags, class_char, counts, escape, flags, set, take, up_to};

const SIZE: usize = 32 << 20;

fn perl(letter: char) -> Option<&'static str> {
    Some(match letter {
        'd' => "[0-9]",
        'D' => "[^0-9]",
        's' => r"[\t\n\x0c\r ]",
        'S' => r"[^\t\n\x0c\r ]",
        'w' => "[0-9A-Za-z_]",
        'W' => "[^0-9A-Za-z_]",
        _ => return None,
    })
}

struct Translator<'p> {
    output: String,
    rest: &'p str,
}

impl<'p> Translator<'p> {
    fn literal(&mut self, value: u32) {
        _ = write!(self.output, "\\x{{{value:x}}}");
    }

    fn shorthand(&mut self, inside: bool) -> Option<bool> {
        let Some(rest) = set(self.rest).ok()? else {
            return Some(false);
        };
        let text = up_to(self.rest, rest);
        self.rest = rest;
        match text.chars().nth(1).and_then(perl) {
            Some(class) if inside => self.output.push_str(class),
            Some(class) => {
                _ = write!(self.output, "(?-i:{class})");
            }
            None => match text.strip_prefix(r"\p{^").or(text.strip_prefix(r"\P{^")) {
                Some(name) => {
                    let letter = if text.starts_with(r"\p") { 'P' } else { 'p' };
                    _ = write!(self.output, "\\{letter}{{{name}");
                }
                None => self.output.push_str(text),
            },
        }
        Some(true)
    }

    fn class(&mut self) -> Option<()> {
        let whole = self.rest;
        self.rest = self.rest.strip_prefix('[')?;
        self.output.push('[');
        if let Some(rest) = self.rest.strip_prefix('^') {
            self.rest = rest;
            self.output.push('^');
        }
        let mut first = true;
        while first || !self.rest.starts_with(']') {
            first = false;
            if let Some(named) = self.rest.strip_prefix("[:")
                && let Some((name, after)) = named.split_once(":]")
                && CLASSES.contains(&name.strip_prefix('^').unwrap_or(name))
            {
                _ = write!(self.output, "[:{name}:]");
                self.rest = after;
                continue;
            }
            if self.shorthand(true)? {
                continue;
            }
            let (low, after) = class_char(self.rest, whole).ok()?;
            self.literal(low);
            self.rest = after;
            if let Some(high) = after.strip_prefix('-')
                && !high.is_empty()
                && !high.starts_with(']')
            {
                let (high, after) = class_char(high, whole).ok()?;
                self.output.push('-');
                self.literal(high);
                self.rest = after;
            }
        }
        self.rest = self.rest.strip_prefix(']')?;
        self.output.push(']');
        Some(())
    }

    fn escaped(&mut self) -> Option<()> {
        let rest = self.rest.strip_prefix('\\')?;
        if let Some(rest) = rest.strip_prefix('Q') {
            let (literal, rest) = rest.split_once("\\E").unwrap_or((rest, ""));
            for c in literal.chars() {
                self.literal(u32::from(c));
            }
            self.rest = rest;
            return Some(());
        }
        let (letter, after) = take(rest)?;
        let plain = match letter {
            'A' => r"\A",
            'z' => r"\z",
            'b' => r"(?-u:\b)",
            'B' => r"(?-u:\B)",
            _ => "",
        };
        if !plain.is_empty() {
            self.output.push_str(plain);
            self.rest = after;
            return Some(());
        }
        if !self.shorthand(false)? {
            let (value, rest) = escape(self.rest).ok()?;
            self.literal(value);
            self.rest = rest;
        }
        Some(())
    }

    fn group(&mut self, rest: &'p str) -> Option<()> {
        if !self.rest.starts_with("(?") {
            self.output.push_str("(?:");
            self.rest = rest;
            return Some(());
        }
        let (Flags::Group(rest) | Flags::Inline(rest)) = flags(self.rest).ok()?;
        let text = up_to(self.rest, rest);
        if text.contains('<') {
            self.output.push_str("(?:");
        } else {
            let kept: String = text.chars().filter(|c| *c != 'U').collect();
            self.output.push_str(match kept.as_str() {
                "(?)" | "(?-)" => "",
                "(?-:" => "(?:",
                kept => kept,
            });
        }
        self.rest = rest;
        Some(())
    }

    fn step(&mut self) -> Option<()> {
        let (first, rest) = take(self.rest)?;
        if first == '{'
            && let Some((_, rest)) = counts(self.rest)
        {
            self.output.push_str(up_to(self.rest, rest));
            self.rest = rest;
            return Some(());
        }
        match first {
            '(' => return self.group(rest),
            '[' => return self.class(),
            '\\' => return self.escaped(),
            ')' | '|' | '*' | '+' | '?' | '.' | '^' | '$' => self.output.push(first),
            _ => self.literal(u32::from(first)),
        }
        self.rest = rest;
        Some(())
    }
}

pub(in crate::buf) fn compile(pattern: &str) -> Option<Regex> {
    let mut translator = Translator {
        output: String::new(),
        rest: pattern,
    };
    while !translator.rest.is_empty() {
        translator.step()?;
    }
    let mut builder = regex::bytes::RegexBuilder::new(&translator.output);
    builder.size_limit(SIZE).build().ok()
}

#[cfg(test)]
mod tests {
    use super::compile;

    #[test]
    fn follows_the_syntax_of_the_reference() {
        for (pattern, text, wanted) in [
            (r"^\w+$", "é", false),
            (r"^\w+$", "a_9", true),
            (r"^[\w-]+$", "a-b", true),
            (r"^[^\W]+$", "ab", true),
            (r"^\s$", "\u{b}", false),
            (r"^{a}$", "{a}", true),
            (r"^a{2,3}$", "aaa", true),
            (r"^a{,3}$", "a{,3}", true),
            (r"^\Qa.b\E$", "a.b", true),
            (r"^\Qa.b\E$", "axb", false),
            (r"^[[&&]+$", "&[", true),
            (r"(?i)^ABC$", "abc", true),
            (r"^\p{^Lu}$", "a", true),
            (r"^(?P<1st>a)$", "a", true),
            (r"\bé\b", "é", false),
            (r"^\141$", "a", true),
            (r"a$", "a\n", false),
            (r"(?U)^a+$", "aa", true),
        ] {
            let regex = compile(pattern).unwrap();
            assert_eq!(regex.is_match(text.as_bytes()), wanted, "{pattern}");
        }
    }
}
