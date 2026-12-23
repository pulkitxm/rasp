use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

static HEADER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new("-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP |ENCRYPTED )?PRIVATE KEY(?: BLOCK)?-----")
        .ok()
});
static LINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("^(?s:.{0,300}?)[A-Za-z0-9+/]{40}").ok());
static FIELD: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        "Proc-Type(?::|%3A)(?: |%20|[+])?4(?:,|%2C)ENCRYPTED",
        "|DEK-Info(?::|%3A)(?: |%20|[+])?[A-Za-z0-9-]+(?:,|%2C)[0-9A-Fa-f]+",
        r"|[A-Za-z][A-Za-z-]*: [^\r\n\\]*"
    ))
    .ok()
});
static PIECE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("[A-Za-z0-9+/]{8,}").ok());
const FENCE: &str = "-----";
const READ: usize = 8192;
const SHORTEST_KEY: usize = 60;
const LONG_PIECE: usize = 16;
const LONG_PIECES: usize = 48;
const EVEN_PIECES: usize = 44;
const EVEN_WIDTHS: Range<usize> = 8..40;
const FIRST_GAP: usize = 300;
const GAP: usize = 80;
const WEB_TOKEN_START: &str = "eyJ";
const KEY_STARTS: [&str; 2] = ["b3BlbnNz", "MC4CAQAw"];

pub(super) struct Block<'a> {
    pub(super) header: Range<usize>,
    body: &'a str,
    closed: bool,
}

pub(super) fn blocks(text: &str) -> impl Iterator<Item = Block<'_>> {
    HEADER
        .iter()
        .flat_map(|header| header.find_iter(text))
        .filter_map(|header| {
            let after = text.get(header.end()..)?;
            let end = after.find(FENCE);
            Some(Block {
                header: header.range(),
                body: end.map_or(Some(after), |end| after.get(..end))?,
                closed: end.is_some(),
            })
        })
}

impl Block<'_> {
    pub(super) const fn end(&self) -> usize {
        self.header.end + self.body.len()
    }

    pub(super) fn holds_a_key(&self) -> bool {
        let start = self
            .body
            .get(..self.body.floor_char_boundary(READ))
            .unwrap_or(self.body);
        LINE.as_ref().is_some_and(|line| line.is_match(start))
            || is_random(&key_at_start(start), SHORTEST_KEY)
            || self.closed && holds_pieces(start)
    }
}

const fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '/')
}

fn starts_like_a_key(text: &str) -> bool {
    KEY_STARTS.iter().any(|start| text.starts_with(start))
}

fn changes(text: &str) -> usize {
    let kind = |c: u8| {
        (
            c.is_ascii_digit(),
            c.is_ascii_uppercase(),
            c.is_ascii_lowercase(),
        )
    };
    text.bytes()
        .zip(text.bytes().skip(1))
        .filter(|(one, next)| kind(*one) != kind(*next))
        .count()
}

fn is_random(key: &str, shortest: usize) -> bool {
    let share = |kind: fn(&u8) -> bool| key.bytes().filter(kind).count();
    key.len() >= shortest
        && (starts_like_a_key(key)
            || share(u8::is_ascii_digit) * 30 >= key.len()
                && share(u8::is_ascii_uppercase) * 8 >= key.len()
                && share(u8::is_ascii_lowercase) * 8 >= key.len()
                && changes(key) * 100 >= (key.len() - 1) * 44)
}

fn key_at_start(body: &str) -> String {
    let Some(field) = FIELD.as_ref() else {
        return String::new();
    };
    let rest = field.replace_all(body, "");
    let mut key = String::new();
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => _ = chars.next_if(|next| matches!(next, 'n' | 'r' | 't')),
            '=' | '"' | '\'' | '`' | ',' | ';' | '|' | '>' | '*' | '#' | '&' | '_' | '%' => {}
            _ if is_key_char(c) => key.push(c),
            _ if c.is_whitespace() => {}
            _ => break,
        }
    }
    key
}

fn holds_pieces(body: &str) -> bool {
    let Some(piece) = PIECE.as_ref() else {
        return false;
    };
    let pieces: Vec<_> = piece
        .find_iter(body)
        .map(|piece| (piece.start(), piece.as_str()))
        .take_while(|(_, piece)| !piece.starts_with(WEB_TOKEN_START))
        .collect();
    let is_long = |piece: &str| {
        piece.len() >= LONG_PIECE
            && (starts_like_a_key(piece)
                || piece.contains(|c: char| c.is_ascii_uppercase())
                    && piece.contains(|c: char| c.is_ascii_lowercase())
                    && changes(piece) * 5 >= (piece.len() - 1) * 2)
    };
    is_random(&joined(&pieces, is_long), LONG_PIECES)
        || EVEN_WIDTHS
            .into_iter()
            .any(|width| is_random(&joined(&pieces, |piece| piece.len() == width), EVEN_PIECES))
}

fn joined(pieces: &[(usize, &str)], belongs: impl Fn(&str) -> bool) -> String {
    let mut times = HashMap::new();
    let mut near = Vec::new();
    let mut reach = FIRST_GAP;
    for (start, piece) in pieces.iter().filter(|(_, piece)| belongs(piece)) {
        if *start > reach {
            break;
        }
        reach = reach.max(start + piece.len() + GAP);
        *times.entry(*piece).or_insert(0) += 1;
        near.push(*piece);
    }
    near.retain(|piece| times.get(piece) == Some(&1));
    near.concat()
}
