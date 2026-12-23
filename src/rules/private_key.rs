use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

static HEADER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new("-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP |ENCRYPTED )?PRIVATE KEY(?: BLOCK)?-----")
        .ok()
});
static LINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("^(?s:.{0,300}?)[A-Za-z0-9+/]{40}").ok());
static FIELD: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[A-Za-z][A-Za-z-]*: [^\r\n\\]*").ok());
const FENCE: &str = "-----";
const READ: usize = 8192;
const SHORTEST_KEY: usize = 60;
const SHORTEST_PIECE: usize = 16;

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
            || self.closed && (is_all_key(start) || holds_pieces(start))
    }
}

const fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '/')
}

fn is_all_key(body: &str) -> bool {
    let Some(field) = FIELD.as_ref() else {
        return false;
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
            _ => return false,
        }
    }
    let share = |kind: fn(&char) -> bool| key.chars().filter(kind).count();
    key.len() >= SHORTEST_KEY
        && share(char::is_ascii_digit) * 30 >= key.len()
        && share(char::is_ascii_uppercase) * 8 >= key.len()
        && share(char::is_ascii_lowercase) * 8 >= key.len()
}

fn holds_pieces(body: &str) -> bool {
    let is_random = |piece: &&str| {
        piece.len() >= SHORTEST_PIECE
            && piece.contains(|c: char| c.is_ascii_digit())
            && piece.contains(|c: char| c.is_ascii_uppercase())
            && piece.contains(|c: char| c.is_ascii_lowercase())
    };
    body.split(|c| !is_key_char(c))
        .filter(is_random)
        .map(str::len)
        .sum::<usize>()
        >= SHORTEST_KEY
}
