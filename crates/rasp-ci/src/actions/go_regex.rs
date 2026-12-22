use std::fmt::Write as _;

struct Translator<'a> {
    rest: &'a str,
    out: String,
    flags: std::ops::Range<usize>,
    item: usize,
    open: Vec<usize>,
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

fn digits_before<'a>(rest: &'a str, end: &str) -> Option<(&'a str, &'a str)> {
    rest.split_once(end)
        .filter(|(digits, _)| digits.bytes().all(|b| b.is_ascii_digit()))
}

fn repeat_length(rest: &str) -> Option<usize> {
    let (body, _) = rest.strip_prefix('{')?.split_once('}')?;
    let (least, most) = digits_before(body, ",").unwrap_or((body, ""));
    let valid = !least.is_empty()
        && [least, most]
            .iter()
            .all(|n| n.bytes().all(|b| b.is_ascii_digit()));
    valid.then_some(body.len() + 2)
}

impl<'a> Translator<'a> {
    fn literal(&mut self, c: char) {
        if c.is_ascii_alphanumeric() || c == '_' {
            self.out.push(c);
        } else {
            let written = write!(self.out, "\\x{{{:x}}}", u32::from(c));
            debug_assert!(written.is_ok(), "writing to a string cannot fail");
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
        self.out.push_str(if negated { "\\P{" } else { "\\p{" });
        self.out.push_str(name);
        self.out.push('}');
    }

    fn escaped_char(&mut self, c: char) -> Option<char> {
        if let Some(control) = control(c) {
            return Some(control);
        }
        let (radix, digits) = match c {
            'x' if self.rest.starts_with('{') => {
                let length = self.rest.find('}')? + 1;
                (16, self.take(length).trim_matches(['{', '}']).to_owned())
            }
            'x' => (16, self.take(2).to_owned()),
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
            c => return (c.is_ascii() && !c.is_ascii_alphanumeric()).then_some(c),
        };
        u32::from_str_radix(&digits, radix)
            .ok()
            .and_then(char::from_u32)
    }

    fn unknown_escape(&mut self, c: Option<char>) {
        self.out.push('\\');
        self.out.extend(c);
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
                    self.literal(c);
                }
            }
            'p' | 'P' => self.unicode_class(c),
            'A' | 'z' => self.unknown_escape(Some(c)),
            'b' => self.out.push_str("(?-u:\\b)"),
            'B' => self.out.push_str("(?-u:\\B)"),
            _ => match (perl_class(c), self.escaped_char(c)) {
                (Some(class), _) => self.out.push_str(class),
                (None, Some(plain)) => self.literal(plain),
                (None, None) => self.unknown_escape(Some(c)),
            },
        }
    }

    fn group(&mut self) {
        let named = self.rest.starts_with("?P<") || self.rest.starts_with("?<");
        let opened = self.out.len();
        self.open.push(opened);
        self.out.push('(');
        if let (true, Some(end)) = (named, self.rest.find('>')) {
            _ = self.take(end + 1);
        } else if let (true, Some(end)) = (self.rest.starts_with('?'), self.rest.find([':', ')'])) {
            let header = self.take(end + 1);
            self.out.push_str(header);
            if header.ends_with(')') {
                _ = self.open.pop();
                self.flag_group(opened);
            }
        }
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
        let length = repeat_length(self.rest)
            .or_else(|| self.rest.starts_with(['*', '+', '?']).then_some(1))
            .unwrap_or_default();
        let lazy = length > 0 && self.rest.get(length..).is_some_and(|r| r.starts_with('?'));
        self.take(length + usize::from(lazy))
    }

    fn class_end(&mut self) {
        let c = self.next();
        let end = match c {
            Some('\\') => self.next().and_then(|c| self.escaped_char(c)),
            other => other,
        };
        if let Some(end) = end {
            self.literal(end);
        }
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
                Some(plain) => plain,
                None => return self.unknown_escape(Some(next)),
            }
        } else {
            c
        };
        self.literal(start);
        let range = self.rest.strip_prefix('-');
        if range.is_some_and(|after| !after.is_empty() && !after.starts_with(']')) {
            _ = self.next();
            self.out.push('-');
            self.class_end();
        }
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
                self.item = self.open.pop().unwrap_or_default();
                return;
            }
            '*' | '+' | '?' => return self.out.push(c),
            '\\' if self.rest.starts_with('Q') => return self.escape(),
            '\\' => self.escape(),
            '[' => self.class(),
            '.' | '^' | '$' | '|' => self.out.push(c),
            _ => self.literal(c),
        }
        self.item = start;
    }
}

pub(super) fn translate(pattern: &str) -> String {
    let mut translator = Translator {
        rest: pattern,
        out: String::with_capacity(pattern.len()),
        flags: 0..0,
        item: 0,
        open: Vec::new(),
    };
    while !translator.rest.is_empty() {
        if let Some(length) = repeat_length(translator.rest) {
            let repeat = translator.take(length);
            translator.out.push_str(repeat);
        } else if let Some(c) = translator.next() {
            translator.token(c);
        }
    }
    translator.out
}
