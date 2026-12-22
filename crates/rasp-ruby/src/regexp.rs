use std::borrow::Cow;

type Check<T> = Result<T, Cow<'static, str>>;

const UNMATCHED_RANGE: &str = "unmatched range specifier in char-class";
const PREMATURE_CLASS: &str = "premature end of char-class";
const NO_TARGET: &str = "target of repeat operator is not specified";
const UNFINISHED_GROUP: &str = "end pattern with unmatched parenthesis";
const EMPTY_NAME: &str = "group name is empty";
const INVALID_NUMBER: &str = "invalid backref number/name";
const MAX_REPEAT: usize = 100_000;
const PROPERTIES: &str = include_str!("regexp_properties.txt");
const SHORT_ESCAPE: &str = "too short escape sequence";
const POSIX: [&str; 14] = [
    "alnum", "alpha", "ascii", "blank", "cntrl", "digit", "graph", "lower", "print", "punct",
    "space", "upper", "word", "xdigit",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Captures {
    pub named: usize,
    pub numbered: usize,
}

struct Pattern {
    chars: Vec<char>,
    at: usize,
    captures: Captures,
    has_unicode: bool,
    names: Vec<String>,
    called_names: Vec<String>,
    numbers: Vec<(usize, bool)>,
}

#[derive(Clone, Copy)]
enum Last {
    Start,
    Value(Option<u32>),
    From(Option<u32>),
    Set,
    Range,
}

enum Item {
    Value(Option<u32>),
    Set,
}

pub(crate) fn check(source: &str, options: &str, is_binary_file: bool, version: u16) -> Check<()> {
    let ignores_encoding = options.contains('n');
    let is_binary_file =
        is_binary_file && !(version >= 33 && source.is_ascii() && source.contains('\n'));
    if ignores_encoding || is_binary_file && !options.contains(['e', 's', 'u']) {
        if ignores_encoding && !is_binary_file && !source.is_ascii() {
            return Err("non-ASCII character in a regexp with the option n".into());
        }
        let (has_high_byte, has_wide_codepoint) = escapes(source);
        if has_wide_codepoint
            && (has_high_byte || !source.is_ascii() || ignores_encoding && version >= 33)
        {
            return Err("UTF-8 character in non UTF-8 regexp".into());
        }
    } else if !options.contains(['e', 's']) {
        check_bytes(source, version)?;
    }
    let mut pattern = Pattern::new(source);
    pattern.has_unicode = !ignores_encoding && !is_binary_file;
    pattern.check(options.contains('x'))
}

#[must_use]
pub fn captures(source: &str, extended: bool) -> Captures {
    let mut pattern = Pattern::new(source);
    if pattern.check(extended).is_err() {
        return Captures::default();
    }
    pattern.captures
}

pub(crate) fn check_part(source: &str, options: &str) -> Check<()> {
    if options.contains(['e', 's']) {
        return Ok(());
    }
    check_bytes(source, 33)
}

fn invalid_name(name: &str) -> Cow<'static, str> {
    format!("invalid group name <{name}>").into()
}

fn escapes(source: &str) -> (bool, bool) {
    let hex = |digits: &str, most: usize| {
        let count = digits
            .bytes()
            .take(most)
            .take_while(u8::is_ascii_hexdigit)
            .count();
        u32::from_str_radix(&digits[..count], 16).unwrap_or(0)
    };
    let mut has_high_byte = false;
    let mut has_wide_codepoint = false;
    let mut rest = source;
    while let Some((_, escape)) = rest.split_once('\\') {
        let mut chars = escape.chars();
        let kind = chars.next();
        rest = chars.as_str();
        match kind {
            Some('x') => has_high_byte |= hex(rest, 2) >= 0x80,
            Some('2' | '3') => {
                has_high_byte |= rest
                    .as_bytes()
                    .get(..2)
                    .is_some_and(|digits| digits.iter().all(|digit| matches!(digit, b'0'..=b'7')));
            }
            Some('M') => has_high_byte = true,
            Some('u') => {
                has_wide_codepoint |= rest.strip_prefix('{').map_or_else(
                    || hex(rest, 4) >= 0x80,
                    |list| {
                        list.split('}')
                            .next()
                            .unwrap_or_default()
                            .split_ascii_whitespace()
                            .any(|codepoint| hex(codepoint, 6) >= 0x80)
                    },
                );
            }
            _ => {}
        }
    }
    (has_high_byte, has_wide_codepoint)
}

fn check_bytes(source: &str, version: u16) -> Check<()> {
    let bytes = source.as_bytes();
    let digits = |from: usize, most: usize, radix: u32| {
        let count = bytes[from..]
            .iter()
            .take(most)
            .take_while(|b| char::from(**b).is_digit(radix))
            .count();
        (
            u32::from_str_radix(&source[from..from + count], radix).unwrap_or(0),
            from + count,
        )
    };
    let mut run = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let (byte, next) = match (bytes[at], bytes.get(at + 1)) {
            (b'\\', Some(b'x')) => digits(at + 2, 2, 16),
            (b'\\', Some(b'2' | b'3')) => {
                let (code, next) = digits(at + 1, 3, 8);
                if next == at + 4 {
                    (code, next)
                } else {
                    (0, at + 2)
                }
            }
            (b'\\', Some(b'u')) => {
                if source[at + 2..].starts_with("{}") {
                    return Err("invalid Unicode list".into());
                }
                if bytes.get(at + 2) != Some(&b'{') && digits(at + 2, 4, 16).1 < at + 6 {
                    return Err("invalid Unicode escape".into());
                }
                (0, at + 2)
            }
            (b'\\', Some(b'M')) if bytes.get(at + 2) == Some(&b'-') => match bytes.get(at + 3) {
                Some(byte) if version < 31 && *byte != b'\\' => (u32::from(byte | 0x80), at + 4),
                _ => return Err("too short escaped multibyte character".into()),
            },
            (b'\\', Some(next)) if next.is_ascii() => (0, at + 2),
            _ => (0, at + 1),
        };
        match u8::try_from(byte) {
            Ok(byte) if byte >= 0x80 => run.push(byte),
            _ => {
                if std::str::from_utf8(&run).is_err() {
                    break;
                }
                run.clear();
            }
        }
        at = next;
    }
    match std::str::from_utf8(&run) {
        Ok(_) => Ok(()),
        Err(error) if error.error_len().is_none() && bytes.get(at) != Some(&b'\\') => {
            Err("too short escaped multibyte character".into())
        }
        Err(_) => Err("invalid multibyte escape".into()),
    }
}

impl Pattern {
    fn new(source: &str) -> Self {
        Self {
            chars: source.chars().collect(),
            at: 0,
            captures: Captures::default(),
            has_unicode: true,
            names: Vec::new(),
            called_names: Vec::new(),
            numbers: Vec::new(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn rest_is(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(i, c)| self.chars.get(self.at + i) == Some(&c))
    }

    fn eat(&mut self, text: &str) -> bool {
        let found = self.rest_is(text);
        if found {
            self.at += text.chars().count();
        }
        found
    }

    fn skip_comment(&mut self) -> Check<()> {
        while let Some(c) = self.peek() {
            self.at += if c == '\\' { 2 } else { 1 };
            if c == ')' {
                return Ok(());
            }
        }
        Err("end pattern in group".into())
    }

    fn check(&mut self, mut extended: bool) -> Check<()> {
        let mut groups: Vec<(bool, Option<usize>)> = Vec::new();
        let mut target = false;
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                '\\' => {
                    let escaped = self.peek().ok_or(SHORT_ESCAPE)?;
                    self.at += 1;
                    match escaped {
                        'c' | 'C' | 'M' => self.escape(escaped),
                        'p' | 'P' => self.property()?,
                        'k' | 'g' => self.group_reference(escaped == 'g')?,
                        '1'..='9' => self.backreference(),
                        _ => {}
                    }
                    target = true;
                }
                '[' => {
                    self.class()?;
                    target = true;
                }
                '(' if self.eat("?#") => {
                    self.skip_comment()?;
                }
                '(' => {
                    let outer = extended;
                    let is_conditional = self.rest_is("?(");
                    if !self.eat("?") {
                        self.captures.numbered += 1;
                    } else if self.options(&mut extended)? {
                        target = false;
                        continue;
                    }
                    groups.push((outer, is_conditional.then_some(0)));
                    target = false;
                }
                ')' => {
                    (extended, _) = groups.pop().ok_or("unmatched close parenthesis")?;
                    target = true;
                }
                '|' => {
                    if let Some((_, Some(branches))) = groups.last_mut() {
                        *branches += 1;
                        if *branches > 1 {
                            return Err("invalid conditional pattern".into());
                        }
                    }
                    target = false;
                }
                '*' | '+' | '?' if !target => return Err(NO_TARGET.into()),
                '{' => {
                    if let Some((least, most)) = self.interval() {
                        if !target {
                            return Err(NO_TARGET.into());
                        }
                        if least.max(most) > MAX_REPEAT {
                            return Err("too big number for repeat range".into());
                        }
                        if least > most {
                            return Err("upper is smaller than lower in repeat range".into());
                        }
                    }
                    target = true;
                }
                '#' if extended => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                }
                c if extended && c.is_ascii_whitespace() => {}
                _ => target = true,
            }
        }
        if groups.is_empty() {
            self.check_references()
        } else {
            Err(UNFINISHED_GROUP.into())
        }
    }

    fn check_references(&self) -> Check<()> {
        if self.captures.named > 0 && !self.numbers.is_empty() {
            return Err("numbered backref/call is not allowed. (use name)".into());
        }
        for (number, is_call) in &self.numbers {
            if *number > self.captures.numbered {
                return Err(if *is_call {
                    format!("undefined group <{number}> reference").into()
                } else {
                    INVALID_NUMBER.into()
                });
            }
        }
        for called in &self.called_names {
            match self.names.iter().filter(|name| *name == called).count() {
                0 => return Err(format!("undefined name <{called}> reference").into()),
                1 => {}
                _ => return Err(format!("multiplex definition name <{called}> call").into()),
            }
        }
        Ok(())
    }

    fn interval(&self) -> Option<(usize, usize)> {
        let text: String = self.chars[self.at..]
            .iter()
            .take_while(|c| c.is_ascii_digit() || matches!(c, ',' | '}'))
            .collect();
        let (range, _) = text.split_once('}')?;
        let (least, most) = range.split_once(',').unwrap_or((range, range));
        if range == "," || range.is_empty() || most.contains(',') {
            return None;
        }
        let number = |digits: &str, default| {
            if digits.is_empty() {
                default
            } else {
                digits.parse().unwrap_or(usize::MAX)
            }
        };
        let least = number(least, 0);
        Some((least, number(most, least)))
    }

    fn property(&mut self) -> Check<()> {
        if !self.eat("{") {
            return Ok(());
        }
        self.eat("^");
        let mut name = String::new();
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                '}' if self.is_property(&name) => return Ok(()),
                '(' | ')' | '{' | '}' | '|' => break,
                c => name.push(c),
            }
        }
        Err(format!("invalid character property name {{{name}}}").into())
    }

    fn is_property(&self, name: &str) -> bool {
        let name = name.to_ascii_lowercase().replace([' ', '_', '-'], "");
        if self.has_unicode {
            PROPERTIES.lines().any(|property| property == name)
        } else {
            POSIX.contains(&name.as_str())
        }
    }

    fn backreference(&mut self) {
        let start = self.at - 1;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        let digits: String = self.chars[start..self.at].iter().collect();
        let number = digits.parse().unwrap_or(usize::MAX);
        if number <= 9 || number <= self.captures.named + self.captures.numbered {
            self.numbers.push((number, false));
        }
    }

    fn group_reference(&mut self, is_call: bool) -> Check<()> {
        let closing = match self.peek() {
            Some('<') => '>',
            Some('\'') => '\'',
            _ => return Ok(()),
        };
        self.at += 1;
        let name = self.delimited(closing)?;
        self.refer(&name, is_call)
    }

    fn refer(&mut self, name: &str, is_call: bool) -> Check<()> {
        let level = name.rfind(['+', '-']).filter(|at| *at > 0 && !is_call);
        let name = match level.map(|at| name.split_at(at)) {
            Some((_, "+" | "-")) => return Err(self.unfinished_name(name)),
            Some((base, level)) if level[1..].bytes().all(|b| b.is_ascii_digit()) => base,
            _ => name,
        };
        let digits = name.strip_prefix(['+', '-']).unwrap_or(name);
        let undefined_name = || format!("undefined name <{name}> reference").into();
        if !digits.starts_with(|c: char| c.is_ascii_digit()) {
            if is_call {
                self.called_names.push(name.to_owned());
            } else if !self.names.iter().any(|known| known == name) {
                return Err(undefined_name());
            }
            return Ok(());
        }
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid_name(name));
        }
        let number: usize = digits.parse().unwrap_or(usize::MAX);
        if number == 0 && is_call {
            return Ok(());
        }
        let opened = self.captures.named + self.captures.numbered;
        let number = match name.as_bytes()[0] {
            b'+' if is_call => opened.saturating_add(number),
            b'+' => return Err(undefined_name()),
            b'-' if number > opened => return Err(INVALID_NUMBER.into()),
            b'-' => opened + 1 - number,
            _ if number == 0 => return Err(self.unfinished_name(name)),
            _ => number,
        };
        self.numbers.push((number, is_call));
        Ok(())
    }

    fn options(&mut self, extended: &mut bool) -> Check<bool> {
        let mut on = true;
        let mut wanted = *extended;
        let start = self.at;
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                '-' => on = false,
                'x' => wanted = on,
                'i' | 'm' => {}
                'a' | 'd' | 'u' if on => {}
                ')' if self.at > start + 1 => {
                    *extended = wanted;
                    return Ok(true);
                }
                ':' => {
                    *extended = wanted;
                    return Ok(false);
                }
                '=' | '!' | '>' | '~' | '(' | '<' | '\'' if self.at == start + 1 => {
                    return self.special(c).map(|()| false);
                }
                _ => return Err("undefined group option".into()),
            }
        }
        Err("end pattern in group".into())
    }

    fn special(&mut self, opening: char) -> Check<()> {
        match opening {
            '(' => self.condition(),
            '<' if matches!(self.peek(), Some('=' | '!')) => {
                self.at += 1;
                Ok(())
            }
            '<' | '\'' => {
                self.captures.named += 1;
                let closing = if opening == '<' { '>' } else { opening };
                let name = self.delimited(closing)?;
                if name.starts_with(|c: char| c == '-' || c.is_ascii_digit()) {
                    return Err(invalid_name(&name));
                }
                self.names.push(name);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn delimited(&mut self, closing: char) -> Check<String> {
        let start = self.at;
        while let Some(c) = self.peek().filter(|c| *c != ')' || self.at == start) {
            self.at += 1;
            if c == closing {
                let name: String = self.chars[start..self.at - 1].iter().collect();
                return if name.is_empty() {
                    Err(EMPTY_NAME.into())
                } else {
                    Ok(name)
                };
            }
        }
        if self.at == start {
            Err(EMPTY_NAME.into())
        } else {
            self.at = start;
            Err(self.unfinished_name(""))
        }
    }

    fn unfinished_name(&self, read: &str) -> Cow<'static, str> {
        let from = self.at
            - if read.is_empty() {
                0
            } else {
                read.chars().count() + 1
            };
        let name: String = self.chars[from..].iter().collect();
        invalid_name(&name)
    }

    fn condition(&mut self) -> Check<()> {
        let start = self.at;
        if self.eat("<") {
            let name = self.delimited('>')?;
            self.refer(&name, false)?;
        } else if self.eat("'") {
            let name = self.delimited('\'')?;
            self.refer(&name, false)?;
        } else {
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.at += 1;
            }
            let number: String = self.chars[start..self.at].iter().collect();
            if !number.is_empty() {
                self.refer(&number, false)?;
            }
        }
        if self.at > start && self.eat(")") {
            Ok(())
        } else {
            Err("invalid conditional pattern".into())
        }
    }

    fn class(&mut self) -> Check<()> {
        self.eat("^");
        let mut last = Last::Start;
        if self.peek() == Some(']') {
            if !self.chars[self.at + 1..].contains(&']') {
                return Err("empty char-class".into());
            }
            self.at += 1;
            last = Last::Value(Some(u32::from(']')));
        }
        loop {
            let c = self.peek().ok_or(PREMATURE_CLASS)?;
            self.at += 1;
            let closes = self.peek() == Some(']') || self.rest_is("&&");
            last = match c {
                ']' => return Ok(()),
                '&' if self.eat("&") => Last::Start,
                '-' if !closes && matches!(last, Last::Value(_)) => match last {
                    Last::Value(code) => Last::From(code),
                    _ => last,
                },
                '-' if !closes && matches!(last, Last::Set) => return Err(UNMATCHED_RANGE.into()),
                _ => match (last, self.item(c)?) {
                    (Last::From(Some(from)), Item::Value(Some(to))) if from > to => {
                        return Err("empty range in char class".into());
                    }
                    (Last::From(_), Item::Value(_)) => Last::Range,
                    (Last::From(_), Item::Set) if c != '[' || self.rest_is(":") => {
                        return Err("char-class value at end of range".into());
                    }
                    (_, Item::Value(code)) => Last::Value(code),
                    (_, Item::Set) if c == '[' && self.chars[self.at - 2] != ':' => Last::Range,
                    (_, Item::Set) => Last::Set,
                },
            };
        }
    }

    fn item(&mut self, c: char) -> Check<Item> {
        match c {
            '[' => {
                let name: String = self.chars[self.at..]
                    .iter()
                    .skip(1)
                    .skip_while(|c| **c == '^')
                    .take_while(|c| c.is_ascii_alphabetic())
                    .collect();
                let negated = self.rest_is(":^");
                if self.eat(&format!(":{}{name}:]", if negated { "^" } else { "" })) {
                    if !POSIX.contains(&name.as_str()) {
                        return Err("invalid POSIX bracket type".into());
                    }
                } else {
                    self.class()?;
                }
                Ok(Item::Set)
            }
            '\\' => {
                let escaped = self.peek().ok_or(PREMATURE_CLASS)?;
                self.at += 1;
                Ok(match escaped {
                    'w' | 'W' | 'd' | 'D' | 's' | 'S' | 'h' | 'H' => Item::Set,
                    'p' | 'P' if self.peek() == Some('{') => {
                        self.property()?;
                        Item::Set
                    }
                    'x' | 'u' | 'c' | 'C' | 'M' | '0'..='9' => {
                        self.escape(escaped);
                        Item::Value(None)
                    }
                    c if c.is_ascii_alphabetic() => Item::Value(None),
                    c => Item::Value(Some(u32::from(c))),
                })
            }
            c => Ok(Item::Value(Some(u32::from(c)))),
        }
    }

    fn escape(&mut self, kind: char) {
        match kind {
            'u' if self.peek() == Some('{') => {
                while self.peek().is_some_and(|c| c != '}') {
                    self.at += 1;
                }
                self.at += 1;
            }
            'c' | 'C' | 'M' => {
                if kind != 'c' {
                    self.eat("-");
                }
                let next = self.peek();
                self.at += 1;
                if next == Some('\\')
                    && let Some(kind) = self.peek()
                {
                    self.at += 1;
                    self.escape(kind);
                }
            }
            'x' | 'u' | '0'..='9' => {
                let (most, radix) = match kind {
                    'x' => (2, 16),
                    'u' => (4, 16),
                    _ => (2, 8),
                };
                for _ in 0..most {
                    if self.peek().is_some_and(|c| c.is_digit(radix)) {
                        self.at += 1;
                    }
                }
            }
            _ => {}
        }
        self.at = self.at.min(self.chars.len());
    }
}

#[cfg(test)]
mod tests {
    use super::{Captures, captures, check};

    const VALID: [&str; 58] = [
        r"(?-)a",
        r"(?<a b>c)",
        r"(?<)>c)",
        r"(?<a\>b)",
        r"(a)(?(1)b|c)",
        r"(?<a>b)(?(<a>)c|d)",
        r"[\w-]",
        r"[\s\-\:]",
        r"[a-c-e]",
        r"[--a]",
        r"[a-]",
        r"[-a]",
        r"[]a]",
        r"[a[b-]]",
        r"[a]]",
        r"[a-[b]]",
        r"[[b]-a]",
        r"[a-&&b]",
        r"[&&]",
        r"[a&&b]",
        r"a**",
        r"a+++",
        r"a{2}{3}",
        r"a{,}",
        r"a{,3}",
        r"{",
        r"}",
        r"^*",
        r"$*",
        r"\b*",
        r"(?=a)*",
        r"(?i:a)*",
        r"\p{Alpha}",
        r"(?~a)",
        r"\R*",
        r"\X*",
        r"\K*",
        r"\G*",
        r"\A*",
        r"\z+",
        r"(?a)b",
        r"\\",
        r"(?<=a|bc)",
        r"(?<=a{2})",
        r"(?'a'b)",
        r"(?u)a",
        r"a??",
        r"\xe3\x81\x82",
        r"(?mix-imx:a)",
        r"(?<a>b)(c)\k<a>",
        r"(?<a>b)(?<a>c)\k<a>",
        r"(a)\k<-1>",
        r"\N",
        r"\h",
        r"[\R]",
        r"[\b]",
        r"\o",
        r"#{",
    ];
    const INVALID: [&str; 53] = [
        r"(?)a",
        r"(?<>a)",
        r"(?''a)",
        r"(?<1>a)",
        r"(?<-a>b)",
        r"(?<a)b>",
        r"(a)(?()b|c)",
        r"(a)(?(x)b|c)",
        r"(a)(?(<1)b|c)",
        r"[\s-\:]",
        r"[\s-:]",
        r"[\s-a]",
        r"[\w\s-\:]",
        r"[\w\s-\\:]",
        r"[\w-\:a]",
        r"[a-\w]",
        r"[a-\d]",
        r"[\w-\d]",
        r"[\w-a-c]",
        r"[]",
        r"[a",
        r"[z-a]",
        r"[[:foo:]]",
        r"[[:alpha:]-a]",
        r"{2}",
        r"(",
        r")",
        r"a)",
        r"(?:*)",
        r"(*)",
        r"(?i)*",
        r"(|*)",
        r"|*",
        r"a|*",
        r"(?#c)*",
        r"(?z)",
        r"(?<a",
        r"\",
        r"[\]",
        r"(?",
        r"(?<",
        r"(?#",
        r"(?>a",
        r"?",
        r"\xff",
        r"[\xff]",
        r"\xe3\x81",
        r"\xe3a",
        r"\377",
        r"\200",
        r"[\x00-\xff]",
        r"[\x0-\xff]",
        r"[a-\xff]",
    ];

    #[test]
    fn verdicts_match_onigmo() {
        for pattern in VALID {
            assert_eq!(check(pattern, "", false, 34), Ok(()), "{pattern}");
        }
        for pattern in INVALID {
            assert!(check(pattern, "", false, 34).is_err(), "{pattern}");
        }
    }

    #[test]
    fn options_change_the_verdict() {
        assert!(check("a # (", "x", false, 34).is_ok());
        assert!(check("a # (", "", false, 34).is_err());
        assert!(check(r"\xff", "n", false, 34).is_ok());
        assert!(check("\u{3042}", "n", false, 34).is_err());
        assert!(check(r"\\u00e9", "n", false, 34).is_ok());
        assert!(check(r"\u0041", "n", false, 34).is_ok());
        assert!(check(r"\u00e9", "n", false, 34).is_err());
        assert!(check(r"\u00e9", "n", false, 27).is_ok());
        assert!(check(r"\xff", "", true, 34).is_ok());
        assert!(check(r"\xff\u{41 e9}", "", true, 34).is_err());
        assert!(check(r"\xff", "u", true, 34).is_err());
    }

    #[test]
    fn captures_are_counted() {
        for (pattern, extended, named, numbered) in [
            (r"(a)(?<b>c)(?:d)\((e|(f))", false, 1, 3),
            (
                r"(?'a'b)(?=c)(?<!d)(?<=e)(?i)(?~f)(?>g)[(](?#(h)",
                false,
                1,
                0,
            ),
            ("(a) # (b)\n(c)", true, 0, 2),
            ("(a) # (b)\n(c)", false, 0, 3),
        ] {
            assert_eq!(
                captures(pattern, extended),
                Captures { named, numbered },
                "{pattern}"
            );
        }
    }
}
