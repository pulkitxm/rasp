use super::class::{self, BREAKS, LINE_ENDS, WORD};

const DEEPEST: usize = 100;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Flags {
    pub(super) ignores_case: bool,
    is_dot_all: bool,
    is_multiline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Line,
    Unix,
    Any,
}

#[derive(Debug, Default)]
pub(super) struct Translated {
    pub(super) text: String,
    pub(super) has_boundary: bool,
    pub(super) has_caret: bool,
    pub(super) has_lookaround: bool,
}

pub(super) struct Translator {
    chars: Vec<(char, bool)>,
    at: usize,
    pub(super) flags: Flags,
    shape: Shape,
    groups: usize,
    depth: usize,
    out: Translated,
}

impl Flags {
    pub(super) fn parse(letters: &str) -> Option<Self> {
        let mut flags = Self::default();
        letters
            .chars()
            .all(|letter| flags.set(letter, true))
            .then_some(flags)
    }

    const fn set(&mut self, letter: char, value: bool) -> bool {
        match letter {
            'i' => self.ignores_case = value,
            's' => self.is_dot_all = value,
            'm' => self.is_multiline = value,
            _ => return false,
        }
        true
    }
}

pub(super) fn translate(java: &str, flags: Flags, shape: Shape) -> Option<Translated> {
    let mut translator = Translator {
        chars: unquote(java),
        at: 0,
        flags,
        shape,
        groups: 0,
        depth: 0,
        out: Translated::default(),
    };
    translator.sequence()?;
    (translator.at == translator.chars.len()).then_some(translator.out)
}

fn unquote(java: &str) -> Vec<(char, bool)> {
    let mut chars = Vec::new();
    let mut rest = java;
    let mut is_quoted = false;
    while let Some(c) = rest.chars().next() {
        if is_quoted {
            if let Some(after) = rest.strip_prefix("\\E") {
                is_quoted = false;
                rest = after;
                continue;
            }
        } else if let Some(after) = rest.strip_prefix("\\Q") {
            is_quoted = true;
            rest = after;
            continue;
        } else if let Some(after) = rest.strip_prefix("\\\\") {
            chars.extend([('\\', false), ('\\', false)]);
            rest = after;
            continue;
        }
        chars.push((c, is_quoted));
        rest = &rest[c.len_utf8()..];
    }
    chars
}

pub(super) fn literal(c: char, ignores_case: bool) -> String {
    if ignores_case && c.is_ascii_alphabetic() {
        return format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase());
    }
    if c.is_ascii_alphanumeric() {
        c.to_string()
    } else {
        format!("\\x{{{:x}}}", u32::from(c))
    }
}

impl Translator {
    pub(super) fn peek(&self) -> Option<char> {
        self.peek_at(0)
    }

    pub(super) fn peek_at(&self, ahead: usize) -> Option<char> {
        let (c, is_quoted) = *self.chars.get(self.at + ahead)?;
        (!is_quoted).then_some(c)
    }

    pub(super) fn bump(&mut self) -> Option<(char, bool)> {
        let next = self.chars.get(self.at).copied();
        self.at += 1;
        next
    }

    pub(super) fn eat(&mut self, c: char) -> bool {
        let is_next = self.peek() == Some(c);
        self.at += usize::from(is_next);
        is_next
    }

    fn push(&mut self, text: &str) {
        self.out.text.push_str(text);
    }

    pub(super) fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        self.depth += 1;
        let parsed = (self.depth <= DEEPEST).then(|| parse(self)).flatten();
        self.depth -= 1;
        parsed
    }

    fn sequence(&mut self) -> Option<()> {
        while self.at < self.chars.len() && self.peek() != Some(')') {
            if self.eat('|') {
                self.push("|");
                continue;
            }
            let start = self.out.text.len();
            let can_repeat = self.atom()?;
            self.repeat(start, can_repeat)?;
        }
        Some(())
    }

    fn atom(&mut self) -> Option<bool> {
        let (c, is_quoted) = self.bump()?;
        if is_quoted {
            self.push(&literal(c, self.flags.ignores_case));
            return Some(true);
        }
        match c {
            '(' => return self.nested(Self::group),
            '[' => {
                let set = self.class()?;
                self.push(&set);
            }
            '\\' => return self.escape(),
            '.' if self.flags.is_dot_all || self.shape == Shape::Line => self.push("(?s:.)"),
            '.' if self.shape == Shape::Unix => self.push("[^\\n]"),
            '.' => self.push(&format!("[^{LINE_ENDS}]")),
            '^' => {
                self.caret();
                return Some(false);
            }
            '$' => {
                self.dollar(self.flags.is_multiline);
                return Some(false);
            }
            '*' | '+' | '?' | '{' => return None,
            _ => self.push(&literal(c, self.flags.ignores_case)),
        }
        Some(true)
    }

    fn caret(&mut self) {
        match self.shape {
            Shape::Unix if self.flags.is_multiline => {
                self.out.has_caret = true;
                self.push("(?m:^)");
            }
            Shape::Any if self.flags.is_multiline => self.push(&format!(
                "(?:(?:\\A|(?<=[{BREAKS}\\n])|(?<=\\r)(?!\\n))(?!\\z))"
            )),
            _ => self.push("\\A"),
        }
    }

    fn dollar(&mut self, is_multiline: bool) {
        match self.shape {
            Shape::Line => self.push("\\z"),
            Shape::Unix if is_multiline => self.push("(?m:$)"),
            Shape::Unix => {
                self.out.has_lookaround = true;
                self.push("(?=\\n?\\z)");
            }
            Shape::Any if is_multiline => {
                self.push(&format!("(?:(?=[\\r{BREAKS}]|\\z)|(?<!\\r)(?=\\n))"));
            }
            Shape::Any => self.push(&format!(
                "(?:(?=(?:\\r\\n|[\\r{BREAKS}])?\\z)|(?<!\\r)(?=\\n\\z))"
            )),
        }
    }

    fn boundary(&mut self, is_negated: bool) {
        self.out.has_boundary = true;
        let text = match (self.shape, is_negated) {
            (Shape::Any, false) => {
                format!("(?:(?<=[{WORD}])(?![{WORD}])|(?<![{WORD}])(?=[{WORD}]))")
            }
            (Shape::Any, true) => {
                format!("(?:(?<=[{WORD}])(?=[{WORD}])|(?<![{WORD}])(?![{WORD}]))")
            }
            (_, false) => "\\b".to_owned(),
            (_, true) => "\\B".to_owned(),
        };
        self.push(&text);
    }

    fn escape(&mut self) -> Option<bool> {
        let c = self.peek()?;
        match c {
            'b' | 'B' | 'A' | 'z' | 'Z' => {
                self.at += 1;
                if self.peek() == Some('{') {
                    return None;
                }
                match c {
                    'A' => self.push("\\A"),
                    'z' => self.push("\\z"),
                    'Z' => self.dollar(false),
                    _ => self.boundary(c == 'B'),
                }
                Some(false)
            }
            'R' => {
                self.at += 1;
                self.push(&format!("(?:\\r\\n|[{LINE_ENDS}\\x{{b}}\\x{{c}}])"));
                Some(true)
            }
            '1'..='9' => self.reference(),
            _ => {
                let text = match self.escaped()? {
                    class::Item::Char(c) => literal(c, self.flags.ignores_case),
                    class::Item::Set(set) => format!("[{set}]"),
                };
                self.push(&text);
                Some(true)
            }
        }
    }

    fn reference(&mut self) -> Option<bool> {
        let digit = |c: Option<char>| c.and_then(|c| c.to_digit(10)).map(|digit| digit as usize);
        let mut group = digit(self.peek())?;
        self.at += 1;
        while let Some(next) = digit(self.peek()) {
            let longer = group * 10 + next;
            if longer > self.groups {
                break;
            }
            group = longer;
            self.at += 1;
        }
        if self.flags.ignores_case || group > self.groups {
            return None;
        }
        self.push(&format!("(?:\\{group})"));
        Some(true)
    }

    fn group(&mut self) -> Option<bool> {
        let saved = self.flags;
        let mut can_repeat = true;
        if self.eat('?') {
            match self.bump()?.0 {
                ':' => self.push("(?:"),
                '>' => self.push("(?>"),
                '=' => can_repeat = self.lookaround("(?="),
                '!' => can_repeat = self.lookaround("(?!"),
                '<' if self.eat('=') => can_repeat = self.lookaround("(?<="),
                '<' if self.eat('!') => can_repeat = self.lookaround("(?<!"),
                '<' => {
                    while self.peek()?.is_ascii_alphanumeric() {
                        self.at += 1;
                    }
                    if !self.eat('>') {
                        return None;
                    }
                    self.groups += 1;
                    self.push("(");
                }
                _ => {
                    self.at -= 1;
                    if self.inline_flags()? {
                        return Some(false);
                    }
                    self.push("(?:");
                }
            }
        } else {
            self.groups += 1;
            self.push("(");
        }
        self.sequence()?;
        self.flags = saved;
        if !self.eat(')') {
            return None;
        }
        self.push(")");
        Some(can_repeat)
    }

    fn lookaround(&mut self, open: &str) -> bool {
        self.out.has_lookaround = true;
        self.push(open);
        false
    }

    fn inline_flags(&mut self) -> Option<bool> {
        let mut value = true;
        loop {
            match self.bump()?.0 {
                '-' if value => value = false,
                ')' => return Some(true),
                ':' => return Some(false),
                letter if self.flags.set(letter, value) => {}
                _ => return None,
            }
        }
    }

    fn repeat(&mut self, start: usize, can_repeat: bool) -> Option<()> {
        let count = match self.peek() {
            Some(c @ ('*' | '+' | '?')) => {
                self.at += 1;
                c.to_string()
            }
            Some('{') => {
                self.at += 1;
                self.count()?
            }
            _ => return Some(()),
        };
        if !can_repeat {
            return None;
        }
        self.push(&count);
        if self.eat('?') {
            self.push("?");
        } else if self.eat('+') {
            self.out.text.insert_str(start, "(?>");
            self.push(")");
        }
        (!matches!(self.peek(), Some('*' | '+' | '?' | '{'))).then_some(())
    }

    fn count(&mut self) -> Option<String> {
        let mut text = "{".to_owned();
        while let Some(c) = self.peek().filter(|c| c.is_ascii_digit() || *c == ',') {
            text.push(c);
            self.at += 1;
        }
        let is_valid = text.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
            && text.matches(',').count() < 2
            && !is_reversed(&text)
            && self.eat('}');
        text.push('}');
        is_valid.then_some(text)
    }
}

fn is_reversed(count: &str) -> bool {
    let bounds = count.trim_start_matches('{').split_once(',');
    bounds.is_some_and(|(least, most)| {
        let (least, most) = (least.parse::<u64>(), most.parse::<u64>());
        matches!((least, most), (Ok(least), Ok(most)) if most < least)
    })
}
