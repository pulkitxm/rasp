use std::collections::BTreeMap;
use std::fmt;

use hashbrown::HashSet;
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::init::DialectKind;

use super::lexer::{Kind, Lexer, Syntax, Token};

#[derive(Debug, Clone, Default)]
pub(super) struct Changes {
    added: BTreeMap<String, usize>,
    removed: BTreeMap<String, usize>,
}

impl Changes {
    fn count(tokens: &mut BTreeMap<String, usize>, dialect: DialectKind, text: &str) {
        for syntax in Syntax::readings(dialect).into_iter().take(1) {
            for token in Lexer::new(text, syntax) {
                *tokens.entry(token.text.to_lowercase()).or_default() += 1;
            }
        }
    }

    pub(super) fn add(&mut self, dialect: DialectKind, text: &str) {
        Self::count(&mut self.added, dialect, text);
    }

    pub(super) fn remove(&mut self, dialect: DialectKind, text: &str) {
        Self::count(&mut self.removed, dialect, text);
    }

    fn touch(&self, text: &str) -> bool {
        !(self.added.is_empty() && self.removed.is_empty()) && {
            let text = text.to_lowercase();
            self.added.contains_key(&text) || self.removed.contains_key(&text)
        }
    }

    fn explain(&self, before: &BTreeMap<String, usize>, after: &BTreeMap<String, usize>) -> bool {
        self.added.keys().chain(self.removed.keys()).all(|text| {
            let count = |tokens: &BTreeMap<String, usize>| tokens.get(text).copied().unwrap_or(0);
            let most = count(before) + count(&self.added);
            let least = count(before).saturating_sub(count(&self.removed));
            (least..=most).contains(&count(after))
        })
    }
}

pub(super) struct Allowed<'a> {
    pub(super) dialect: &'a Dialect,
    pub(super) any_case: bool,
    pub(super) comments_leave_statements: bool,
    pub(super) changes: Changes,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Difference {
    line: usize,
    before: Option<String>,
    after: Option<String>,
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = self.line;
        match (&self.before, &self.after) {
            (Some(before), Some(after)) => {
                write!(f, "line {line}: `{before}` would become `{after}`")
            }
            (Some(before), None) => write!(f, "line {line}: `{before}` would be lost"),
            (None, Some(after)) => write!(f, "line {line}: `{after}` would appear"),
            (None, None) => write!(f, "line {line}: the text would change"),
        }
    }
}

fn shown(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    let mut short: String = line.chars().take(60).collect();
    if short.len() < text.trim().len() {
        short.push_str("...");
    }
    short
}

fn difference(source: &str, before: Option<Token<'_>>, after: Option<Token<'_>>) -> Difference {
    let place = before.map_or(source.len(), |token| token.start);
    let head = source.as_bytes().get(..place).unwrap_or_default();
    Difference {
        line: memchr::memchr_iter(b'\n', head).count() + 1,
        before: before.map(|token| shown(token.text)),
        after: after.map(|token| shown(token.text)),
    }
}

pub(super) fn compare(before: &str, after: &str, allowed: &Allowed<'_>) -> Result<(), Difference> {
    let keywords = Keywords::new(allowed.dialect);
    let mut readings = Syntax::readings(allowed.dialect.name());
    if !before.contains('\\') {
        readings.truncate(1);
    }
    let whole = |syntax: &Syntax| Lexer::new(before, *syntax).all(|token| token.complete);
    if readings.len() > 1 && readings.iter().any(whole) {
        readings.retain(whole);
    } else {
        readings.truncate(1);
    }
    readings
        .into_iter()
        .try_for_each(|syntax| compare_reading(before, after, syntax, allowed, &keywords))
}

const KEYWORD_SETS: &[&str] = &[
    "reserved_keywords",
    "unreserved_keywords",
    "future_reserved_keywords",
    "datetime_units",
    "extended_datetime_units",
    "date_part_function_name",
    "bare_functions",
];

const KEYWORDS: &[&str] = &[
    "TRUE",
    "FALSE",
    "NULL",
    "UNKNOWN",
    "MERGE",
    "USING",
    "OUTPUT",
    "RETURN",
    "RETURNS",
    "MODIFY",
    "VALUE",
    "WINDOW",
    "WITHIN",
    "PARTITION",
    "MONTH",
    "YEAR",
    "DAY",
    "WEEK",
    "HOUR",
    "MINUTE",
    "MINUTES",
    "SECOND",
    "MILLENNIUM",
    "WK",
    "RUN",
];

const SEQUENCE_KEYWORDS: &[&str] = &["nextval", "currval"];

struct Keywords(Vec<HashSet<&'static str>>);

impl Keywords {
    fn new(dialect: &Dialect) -> Self {
        Self(KEYWORD_SETS.iter().map(|name| dialect.sets(name)).collect())
    }

    fn contain(&self, word: &str) -> bool {
        let word = word.to_uppercase();
        self.0.iter().any(|set| set.contains(word.as_str())) || KEYWORDS.contains(&word.as_str())
    }
}

struct Side<'a> {
    text: &'a str,
    lexer: Lexer<'a>,
    comments: Vec<Token<'a>>,
    touched: BTreeMap<String, usize>,
    end: usize,
    string: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gap {
    None,
    Space,
    Line,
}

struct Step<'a> {
    token: Token<'a>,
    gap: Gap,
    after_string: bool,
    boundary: bool,
}

impl<'a> Side<'a> {
    const fn new(text: &'a str, syntax: Syntax) -> Self {
        Self {
            text,
            lexer: Lexer::new(text, syntax),
            comments: Vec::new(),
            touched: BTreeMap::new(),
            end: 0,
            string: false,
        }
    }

    fn step(&mut self, changes: &Changes) -> Option<Step<'a>> {
        loop {
            let token = self.lexer.next()?;
            if token.kind == Kind::Comment {
                self.comments.push(token);
                continue;
            }
            let gap = self.text.get(self.end..token.start).unwrap_or("");
            let string = token.kind == Kind::Quoted && token.text.starts_with('\'');
            let step = Step {
                token,
                gap: if gap.is_empty() {
                    Gap::None
                } else if gap.contains(['\n', '\r']) {
                    Gap::Line
                } else {
                    Gap::Space
                },
                after_string: self.string && string,
                boundary: self.lexer.between_statements(),
            };
            self.end = token.start + token.text.len();
            self.string = string;
            if changes.touch(token.text) {
                *self.touched.entry(token.text.to_lowercase()).or_default() += 1;
                continue;
            }
            return Some(step);
        }
    }
}

const CALLS: &[&str] = &[
    "adddate",
    "bit_and",
    "bit_or",
    "bit_xor",
    "cast",
    "count",
    "curdate",
    "curtime",
    "date_add",
    "date_sub",
    "extract",
    "group_concat",
    "max",
    "mid",
    "min",
    "now",
    "position",
    "session_user",
    "std",
    "stddev",
    "stddev_pop",
    "stddev_samp",
    "subdate",
    "substr",
    "substring",
    "sum",
    "sysdate",
    "system_user",
    "trim",
    "var_pop",
    "var_samp",
    "variance",
];

fn compare_reading(
    before: &str,
    after: &str,
    syntax: Syntax,
    allowed: &Allowed<'_>,
    keywords: &Keywords,
) -> Result<(), Difference> {
    let mut old = Side::new(before, syntax);
    let mut new = Side::new(after, syntax);
    let mut call = false;
    loop {
        let (left, right) = (old.step(&allowed.changes), new.step(&allowed.changes));
        let (Some(left), Some(right)) = (&left, &right) else {
            if left.is_none() && right.is_none() {
                break;
            }
            return Err(difference(
                before,
                left.map(|step| step.token),
                right.map(|step| step.token),
            ));
        };
        let same = same_token(&left.token, &right.token, allowed, keywords)
            && !(left.after_string
                && right.after_string
                && left.gap == Gap::Line
                && right.gap != Gap::Line)
            && !(call && left.token.text == "(" && left.gap == Gap::None && right.gap != Gap::None);
        if !same {
            return Err(difference(before, Some(left.token), Some(right.token)));
        }
        call = syntax.calls_need_brackets()
            && left.token.kind == Kind::Word
            && CALLS
                .iter()
                .any(|name| left.token.text.eq_ignore_ascii_case(name));
        if left.boundary && !allowed.comments_leave_statements {
            same_comments(before, &mut old.comments, &mut new.comments)?;
        }
    }
    same_comments(before, &mut old.comments, &mut new.comments)?;
    if allowed.changes.explain(&old.touched, &new.touched) {
        Ok(())
    } else {
        Err(Difference {
            line: 1,
            before: None,
            after: None,
        })
    }
}

fn same_token(
    left: &Token<'_>,
    right: &Token<'_>,
    allowed: &Allowed<'_>,
    keywords: &Keywords,
) -> bool {
    if left.kind != right.kind {
        return false;
    }
    if left.text == right.text {
        return true;
    }
    match left.kind {
        Kind::Word => {
            left.text.to_lowercase() == right.text.to_lowercase()
                && (allowed.any_case
                    || if left.member {
                        SEQUENCE_KEYWORDS
                            .iter()
                            .any(|name| left.text.eq_ignore_ascii_case(name))
                    } else {
                        keywords.contain(left.text)
                    })
        }
        Kind::Raw if left.text.starts_with("/*+") => tightened(left.text) == tightened(right.text),
        Kind::Raw => {
            let word = left.text.split_whitespace().next().unwrap_or("");
            word.eq_ignore_ascii_case("go") && left.text.eq_ignore_ascii_case(right.text)
        }
        Kind::Quoted if left.text.starts_with(':') => {
            [":new", ":old"]
                .iter()
                .any(|name| left.text.eq_ignore_ascii_case(name))
                && left.text.eq_ignore_ascii_case(right.text)
        }
        Kind::Quoted => ["{{", "{%", "{#"].iter().any(|open| {
            left.text.contains(open)
                && without_tag_padding(left.text) == without_tag_padding(right.text)
        }),
        _ => false,
    }
}

fn tightened(text: &str) -> String {
    let word = |letter: char| letter.is_alphanumeric() || letter == '_';
    let mut out = String::with_capacity(text.len());
    let mut spaced = false;
    for letter in text.chars() {
        if letter.is_whitespace() {
            spaced = true;
            continue;
        }
        if spaced && word(letter) && out.ends_with(word) {
            out.push(' ');
        }
        spaced = false;
        out.push(letter);
    }
    out
}

fn without_tag_padding(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = ["{{", "{%", "{#"]
        .iter()
        .filter_map(|open| rest.find(open))
        .min()
    {
        let (head, tag) = rest.split_at(open + 2);
        let close = ["}}", "%}", "#}"]
            .iter()
            .filter_map(|close| tag.find(close))
            .min()
            .unwrap_or(tag.len());
        let (body, tail) = tag.split_at(close);
        out.push_str(head);
        out.push_str(body.trim());
        rest = tail;
    }
    out.push_str(rest);
    out
}

fn lines<'a>(comment: &Token<'a>) -> impl Iterator<Item = &'a str> + use<'a> {
    comment
        .text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
}

fn same_comments(
    source: &str,
    before: &mut Vec<Token<'_>>,
    after: &mut Vec<Token<'_>>,
) -> Result<(), Difference> {
    let in_order = before.len() == after.len()
        && before
            .iter()
            .zip(after.iter())
            .all(|(left, right)| left.text == right.text || lines(left).eq(lines(right)));
    if !in_order {
        let mut left = before.clone();
        let mut right = after.clone();
        left.sort_by(|a, b| lines(a).cmp(lines(b)));
        right.sort_by(|a, b| lines(a).cmp(lines(b)));
        let mut others = right.iter();
        for comment in &left {
            match others.next() {
                Some(other) if lines(comment).eq(lines(other)) => {}
                other => return Err(difference(source, Some(*comment), other.copied())),
            }
        }
        if let Some(other) = others.next() {
            return Err(difference(source, before.first().copied(), Some(*other)));
        }
    }
    before.clear();
    after.clear();
    Ok(())
}

#[cfg(test)]
mod tests;
