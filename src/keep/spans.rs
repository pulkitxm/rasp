use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Default)]
pub(crate) struct Spans {
    sealed: Vec<Range<usize>>,
    random: Vec<Range<usize>>,
}

const SHORTEST: usize = 24;
const SHORTEST_ONE_CASE: usize = 32;
const FULL_LINE: usize = 40;

static SEALED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        ENC\[[A-Za-z0-9_-]+,[^\]\n]*\]
        | \$ANSIBLE_VAULT;[^\n]*(?:\r?\n[\ \t]*[0-9a-f]{2,})+
        | \beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{2,}\.[A-Za-z0-9_-]*
        | \$(?:2[abxy]|argon2(?:id?|d)|scrypt|pbkdf2[a-z0-9-]*|y|1|5|6|apr1)\$[^\s\x22'`<>]{20,}
        ",
    )
    .ok()
});

static UUENCODED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^begin(?:-base64)? [0-7]{3,4} \S.*$").ok());

const TRIGGERS: &[&str] = &[
    "ENC[",
    "$ANSIBLE_VAULT;",
    ".eyJ",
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

static TRIGGER: LazyLock<Option<aho_corasick::AhoCorasick>> =
    LazyLock::new(|| aho_corasick::AhoCorasick::new(TRIGGERS).ok());

const ARMOUR: &[(&str, &str, &str)] = &[
    ("-----BEGIN ", "-----END ", "-----"),
    ("---- BEGIN SSH2 ", "---- END SSH2 ", "----"),
];
const SIGNED: &str = "-----BEGIN PGP SIGNED MESSAGE-----";
const SIGNED_END: &str = "-----END PGP SIGNATURE-----";

fn find_from(text: &str, from: usize, needle: &str) -> Option<usize> {
    let rest = text.as_bytes().get(from..)?;
    memchr::memmem::find(rest, needle.as_bytes()).map(|at| from + at)
}

fn armour(text: &str, found: &mut Vec<Range<usize>>) {
    for (open, close, dashes) in ARMOUR {
        let mut from = 0;
        while let Some(start) = find_from(text, from, open) {
            from = start + open.len();
            let signed = text
                .get(start..)
                .is_some_and(|rest| rest.starts_with(SIGNED));
            let end = if signed {
                find_from(text, from, SIGNED_END).map(|at| at + SIGNED_END.len())
            } else {
                find_from(text, from, close).and_then(|at| {
                    let label = at + close.len();
                    find_from(text, label, dashes).map(|tail| tail + dashes.len())
                })
            };
            if let Some(end) = end {
                found.push(start..end);
                from = end;
            }
        }
    }
}

fn uuencoded(text: &str, found: &mut Vec<Range<usize>>) {
    if !text.contains("begin ") && !text.contains("begin-base64 ") {
        return;
    }
    let mut from = 0;
    for header in UUENCODED.iter().flat_map(|re| re.find_iter(text)) {
        if header.start() < from {
            continue;
        }
        let end = [("\nend", 4), ("\n====", 5)]
            .iter()
            .filter_map(|(close, length)| {
                find_from(text, header.end(), close).map(|at| at + length)
            })
            .min();
        if let Some(end) = end {
            found.push(header.start()..end);
            from = end;
        }
    }
}

fn sealed(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    armour(text, &mut found);
    uuencoded(text, &mut found);
    if TRIGGER.as_ref().is_some_and(|re| re.is_match(text)) {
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
    merged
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
    pub(crate) fn find(text: &str) -> Self {
        Self {
            sealed: sealed(text),
            random: random(text.as_bytes()),
        }
    }

    pub(crate) fn sealed(&self, start: usize, end: usize) -> bool {
        touches(&self.sealed, start, end)
    }

    pub(crate) fn opaque(&self, start: usize, end: usize) -> bool {
        self.sealed(start, end) || touches(&self.random, start, end)
    }
}

fn touches(spans: &[Range<usize>], start: usize, end: usize) -> bool {
    let after = spans.partition_point(|span| span.end <= start);
    spans
        .get(after)
        .is_some_and(|span| span.start < end.max(start + 1))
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

fn packed(text: &str) -> Vec<String> {
    let mut found: Vec<String> = sealed(text)
        .into_iter()
        .filter_map(|span| text.get(span))
        .map(|span| {
            span.chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, '+' | '/' | '=' | '.'))
                .collect()
        })
        .collect();
    found.sort_unstable();
    found
}

pub(crate) fn damaged(before: &str, after: &str) -> bool {
    let old = packed(before);
    !old.is_empty() && old != packed(after)
}

#[cfg(test)]
pub(super) fn patterns_compile() -> bool {
    SEALED.is_some() && UUENCODED.is_some() && TRIGGER.is_some()
}
