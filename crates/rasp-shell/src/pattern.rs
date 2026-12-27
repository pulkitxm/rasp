use std::fmt::Write as _;

use regex::Regex;

const MAX_RANGE: i64 = 100_000;
const CLASSES: &[&str] = &[
    "alnum", "alpha", "ascii", "blank", "cntrl", "digit", "graph", "lower", "print", "punct",
    "space", "upper", "word", "xdigit",
];

struct Translator<'p> {
    rest: &'p str,
    out: String,
    closing: Vec<usize>,
}

pub(crate) fn to_regex(glob: &str) -> Result<Regex, String> {
    let glob = match glob.find('/') {
        Some(0) => glob.get(1..).unwrap_or_default().to_owned(),
        Some(_) => glob.to_owned(),
        None => format!("**/{glob}"),
    };
    let mut translator = Translator {
        rest: &glob,
        out: String::from("(?s)^"),
        closing: Vec::new(),
    };
    while let Some(c) = translator.take() {
        translator.translate(c)?;
    }
    translator.out.push('$');
    Regex::new(&translator.out).map_err(|_| "not a valid pattern".to_owned())
}

impl Translator<'_> {
    fn take(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let c = chars.next()?;
        self.rest = chars.as_str();
        Some(c)
    }

    fn strip(&mut self, prefix: &str) -> bool {
        let stripped = self.rest.strip_prefix(prefix);
        self.rest = stripped.unwrap_or(self.rest);
        stripped.is_some()
    }

    fn literal(&mut self, c: char) {
        self.out
            .push_str(&regex::escape(c.encode_utf8(&mut [0; 4])));
    }

    fn translate(&mut self, c: char) -> Result<(), String> {
        match c {
            '*' if self.strip("*/") => self.out.push_str("(.*/|)"),
            '*' if self.strip("*") => self.out.push_str(".*"),
            '*' => self.out.push_str("[^/]*"),
            '?' => self.out.push_str("[^/]"),
            '\\' => {
                let c = self.take().ok_or("a backslash ends the pattern")?;
                self.literal(c);
            }
            '[' => return self.bracket(),
            '{' => return self.brace(),
            ',' if !self.closing.is_empty() => self.out.push('|'),
            '}' if self.closing.last() == Some(&self.rest.len()) => {
                _ = self.closing.pop();
                self.out.push(')');
            }
            _ => self.literal(c),
        }
        Ok(())
    }

    fn bracket(&mut self) -> Result<(), String> {
        const UNCLOSED: &str = "`[` was not matched with a closing `]`";
        if self.rest.starts_with("[.") || self.rest.starts_with("[=") {
            return Err("collating features are not available".to_owned());
        }
        if let Some(rest) = self.rest.strip_prefix("[:") {
            let (name, after) = rest.split_once(":]]").ok_or(UNCLOSED)?;
            if !CLASSES.contains(&name) {
                return Err(format!("invalid character class {name}"));
            }
            _ = write!(self.out, "[[:{name}:]]");
            self.rest = after;
            return Ok(());
        }
        if self
            .rest
            .find(['/', ']'])
            .is_some_and(|at| self.rest.get(at..).is_some_and(|at| at.starts_with('/')))
        {
            self.out.push_str("\\[");
            return Ok(());
        }
        self.out.push('[');
        if self.strip("!") || self.strip("^") {
            self.out.push('^');
        }
        if self.strip("]") {
            self.out.push_str("\\]");
        }
        while let Some(c) = self.take() {
            match c {
                ']' => {
                    self.out.push(']');
                    return Ok(());
                }
                '\\' => {
                    let c = self.take().ok_or(UNCLOSED)?;
                    if c.is_ascii_alphanumeric() {
                        self.out.push('\\');
                        self.out.push(c);
                    } else {
                        self.literal(c);
                    }
                }
                '-' => self.out.push('-'),
                _ => self.literal(c),
            }
        }
        Err(UNCLOSED.to_owned())
    }

    fn list_end(&self) -> Option<usize> {
        let mut depth = 1;
        let mut commas = false;
        let mut chars = self.rest.char_indices();
        while let Some((at, c)) = chars.next() {
            match c {
                '{' => depth += 1,
                ',' => commas = true,
                '\\' => _ = chars.next(),
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return commas.then(|| self.rest.len() - at - 1);
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn brace(&mut self) -> Result<(), String> {
        if let Some(end) = self.list_end() {
            self.closing.push(end);
            self.out.push_str("(?:");
            return Ok(());
        }
        let range = self.rest.split_once('}').and_then(|(range, after)| {
            let (start, end) = range.split_once("..")?;
            Some((start.parse::<i64>().ok()?, end.parse::<i64>().ok()?, after))
        });
        let Some((start, end, after)) = range else {
            self.literal('{');
            return Ok(());
        };
        if start > end || end.saturating_sub(start) > MAX_RANGE {
            return Err("invalid number range".to_owned());
        }
        let numbers: Vec<String> = (start..=end).map(|number| number.to_string()).collect();
        _ = write!(self.out, "(?:{})", numbers.join("|"));
        self.rest = after;
        Ok(())
    }
}
