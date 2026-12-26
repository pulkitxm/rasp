use std::cell::OnceCell;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::{Keep, marks, search};

#[derive(Debug, Default)]
pub(crate) struct Spans {
    signed: Vec<Range<usize>>,
    sealed: Vec<Range<usize>>,
    random: OnceCell<Vec<Range<usize>>>,
}

const SHORTEST: usize = 24;
const SHORTEST_ONE_CASE: usize = 32;
const FULL_LINE: usize = 40;
const LONGEST_NAME: usize = 64;

static SEALED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        ENC\[[A-Za-z0-9_-]+,[^\]\n]*\]
        | \$ANSIBLE_VAULT;[^\n]*(?:\r?\n[\ \t]*[0-9a-f]{2,}\b)+
        | \beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{2,}\.[A-Za-z0-9_-]*
        | \$(?:1|5|6|apr1)\$(?:rounds=[0-9]+\$)?[./0-9A-Za-z]{1,16}\$[./0-9A-Za-z]{22,86}
        | \$2[abxy]\$[0-9][0-9]\$[./0-9A-Za-z]{53}
        | \$y\$[./0-9A-Za-z]+\$[./0-9A-Za-z]{0,86}\$[./0-9A-Za-z]{43}
        | \$(?:argon2(?:id?|d)|scrypt|pbkdf2[a-z0-9-]*)\$[A-Za-z0-9+/=,._-]+\$[A-Za-z0-9+/=,.$_-]{20,}
        ",
    )
    .ok()
});

static UUENCODED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^begin(?:-base64)? [0-7]{3,4} \S.*$").ok());

const TRIGGERS: &[&str] = &[
    "$ANSIBLE_VAULT;",
    "$2",
    "$argon2",
    "$scrypt$",
    "$pbkdf2",
    "$y$",
    "$1$",
    "$5$",
    "$6$",
    "$apr1$",
];

const ARMOUR: &[(&str, &str, &str)] = &[
    ("-----BEGIN ", "-----END ", "-----"),
    ("---- BEGIN SSH2 ", "---- END SSH2 ", "----"),
];
const SIGNED: &str = "-----BEGIN PGP SIGNED MESSAGE-----";
const SIGNED_END: &str = "-----END PGP SIGNATURE-----";

struct Next {
    needle: &'static str,
    at: Option<usize>,
    gone: bool,
}

impl Next {
    const fn new(needle: &'static str) -> Self {
        Self {
            needle,
            at: None,
            gone: false,
        }
    }

    fn after(&mut self, text: &str, from: usize) -> Option<usize> {
        if !self.gone && self.at.is_none_or(|at| at < from) {
            self.at = search(text.as_bytes(), from, self.needle);
            self.gone = self.at.is_none();
        }
        self.at
    }
}

fn is_armoured(body: &str) -> bool {
    let mut encoded = 0;
    for line in body.split('\n').flat_map(|line| line.split("\\n")) {
        let line = line.trim_matches(|c: char| {
            c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '+' | ',' | '\\' | '#' | '*' | ';')
        });
        let line = line.strip_prefix("//").unwrap_or(line).trim_start();
        let line = line.trim_start_matches('"');
        let packed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=');
        if line.bytes().all(packed) {
            encoded += line.len();
        } else if !line
            .split_once(": ")
            .is_some_and(|(name, _)| name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        {
            return false;
        }
    }
    encoded >= SHORTEST
}

fn ends_a_line(after: &str) -> bool {
    let after = after.trim_start_matches([' ', '\t']);
    after.starts_with(['\n', '\r']) || after.starts_with("\\n") || after.starts_with("\\r")
}

fn armour(text: &str, sealed: &mut Vec<Range<usize>>, signed: &mut Vec<Range<usize>>) {
    let mut signature = Next::new(SIGNED_END);
    for (open, close, dashes) in ARMOUR {
        let mut from = 0;
        while let Some(start) = search(text.as_bytes(), from, open) {
            from = start + open.len();
            let rest = text.get(start..).unwrap_or("");
            if let Some(after) = rest.strip_prefix(SIGNED) {
                let end = signature.after(text, from);
                if let Some(at) = end.filter(|_| ends_a_line(after)) {
                    signed.push(start..at + SIGNED_END.len());
                }
                continue;
            }
            let Some(name) = search(text.as_bytes(), from, dashes) else {
                break;
            };
            let end = format!("{close}{}{dashes}", text.get(from..name).unwrap_or(""));
            let body = name + dashes.len();
            let Some(at) = search(text.as_bytes(), body, dashes) else {
                break;
            };
            if name - from <= LONGEST_NAME
                && text.get(at..).is_some_and(|rest| rest.starts_with(&end))
                && text.get(body..at).is_some_and(is_armoured)
            {
                from = at + end.len();
                sealed.push(start..from);
            }
        }
    }
}

fn uuencoded(text: &str, found: &mut Vec<Range<usize>>) {
    let mut from = 0;
    let mut ends = [("\nend", 4), ("\n====", 5)].map(|(close, length)| (Next::new(close), length));
    for header in UUENCODED.iter().flat_map(|re| re.find_iter(text)) {
        if header.start() < from {
            continue;
        }
        let end = ends
            .iter_mut()
            .filter_map(|(close, length)| close.after(text, header.end()).map(|at| at + *length))
            .min();
        let Some(end) = end else { break };
        let body = text.get(header.end()..end).unwrap_or("");
        let base64 = header.as_str().starts_with("begin-");
        let body = body.trim_end_matches(if base64 { "====" } else { "end" });
        if base64 && is_armoured(body) || !base64 && !body.contains(char::is_lowercase) {
            found.push(header.start()..end);
            from = end;
        }
    }
}

fn holds_a_dollar_mark(text: &str) -> bool {
    let bytes = text.as_bytes();
    memchr::memchr_iter(b'$', bytes).any(|at| {
        let rest = bytes.get(at..).unwrap_or(&[]);
        matches!(
            rest.get(1),
            Some(b'A' | b'a' | b's' | b'p' | b'y' | b'0'..=b'9')
        ) && TRIGGERS
            .iter()
            .any(|mark| rest.starts_with(mark.as_bytes()))
    })
}

fn sealed(text: &str, has_a_mark: bool) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let mut found = Vec::new();
    let mut signed = Vec::new();
    if has_a_mark && holds!(text, "BEGIN ") {
        armour(text, &mut found, &mut signed);
    }
    if has_a_mark && holds!(text, "begin") {
        uuencoded(text, &mut found);
    }
    if has_a_mark && (holds!(text, "ENC[") || holds!(text, ".eyJ")) || holds_a_dollar_mark(text) {
        found.extend(
            SEALED
                .iter()
                .flat_map(|re| re.find_iter(text).map(|found| found.range())),
        );
    }
    found.sort_by_key(|span| (span.start, span.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(found.len());
    for span in found {
        match merged.last_mut() {
            Some(last) if span.start < last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    (merged, signed)
}

const fn is_symbol(byte: u8) -> bool {
    matches!(byte, b'+' | b'/' | b'-' | b'_')
}

const fn is_encoded(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || is_symbol(byte)
}

const fn class(byte: u8) -> u8 {
    match byte {
        b'a'..=b'z' => 0,
        b'A'..=b'Z' => 1,
        b'0'..=b'9' => 2,
        _ => 3,
    }
}

fn looks_random(token: &[u8]) -> bool {
    if token.len() < SHORTEST {
        return false;
    }
    let mut classes = [0_usize; 4];
    for byte in token {
        if let Some(count) = classes.get_mut(usize::from(class(*byte))) {
            *count += 1;
        }
    }
    let changes = token
        .windows(2)
        .filter(|pair| matches!(pair, [a, b] if class(*a) != class(*b)))
        .count();
    let [lower, upper, digits, symbols] = classes;
    if lower > 0 && upper > 0 && digits > 0 {
        return changes * 20 > token.len() * 9 && symbols * 8 < token.len();
    }
    symbols == 0
        && (lower == 0) != (upper == 0)
        && token.len() >= SHORTEST_ONE_CASE
        && digits * 10 >= token.len()
        && changes * 5 > token.len()
}

impl Spans {
    #[cfg(test)]
    pub(super) fn find(text: &str) -> Self {
        Self::among_marks(text, marks::may_be_in(text))
    }

    pub(super) fn among_marks(text: &str, has_a_mark: bool) -> Self {
        let (sealed, signed) = sealed(text, has_a_mark);
        Self {
            signed,
            sealed,
            random: OnceCell::new(),
        }
    }

    pub(crate) fn sealed(&self, start: usize, end: usize) -> bool {
        touches(&self.sealed, start, end)
    }

    pub(crate) fn signed(&self, start: usize, end: usize) -> bool {
        touches(&self.signed, start, end)
    }

    pub(crate) fn opaque(&self, text: &str, start: usize, end: usize) -> bool {
        let random = || self.random.get_or_init(|| random(text.as_bytes()));
        self.sealed(start, end)
            || self.signed(start, end)
            || may_be_random(text.as_bytes(), start, end) && touches(random(), start, end)
    }
}

fn touches(spans: &[Range<usize>], start: usize, end: usize) -> bool {
    let after = spans.partition_point(|span| span.end <= start);
    spans
        .get(after)
        .is_some_and(|span| span.start < end.max(start + 1))
}

fn may_be_random(bytes: &[u8], start: usize, end: usize) -> bool {
    let end = end.max(start + 1).min(bytes.len());
    let inside = bytes.get(start..end).unwrap_or(&[]);
    let Some(first) = inside.iter().position(|byte| is_encoded(*byte)) else {
        return false;
    };
    if inside.iter().skip(first).any(|byte| !is_encoded(*byte)) {
        return true;
    }
    let (before, after) = bytes.split_at(start + first);
    let run = |bytes: &mut dyn Iterator<Item = &u8>, most: usize| {
        bytes
            .take(most)
            .take_while(|byte| is_encoded(**byte))
            .count()
    };
    let own = run(&mut before.iter().rev(), SHORTEST);
    if own + run(&mut after.iter(), SHORTEST) >= SHORTEST {
        return true;
    }
    let is_blank = |byte: &&u8| matches!(byte, b' ' | b'\t');
    let mut above = before.iter().rev().skip(own).skip_while(is_blank);
    above.next() == Some(&b'\n')
        && run(
            &mut above.skip_while(|byte| matches!(byte, b'=' | b'\r')),
            FULL_LINE,
        ) == FULL_LINE
}

fn random(bytes: &[u8]) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut at = 0;
    let mut wrapped = None;
    while at < bytes.len() {
        let rest = bytes.get(at..).unwrap_or(&[]);
        let Some(skip) = rest.iter().position(|byte| is_encoded(*byte)) else {
            break;
        };
        let start = at + skip;
        let length = bytes
            .get(start..)
            .unwrap_or(&[])
            .iter()
            .position(|byte| !is_encoded(*byte))
            .unwrap_or(bytes.len() - start);
        let end = start + length;
        let token = bytes.get(start..end).unwrap_or(&[]);
        let continues = wrapped == Some(start) && ends_line(bytes, end);
        if continues || looks_random(token) {
            found.push(start..end);
            wrapped = (length >= FULL_LINE && ends_line(bytes, end))
                .then(|| next_line_start(bytes, end))
                .flatten();
        }
        at = end;
    }
    found
}

fn ends_line(bytes: &[u8], at: usize) -> bool {
    bytes
        .get(at..)
        .unwrap_or(&[])
        .iter()
        .find(|byte| !matches!(byte, b'=' | b'\r'))
        .is_none_or(|byte| *byte == b'\n')
}

fn next_line_start(bytes: &[u8], at: usize) -> Option<usize> {
    let rest = bytes.get(at..)?;
    let line = at + memchr::memchr(b'\n', rest)? + 1;
    let indent = bytes
        .get(line..)?
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t'))?;
    Some(line + indent)
}

fn packed(text: &str) -> (Vec<String>, Vec<&str>) {
    let (sealed, signed) = sealed(text, marks::may_be_in(text));
    let sealed = sealed.into_iter().filter_map(|span| text.get(span));
    let mut sealed: Vec<String> = sealed
        .map(|span| {
            span.chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, '+' | '/' | '=' | '.'))
                .collect()
        })
        .collect();
    sealed.sort_unstable();
    let mut signed: Vec<&str> = signed
        .into_iter()
        .filter_map(|span| text.get(span))
        .collect();
    signed.sort_unstable();
    (sealed, signed)
}

pub(crate) fn damaged(before: &str, after: &str) -> Option<Keep> {
    let (sealed, signed) = packed(before);
    if sealed.is_empty() && signed.is_empty() {
        return None;
    }
    let now = packed(after);
    if signed != now.1 {
        return Some(Keep::Signed);
    }
    let is_kept = sealed == now.0 || packed(&joined(before)).0 == packed(&joined(after)).0;
    (!is_kept).then_some(Keep::Encrypted)
}

fn joined(text: &str) -> String {
    let mut parts = text.split('"').peekable();
    let mut whole = String::with_capacity(text.len());
    while let Some(part) = parts.next() {
        whole.push_str(part);
        let is_gap = |next: &&str| !next.is_empty() && next.trim().is_empty();
        if parts.next_if(is_gap).is_none() && parts.peek().is_some() {
            whole.push('"');
        }
    }
    whole
}

pub(super) fn holds_signed(text: &str) -> Option<Keep> {
    (holds!(text, SIGNED) && !sealed(text, marks::may_be_in(text)).1.is_empty())
        .then_some(Keep::Signed)
}

#[cfg(test)]
pub(super) fn patterns_compile() -> bool {
    SEALED.is_some() && UUENCODED.is_some()
}
