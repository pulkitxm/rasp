use super::go::{is_printable, quote, quote_char};
use super::scanner::Scanner;

const REF_CHARACTERS: &str = "ref name cannot contain spaces, ~, ^, :, [, ?, *";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fault {
    pub(crate) message: String,
    pub(crate) column: usize,
}

struct Validator<'a> {
    is_ref: bool,
    repeatable: bool,
    faults: Vec<Fault>,
    scanner: Scanner<'a>,
}

const fn column_of(line: usize, column: usize) -> usize {
    if line > 1 {
        0
    } else {
        column.saturating_sub(1)
    }
}

impl Validator<'_> {
    fn check_nul(&mut self) {
        if let Some(position) = self.scanner.take_nul() {
            self.faults.push(Fault {
                message: format!(
                    "error while scanning glob pattern {}: invalid character NUL",
                    quote(self.scanner.source)
                ),
                column: column_of(position.line, position.column),
            });
        }
    }

    fn next(&mut self) -> Option<char> {
        let c = self.scanner.next();
        self.check_nul();
        c
    }

    fn peek(&mut self) -> Option<char> {
        let c = self.scanner.peek();
        self.check_nul();
        c
    }

    fn fail(&mut self, message: String) {
        let position = self.scanner.position();
        self.faults.push(Fault {
            message,
            column: column_of(position.line, position.column),
        });
    }

    fn unexpected(&mut self, c: Option<char>, place: &str, reason: &str) {
        let what = c.map_or_else(
            || "unexpected EOF".to_owned(),
            |c| format!("unexpected character {}", quote_char(c)),
        );
        let place = if place.is_empty() {
            String::new()
        } else {
            format!(" while checking {place}")
        };
        self.fail(format!("invalid glob pattern. {what}{place}. {reason}"));
    }

    fn invalid_ref(&mut self, c: Option<char>, reason: &str) {
        let c = c.unwrap_or(char::REPLACEMENT_CHARACTER);
        let shown = if is_printable(c) {
            format!("'{c}'")
        } else {
            quote_char(c)
        };
        self.fail(format!(
            "character {shown} is invalid for branch and tag names. {reason}. see `man git-check-ref-format` for more details. note that regular expression is unavailable"
        ));
    }

    fn escape(&mut self) -> Option<char> {
        match self.peek() {
            Some('[' | '?' | '*') => {
                let escaped = self.next();
                if self.is_ref {
                    let following = self.peek();
                    self.invalid_ref(following, REF_CHARACTERS);
                }
                escaped
            }
            Some('+' | '\\' | '!') => self.next(),
            _ if self.is_ref => {
                self.invalid_ref(
                    Some('\\'),
                    "only special characters [, ?, +, *, \\, ! can be escaped with \\",
                );
                self.next()
            }
            _ => Some('\\'),
        }
    }

    fn class(&mut self) -> Option<char> {
        if self.peek() == Some(']') {
            _ = self.next();
            self.unexpected(
                Some(']'),
                "content of character match []",
                "character match must not be empty",
            );
            return Some(']');
        }
        let mut length = 0;
        let last = loop {
            let c = self.next();
            let Some(start) = c else {
                self.unexpected(None, "end of character match []", "missing ]");
                return None;
            };
            if start == ']' {
                break c;
            }
            if self.peek() != Some('-') {
                length += 1;
                continue;
            }
            length += 2;
            _ = self.next();
            match self.peek() {
                Some(']') => {
                    let close = self.next();
                    self.unexpected(close, "character range in []", "end of range is missing");
                    break close;
                }
                Some(end) => {
                    _ = self.next();
                    if start > end {
                        let reason = format!(
                            "start of range {} ({}) is larger than end of range {} ({})",
                            quote_char(start),
                            u32::from(start),
                            quote_char(end),
                            u32::from(end)
                        );
                        self.unexpected(Some(end), "character range in []", &reason);
                    }
                }
                None => {}
            }
        };
        if length == 1 {
            self.unexpected(
                last,
                "character match []",
                "character match with single character is useless. simply use x instead of [x]",
            );
        }
        last
    }

    fn step(&mut self) -> bool {
        let mut c = self.next();
        let mut repeatable = true;
        match c {
            Some('\\') => c = self.escape(),
            Some(special @ ('?' | '+')) => {
                if !self.repeatable {
                    let place = if special == '?' {
                        "special character ? (zero or one)"
                    } else {
                        "special character + (one or more)"
                    };
                    self.unexpected(
                        c,
                        place,
                        "the preceding character must not be special character",
                    );
                }
                repeatable = false;
            }
            Some('*') => repeatable = false,
            Some('[') => {
                c = self.class();
                if c.is_none() {
                    return false;
                }
            }
            Some('\r' | '\n') => {
                if c == Some('\r') && self.peek() == Some('\n') {
                    c = self.next();
                }
                self.unexpected(c, "", "newline cannot be contained");
            }
            Some(' ' | '\t' | '~' | '^' | ':') if self.is_ref => {
                self.invalid_ref(c, REF_CHARACTERS);
            }
            _ => {}
        }
        self.repeatable = repeatable;
        if self.peek().is_some() {
            return true;
        }
        if self.is_ref && matches!(c, Some('/' | '.')) {
            self.invalid_ref(c, "ref name must not end with / and .");
        }
        false
    }

    fn run(&mut self) {
        match self.peek() {
            None => return self.fail("glob pattern cannot be empty".to_owned()),
            Some('/') if self.is_ref => {
                _ = self.next();
                self.invalid_ref(Some('/'), "ref name must not start with /");
                self.repeatable = true;
            }
            Some('!') => {
                _ = self.next();
                if self.peek().is_none() {
                    return self.unexpected(
                        Some('!'),
                        "! at first character (negate pattern)",
                        "at least one character must follow !",
                    );
                }
            }
            _ => {}
        }
        while self.step() {}
    }
}

fn validate(pattern: &str, is_ref: bool) -> Vec<Fault> {
    let mut validator = Validator {
        is_ref,
        repeatable: false,
        faults: Vec::new(),
        scanner: Scanner::new(pattern),
    };
    validator.run();
    validator.faults
}

pub(crate) fn validate_ref(pattern: &str) -> Vec<Fault> {
    validate(pattern, true)
}

pub(crate) fn validate_path(pattern: &str) -> Vec<Fault> {
    let trimmed = pattern.trim();
    let mut faults = Vec::new();
    let mut fail = |message: &str| {
        faults.push(Fault {
            message: message.to_owned(),
            column: 0,
        });
    };
    if pattern != trimmed {
        fail("leading and trailing spaces are not allowed in glob path");
    }
    let path = trimmed.strip_prefix('!').unwrap_or(trimmed);
    if matches!(path, "." | "..") || path.starts_with("./") || path.starts_with("../") {
        fail("'.' and '..' are not allowed in glob path");
    }
    if faults.is_empty() {
        faults = validate(pattern, false);
    }
    faults
}

#[derive(Debug)]
enum Part {
    Any,
    One,
    Class(bool, Vec<(char, char)>),
    Literal(char),
}

fn class_char(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<char> {
    match chars.next()? {
        '-' | ']' => None,
        '\\' => chars.next(),
        c => Some(c),
    }
}

fn label_parts(pattern: &str) -> Option<Vec<Part>> {
    let mut parts = Vec::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        parts.push(match c {
            '*' => Part::Any,
            '?' => Part::One,
            '\\' => Part::Literal(chars.next()?),
            '[' => {
                let negated = chars.next_if_eq(&'^').is_some();
                let mut ranges = Vec::new();
                while ranges.is_empty() || chars.peek() != Some(&']') {
                    let low = class_char(&mut chars)?;
                    let high = if chars.next_if_eq(&'-').is_some() {
                        class_char(&mut chars)?
                    } else {
                        low
                    };
                    ranges.push((low, high));
                    _ = chars.peek()?;
                }
                _ = chars.next();
                Part::Class(negated, ranges)
            }
            c => Part::Literal(c),
        });
    }
    Some(parts)
}

pub(crate) fn match_label(pattern: &str, label: &str) -> Option<bool> {
    let parts = label_parts(pattern)?;
    let mut reached = vec![true];
    reached.resize(parts.len() + 1, false);
    let open_stars = |reached: &mut Vec<bool>| {
        for index in 0..parts.len() {
            let here = reached.get(index).copied().unwrap_or(false);
            if here
                && matches!(parts.get(index), Some(Part::Any))
                && let Some(next) = reached.get_mut(index + 1)
            {
                *next = true;
            }
        }
    };
    open_stars(&mut reached);
    for c in label.chars() {
        let mut next = vec![false; parts.len() + 1];
        for ((index, part), _) in parts.iter().enumerate().zip(&reached).filter(|(_, r)| **r) {
            let (accepts, stays) = match part {
                Part::Any => (c != '/', true),
                Part::One => (c != '/', false),
                Part::Class(negated, ranges) => (
                    ranges.iter().any(|(low, high)| (low..=high).contains(&&c)) != *negated,
                    false,
                ),
                Part::Literal(literal) => (*literal == c, false),
            };
            if accepts && let Some(slot) = next.get_mut(index + usize::from(!stays)) {
                *slot = true;
            }
        }
        open_stars(&mut next);
        reached = next;
    }
    Some(reached.last().copied().unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(match_label("linux-*-[0-9]?", "linux-arm-64"), Some(true));
        assert_eq!(match_label("linux-[^a-f]", "linux-b"), Some(false));
        assert_eq!(match_label("*", "a/b"), Some(false));
        assert_eq!(match_label("[a", "x"), None);
        assert_eq!(match_label("a\\*", "a*"), Some(true));
    }

    #[test]
    fn patterns() {
        assert_eq!(validate_ref("release/v[0-9]+.x"), []);
        assert_eq!(validate_path("!src/**/*.rs"), []);
        let faults = validate_ref("v1 beta");
        assert_eq!(faults.first().map(|f| f.column), Some(3));
        assert_eq!(validate_path("./src").first().map(|f| f.column), Some(0));
    }
}
