use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use hashbrown::HashSet;
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::init::DialectKind;

use super::lexer::{Kind, Lexer, NESTED_TYPES, Syntax, Token};

#[derive(Debug, Clone, Default)]
pub(super) struct Changes {
    added: BTreeMap<String, usize>,
    removed: BTreeMap<String, usize>,
}

fn key(text: &str) -> String {
    text.replace("\r\n", "\n").to_lowercase()
}

impl Changes {
    fn count(tokens: &mut BTreeMap<String, usize>, dialect: DialectKind, text: &str) {
        for token in Lexer::new(text, Syntax::new(dialect, false)) {
            *tokens.entry(key(token.text)).or_default() += 1;
        }
    }

    pub(super) fn add(&mut self, dialect: DialectKind, text: &str) {
        Self::count(&mut self.added, dialect, text);
    }

    pub(super) fn remove(&mut self, dialect: DialectKind, text: &str) {
        Self::count(&mut self.removed, dialect, text);
    }

    fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Case {
    Keywords,
    Calls,
    Any,
}

pub(super) struct Allowed<'a> {
    pub(super) dialect: &'a Dialect,
    pub(super) case: Case,
    pub(super) comments_leave_statements: bool,
    pub(super) placeholders: bool,
    pub(super) changes: Changes,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Difference {
    line: usize,
    before: Option<String>,
    after: Option<String>,
}

impl Difference {
    pub(super) const fn later(mut self, lines: usize) -> Self {
        self.line += lines;
        self
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = self.line;
        match (&self.before, &self.after) {
            (Some(before), Some(after)) if before == after => {
                write!(f, "line {line}: `{before}` would move to another place")
            }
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
    let mut short = String::new();
    for letter in line.chars().take(60) {
        if letter.is_whitespace() && letter != ' ' {
            short.extend(letter.escape_unicode());
        } else {
            short.push(letter);
        }
    }
    if line.chars().nth(60).is_some() || line.len() < text.trim().len() {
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
    let mut readings = Syntax::readings(allowed.dialect.name(), allowed.placeholders);
    if !before.contains('\\') {
        readings.truncate(1);
    }
    if readings.len() > 1 {
        let clear: Vec<_> = readings
            .iter()
            .copied()
            .filter(|syntax| reads_clearly(before, *syntax))
            .collect();
        if clear.is_empty() {
            readings.truncate(1);
        } else {
            readings = clear;
        }
    }
    readings
        .into_iter()
        .try_for_each(|syntax| compare_reading(before, after, syntax, allowed, &keywords))
}

fn reads_clearly(text: &str, syntax: Syntax) -> bool {
    Lexer::new(text, syntax).all(|token| {
        let next = text
            .get(token.start + token.text.len()..)
            .and_then(|rest| rest.chars().next());
        let glued = token.kind == Kind::Quoted
            && token.text.ends_with('\'')
            && next.is_some_and(char::is_alphanumeric);
        token.complete && !glued
    })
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
    "CURRENT_DATE",
    "CURRENT_DATETIME",
    "CURRENT_TIME",
    "CURRENT_TIMESTAMP",
    "CURRENT_USER",
    "SESSION_USER",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gap {
    None,
    Space,
    Line,
}

#[derive(Clone, Copy)]
struct Step<'a> {
    token: Token<'a>,
    gap: Gap,
    after_string: bool,
    boundary: bool,
    called: bool,
}

struct Side<'a> {
    text: &'a str,
    lexer: Lexer<'a>,
    ahead: VecDeque<(Step<'a>, usize)>,
    comments: VecDeque<Token<'a>>,
    seen: usize,
    compared: usize,
    end: usize,
    string: bool,
}

impl<'a> Side<'a> {
    const fn new(text: &'a str, syntax: Syntax) -> Self {
        Self {
            text,
            lexer: Lexer::new(text, syntax),
            ahead: VecDeque::new(),
            comments: VecDeque::new(),
            seen: 0,
            compared: 0,
            end: 0,
            string: false,
        }
    }

    fn read(&mut self) -> Option<Step<'a>> {
        loop {
            let token = self.lexer.next()?;
            if token.kind == Kind::Comment {
                self.comments.push_back(token);
                self.seen += 1;
                continue;
            }
            let gap = self.text.get(self.end..token.start).unwrap_or("");
            let quoted = token.kind == Kind::Quoted;
            self.end = token.start + token.text.len();
            let step = Step {
                token,
                gap: if gap.is_empty() {
                    Gap::None
                } else if gap.contains(['\n', '\r']) {
                    Gap::Line
                } else {
                    Gap::Space
                },
                after_string: self.string && quoted && token.text.starts_with('\''),
                boundary: self.lexer.between_statements(),
                called: self.text.get(self.end..).is_some_and(is_before_a_bracket),
            };
            self.string = quoted && token.text.ends_with('\'');
            return Some(step);
        }
    }

    fn peek(&mut self, place: usize) -> Option<Step<'a>> {
        while self.ahead.len() <= place {
            let step = self.read()?;
            self.ahead.push_back((step, self.seen));
        }
        self.ahead.get(place).map(|(step, _)| *step)
    }

    fn comments_until(&mut self, seen: usize) -> Vec<Token<'a>> {
        let count = seen - self.compared;
        self.compared = seen;
        self.comments.drain(..count).collect()
    }

    fn comments_so_far(&self) -> usize {
        self.ahead.front().map_or(self.seen, |(_, seen)| *seen)
    }
}

fn is_before_a_bracket(rest: &str) -> bool {
    let mut rest = rest.trim_start();
    loop {
        let after = if let Some(line) = rest.strip_prefix("--") {
            line.split_once('\n')
        } else if let Some(block) = rest.strip_prefix("/*") {
            block.split_once("*/")
        } else {
            return rest.starts_with('(');
        };
        let Some((_, after)) = after else {
            return false;
        };
        rest = after.trim_start();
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

const MOST_AHEAD: usize = 4096;
const MOST_TRIES: usize = 4_000_000;

struct Edits<'a> {
    changes: &'a Changes,
    removed: BTreeMap<String, usize>,
    added: BTreeMap<String, usize>,
    strings: BTreeMap<String, isize>,
    tries: usize,
}

fn string_content(token: &Token<'_>) -> Option<String> {
    let text = token.text;
    let quote = text.chars().last().filter(|quote| "'\"".contains(*quote))?;
    let (_, inner) = text.split_once(quote)?;
    (token.kind == Kind::Quoted).then(|| {
        inner
            .chars()
            .filter(|letter| !"\\'\"".contains(*letter))
            .collect()
    })
}

impl<'a> Edits<'a> {
    const fn new(changes: &'a Changes) -> Self {
        Self {
            changes,
            removed: BTreeMap::new(),
            added: BTreeMap::new(),
            strings: BTreeMap::new(),
            tries: 0,
        }
    }

    fn left(
        most: &BTreeMap<String, usize>,
        used: &BTreeMap<String, usize>,
        token: &Token<'_>,
    ) -> bool {
        let text = key(token.text);
        most.get(&text)
            .is_some_and(|most| used.get(&text).is_none_or(|used| used < most))
    }

    fn may_go(&self, token: &Token<'_>) -> bool {
        Self::left(&self.changes.removed, &self.removed, token)
    }

    fn may_come(&self, token: &Token<'_>) -> bool {
        Self::left(&self.changes.added, &self.added, token)
    }

    fn remove(&mut self, token: &Token<'_>) -> bool {
        let fine = self.may_go(token);
        *self.removed.entry(key(token.text)).or_default() += 1;
        if token.text.ends_with('\'')
            && let Some(content) = string_content(token)
        {
            *self.strings.entry(content).or_default() -= 1;
        }
        fine
    }

    fn add(&mut self, token: &Token<'_>) -> bool {
        let fine = self.may_come(token);
        *self.added.entry(key(token.text)).or_default() += 1;
        if let Some(content) = string_content(token) {
            *self.strings.entry(content).or_default() += 1;
        }
        fine
    }

    fn keeps_strings(&self) -> bool {
        self.strings.values().all(|count| *count >= 0)
    }

    fn find(
        &mut self,
        old: &mut Side<'_>,
        new: &mut Side<'_>,
        same: impl Fn(&Token<'_>, &Token<'_>) -> bool,
    ) -> Option<(usize, usize)> {
        let (mut gone, mut come) = (0, 0);
        for total in 1..MOST_AHEAD {
            if gone + 1 == total && old.peek(gone).is_some_and(|step| self.may_go(&step.token)) {
                gone = total;
            }
            if come + 1 == total
                && new
                    .peek(come)
                    .is_some_and(|step| self.may_come(&step.token))
            {
                come = total;
            }
            if gone + come < total {
                return None;
            }
            for removed in total.saturating_sub(come)..=total.min(gone) {
                self.tries += 1;
                if self.tries > MOST_TRIES {
                    return None;
                }
                let added = total - removed;
                let agree = |old: Option<Step<'_>>, new: Option<Step<'_>>| match (old, new) {
                    (Some(old), Some(new)) => same(&old.token, &new.token),
                    (None, None) => true,
                    _ => false,
                };
                if !agree(old.peek(removed), new.peek(added)) {
                    continue;
                }
                let (left, right) = (old.peek(removed + 1), new.peek(added + 1));
                if agree(left, right)
                    || left.is_some_and(|step| self.may_go(&step.token))
                    || right.is_some_and(|step| self.may_come(&step.token))
                {
                    return Some((removed, added));
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Before {
    Table,
    CallOrTable,
    Call,
    Other,
}

impl Before {
    fn next(self, word: &Token<'_>, syntax: Syntax) -> Self {
        let among = |names: &[&str]| {
            word.kind == Kind::Word
                && names
                    .iter()
                    .any(|name| word.text.eq_ignore_ascii_case(name))
        };
        if !syntax.calls_need_brackets() {
            Self::Other
        } else if among(CALLS) {
            if self == Self::Table {
                Self::CallOrTable
            } else {
                Self::Call
            }
        } else if among(&["table", "exists", "into", "references", "view"]) {
            Self::Table
        } else {
            Self::Other
        }
    }
}

fn keeps_its_place(left: &Step<'_>, right: &Step<'_>, before: Before) -> bool {
    let joins_strings =
        left.after_string && right.after_string && left.gap == Gap::Line && right.gap != Gap::Line;
    let glued = (left.gap == Gap::None, right.gap == Gap::None);
    let moves_bracket = left.token.text == "("
        && match before {
            Before::Call => glued == (true, false),
            Before::CallOrTable => glued.0 != glued.1,
            Before::Table | Before::Other => false,
        };
    !joins_strings && !moves_bracket
}

fn depth(token: &str) -> i32 {
    match token {
        "(" | "[" => 1,
        ")" | "]" => -1,
        _ => 0,
    }
}

fn compare_reading(
    before: &str,
    after: &str,
    syntax: Syntax,
    allowed: &Allowed<'_>,
    keywords: &Keywords,
) -> Result<(), Difference> {
    let mut old = Side::new(before, syntax);
    let mut new = Side::new(after, syntax);
    let mut edits = Edits::new(&allowed.changes);
    let mut place = Before::Other;
    let mut brackets = 0_i32;
    let mut unbalanced = None;
    loop {
        let (left, right) = (old.peek(0), new.peek(0));
        let same = match (&left, &right) {
            (None, None) => break,
            (Some(left), Some(right)) => {
                same_token(left, right, allowed, keywords, syntax)
                    && keeps_its_place(left, right, place)
            }
            _ => false,
        };
        let failed = || {
            difference(
                before,
                left.map(|step| step.token),
                right.map(|step| step.token),
            )
        };
        if !same {
            if allowed.changes.is_empty() {
                return Err(failed());
            }
            let alike = |left: &Token<'_>, right: &Token<'_>| {
                left.kind == right.kind && left.text.to_lowercase() == right.text.to_lowercase()
            };
            let (gone, come) = edits.find(&mut old, &mut new, alike).ok_or_else(failed)?;
            for (step, _) in old.ahead.drain(..gone) {
                if !edits.remove(&step.token) {
                    return Err(failed());
                }
                brackets -= depth(step.token.text);
            }
            for (step, _) in new.ahead.drain(..come) {
                if !edits.add(&step.token) {
                    return Err(failed());
                }
                brackets += depth(step.token.text);
            }
            if brackets == 0 {
                unbalanced = None;
            } else if unbalanced.is_none() {
                unbalanced = Some(failed());
            }
            place = Before::Other;
            continue;
        }
        let Some(left) = left else { break };
        place = place.next(&left.token, syntax);
        if left.boundary && !allowed.comments_leave_statements {
            let (old_seen, new_seen) = (old.comments_so_far(), new.comments_so_far());
            same_comments(before, &mut old, old_seen, &mut new, new_seen)?;
        }
        _ = old.ahead.pop_front();
        _ = new.ahead.pop_front();
    }
    let (old_seen, new_seen) = (old.seen, new.seen);
    same_comments(before, &mut old, old_seen, &mut new, new_seen)?;
    if !edits.keeps_strings() {
        return Err(difference(before, None, None));
    }
    unbalanced.map_or(Ok(()), Err)
}

pub(super) const TYPES: &[&str] = &[
    "bigint",
    "bignumeric",
    "binary",
    "blob",
    "bool",
    "boolean",
    "bytes",
    "char",
    "clob",
    "date",
    "datetime",
    "decimal",
    "double",
    "float",
    "float64",
    "int",
    "int64",
    "integer",
    "json",
    "jsonb",
    "longtext",
    "number",
    "numeric",
    "nvarchar",
    "real",
    "serial",
    "smallint",
    "string",
    "text",
    "time",
    "timestamp",
    "timestamptz",
    "tinyint",
    "uuid",
    "varbinary",
    "varchar",
    "varchar2",
    "variant",
];

const CLICKHOUSE_KEYWORDS_BEFORE_BRACKETS: &[&str] = &[
    "all",
    "and",
    "as",
    "between",
    "by",
    "cast",
    "columns",
    "distinct",
    "else",
    "except",
    "exists",
    "extract",
    "from",
    "having",
    "in",
    "intersect",
    "interval",
    "into",
    "join",
    "key",
    "like",
    "not",
    "on",
    "or",
    "over",
    "partition",
    "primary",
    "replace",
    "select",
    "settings",
    "table",
    "then",
    "ttl",
    "union",
    "using",
    "values",
    "when",
    "where",
    "with",
];

pub(super) fn is_clickhouse_name(word: &str, called: bool) -> bool {
    let among = |names: &[&str]| names.iter().any(|name| word.eq_ignore_ascii_case(name));
    among(NESTED_TYPES)
        || (!called && among(TYPES) && !among(&["date", "time", "timestamp"]))
        || (called && !among(CLICKHOUSE_KEYWORDS_BEFORE_BRACKETS))
}

fn may_change_case(
    left: &Step<'_>,
    allowed: &Allowed<'_>,
    keywords: &Keywords,
    syntax: Syntax,
) -> bool {
    let word = left.token.text;
    let among = |names: &[&str]| names.iter().any(|name| word.eq_ignore_ascii_case(name));
    if allowed.case == Case::Any {
        return true;
    }
    if left.token.member {
        return among(SEQUENCE_KEYWORDS);
    }
    if syntax.clickhouse() && is_clickhouse_name(word, left.called) {
        return false;
    }
    keywords.contain(word) || (allowed.case == Case::Calls && (left.called || among(TYPES)))
}

fn string_prefix(text: &str) -> &str {
    text.split_once('\'').map_or("", |(prefix, _)| prefix)
}

fn same_token(
    left_step: &Step<'_>,
    right: &Step<'_>,
    allowed: &Allowed<'_>,
    keywords: &Keywords,
    syntax: Syntax,
) -> bool {
    let (left, right) = (&left_step.token, &right.token);
    if left.kind != right.kind {
        return false;
    }
    if left.text == right.text {
        return true;
    }
    let same_letters = || left.text.eq_ignore_ascii_case(right.text);
    match left.kind {
        Kind::Word => {
            left.text.eq_ignore_ascii_case(right.text)
                && may_change_case(left_step, allowed, keywords, syntax)
        }
        Kind::Raw if left.text.starts_with("/*+") => {
            let (old, new) = (tightened(left.text), tightened(right.text));
            old == new || (allowed.case != Case::Keywords && old.eq_ignore_ascii_case(&new))
        }
        Kind::Raw => {
            let word = left.text.split_whitespace().next().unwrap_or("");
            word.eq_ignore_ascii_case("go") && same_letters()
        }
        Kind::Quoted if left.text.starts_with(':') => {
            [":new", ":old"]
                .iter()
                .any(|name| left.text.eq_ignore_ascii_case(name))
                && same_letters()
        }
        Kind::Quoted if left.text.starts_with('&') => allowed.case == Case::Any && same_letters(),
        Kind::Quoted => {
            let (old, new) = (string_prefix(left.text), string_prefix(right.text));
            let tagged = |open: &&str| left.text.contains(*open);
            (!old.is_empty()
                && old.bytes().all(|byte| byte.is_ascii_alphanumeric())
                && old.eq_ignore_ascii_case(new)
                && left.text.get(old.len()..) == right.text.get(new.len()..))
                || (["{{", "{%", "{#"].iter().any(tagged)
                    && without_tag_padding(left.text) == without_tag_padding(right.text))
        }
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
        let signs = ['-', '+'];
        out.push_str(head);
        if body.starts_with(signs) {
            out.push('\u{1}');
        }
        out.push_str(body.trim());
        if body.ends_with(signs) {
            out.push('\u{1}');
        }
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
    old: &mut Side<'_>,
    old_seen: usize,
    new: &mut Side<'_>,
    new_seen: usize,
) -> Result<(), Difference> {
    let before = old.comments_until(old_seen);
    let after = new.comments_until(new_seen);
    let equal = |left: &Token<'_>, right: &Token<'_>| {
        left.text == right.text || lines(left).eq(lines(right))
    };
    if before.len() == after.len() && before.iter().zip(&after).all(|(a, b)| equal(a, b)) {
        return Ok(());
    }
    let mut counts: BTreeMap<Vec<&str>, isize> = BTreeMap::new();
    for comment in &after {
        *counts.entry(lines(comment).collect()).or_default() += 1;
    }
    for comment in &before {
        let count = counts.entry(lines(comment).collect()).or_default();
        *count -= 1;
        if *count < 0 {
            return Err(difference(source, Some(*comment), None));
        }
    }
    let extra = after.iter().find(|comment| {
        counts
            .get(&lines(comment).collect::<Vec<_>>())
            .is_some_and(|count| *count > 0)
    });
    extra.map_or(Ok(()), |comment| {
        let mut found = difference(source, before.first().copied(), Some(*comment));
        found.before = None;
        Err(found)
    })
}

#[cfg(test)]
mod tests;
