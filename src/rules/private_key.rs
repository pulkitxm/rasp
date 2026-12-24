use std::borrow::Cow;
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
static LONG_RUN: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("[A-Za-z0-9+/]{40,}").ok());
static FIELD: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        "Proc-Type(?::|%3A)(?: |%20|[+])?4(?:,|%2C)ENCRYPTED",
        "|DEK-Info(?::|%3A)(?: |%20|[+])?[A-Za-z0-9-]+(?:,|%2C)[0-9A-Fa-f]+",
        r"|[A-Za-z][A-Za-z-]*: [^\r\n\\]*"
    ))
    .ok()
});
static HEX_BYTE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\b0[xX][0-9A-Fa-f]{2,16}[uUlL]*\b|\\x[0-9A-Fa-f]{2}").ok());
static PIECE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("[A-Za-z0-9+/]{8,}").ok());
static DETACHED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:^|[^A-Za-z0-9+/\\]|\\[nrt]|%0[AaDd]|\\u000[AaDd])(?:(",
        "(?:MII[A-Za-z][A-Za-z0-9+/][AQgw]IBA(?:D[A-D]|A[JK]|Q[KQR])",
        "|MI[GH][A-Za-z0-9+/]AgE(?:AMB|BB)",
        "|M[C-H][A-Za-z0-9+/]CAQEE[GHIMQ]",
        "|M[C-H][A-Za-z0-9+/]CAQ[AE]w(?:BQYDK2V|E[AwQ]YHKoZIzj0C|CwYJYIZIAWUD)",
        "|M[C-H][A-Za-z0-9+/]w(?:GwYJKoZIhvcNAQUD|HAYKKoZIhvcNAQwB)",
        "|MII[A-Za-z][A-Za-z0-9+/][DTjz][A-D][A-Za-z0-9+/]Bg[ko]qhkiG9w0B(?:BQ|DAE)",
        "|MI[GH][A-Za-z0-9+/]M[A-Za-z0-9+/]{2}GC[Si]qGSIb3DQE[FM])",
        r#"(?:[A-Za-z0-9+/=]|\\{1,2}[nr/]|["'`]\s*(?:[+.\\]|\.\.|<<|&(?: _)?)?\s*["'`])*)"#,
        r"|(b3BlbnNzaC1rZXktdjEA",
        r#"(?:[A-Za-z0-9+/=]|\\{1,2}[nr/]|\r?\n[ \t]*[A-Za-z0-9+/]{16}|["'`]\s*(?:[+.\\]|\.\.|<<|&(?: _)?)?\s*["'`])*))"#,
    ))
    .ok()
});
static KEY_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:\\+(?:[nrt]|u000[AaDd])|%0[AaDd])*",
        r"((?:[A-Za-z0-9+/]|\\+/|%2[BbFf]|\\+u002[BbFf])+)"
    ))
    .ok()
});
static ESCAPED_CHAR: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"%2[BbFf]|\\+(?:/|u002[BbFf])").ok());
static PUBLIC_TEXT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"\b[A-Za-z][A-Za-z0-9+.-]*://[^\s"'`<>()\\,|]*"#,
        r"|\b(?i:sha(?:256|384|512))[-:][A-Za-z0-9+/=]+|;base64,[A-Za-z0-9+/=]+",
        "|\\b(?:MIIBIjAN|MIIBojAN|MIICIjAN|MIGfMA0G|MFkwEwYH|MHYwEAYH|MIGbMBAG|MCowBQYD",
        "|AAAA(?:[BC]3Nz|E2Vj|[GI]nNr))",
        r#"(?:[A-Za-z0-9+/=]|\\{1,2}[nr/]|\r?\n[ \t]*[A-Za-z0-9+/]{16}|["'`]\s*(?:[+.\\]|\.\.|<<|&(?: _)?)?\s*["'`])*"#,
    ))
    .ok()
});
const HEADER_NAME: &str = "PRIVATE KEY";
const FENCE: &str = "-----";
const END: &str = "END";
const READ: usize = 8192;
const SHORTEST_KEY: usize = 60;
const LONG_RUN_CHARS: usize = 40;
const FILLED: usize = 16;
const FILLED_FROM_START: usize = 64;
const LONG_PIECE: usize = 16;
const LONG_PIECES: usize = 48;
const EVEN_PIECES: usize = 44;
const EVEN_WIDTHS: Range<usize> = 8..40;
const FIRST_GAP: usize = 300;
const GAP: usize = 80;
const WEB_TOKEN_START: &str = "eyJ";
const SHORT_KEY_START: &str = "MC4CAQAw";
const SHORT_KEY_STARTS: [&str; 3] = [SHORT_KEY_START, "MDQCAQAw", "MFQCAQAw"];
const KEY_STARTS: [&str; 2] = ["b3BlbnNz", SHORT_KEY_START];
const SHORT_KEY_PIECES: usize = 32;
const KEY_FORMATS: [&str; 2] = ["DEK-Info", "b3BlbnNzaC1rZXktdjE"];
const DER_PARTS: [&str; 3] = ["MI", "CAQ", "KoZI"];
const OPENSSH_PART: &str = "b3Blbn";
const SHORTEST_DETACHED_OPENSSH: usize = 100;

struct Block<'a> {
    header: Range<usize>,
    body: &'a str,
    closed: bool,
}

fn blocks(text: &str) -> impl Iterator<Item = Block<'_>> {
    HEADER
        .iter()
        .flat_map(|header| header.find_iter(text))
        .filter_map(|header| {
            let after = text.get(header.end()..)?;
            let end = after.find(FENCE);
            Some(Block {
                header: header.range(),
                body: end.map_or(Some(after), |end| after.get(..end))?,
                closed: end
                    .and_then(|end| after.get(end..))
                    .is_some_and(|fence| fence.trim_start_matches('-').starts_with(END)),
            })
        })
}

struct Detached<'a> {
    first_line: Range<usize>,
    key: &'a str,
    rest: &'a str,
    shortest: usize,
}

impl Detached<'_> {
    fn is_whole(&self) -> bool {
        !is_filled_up(self.key)
            && (self.key.len() >= self.shortest || fills_even_lines(self.rest, self.shortest))
    }
}

fn is_filled_up(key: &str) -> bool {
    let start = key
        .get(..key.floor_char_boundary(FILLED_FROM_START))
        .unwrap_or(key);
    start.as_bytes().windows(FILLED).any(|run| {
        run.iter()
            .all(|char| char.is_ascii_alphanumeric() && run.first() == Some(char))
    })
}

fn fills_even_lines(text: &str, shortest: usize) -> bool {
    let (Some(line), Some(escaped)) = (KEY_LINE.as_ref(), ESCAPED_CHAR.as_ref()) else {
        return false;
    };
    let mut lines = line
        .captures_iter(text)
        .filter_map(|line| line.get(1))
        .map(|line| (line.range(), escaped.replace_all(line.as_str(), "+")));
    let Some((first, start)) = lines.next() else {
        return false;
    };
    if is_filled_up(&start) {
        return false;
    }
    let may_end_short = SHORT_KEY_STARTS
        .iter()
        .any(|short| start.starts_with(short));
    let mut reach = first.end + GAP;
    let mut length = start.len();
    let mut last = start.clone();
    for (place, line) in lines {
        if length >= shortest || place.start > reach || line.get(..3) == start.get(..3) {
            break;
        }
        if line == last || !is_key_piece(&line) {
            continue;
        }
        if line.len() == start.len() {
            reach = place.end + GAP;
            length += line.len();
            last = line;
        } else if line.len() < start.len() && may_end_short {
            length += line.len();
            break;
        }
    }
    length >= shortest
}

fn detached(text: &str) -> impl Iterator<Item = Detached<'_>> {
    let may_hold_a_start = text.contains('M') && DER_PARTS.iter().any(|part| text.contains(part))
        || text.contains(OPENSSH_PART);
    may_hold_a_start
        .then(|| DETACHED.as_ref())
        .flatten()
        .into_iter()
        .flat_map(|key| key.captures_iter(text))
        .filter_map(|found| {
            let (key, shortest) = found
                .get(1)
                .map(|key| (key, SHORTEST_KEY))
                .or_else(|| Some((found.get(2)?, SHORTEST_DETACHED_OPENSSH)))?;
            let line = key.as_str().lines().next()?;
            Some(Detached {
                first_line: key.start()..key.start() + line.len(),
                key: key.as_str(),
                rest: text.get(key.start()..)?,
                shortest,
            })
        })
}

pub(super) fn to_hide(text: &str) -> impl Iterator<Item = Range<usize>> {
    text.contains(HEADER_NAME)
        .then(|| blocks(text))
        .into_iter()
        .flatten()
        .map(|block| block.header.start..block.end())
        .chain(keys_to_hide(text))
}

fn keys_to_hide(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut hidden_to = 0;
    detached(text).filter_map(move |key| {
        let start = key.first_line.start;
        let rest = text.get(start.max(hidden_to)..)?;
        (start >= hidden_to).then(|| {
            hidden_to = start + rest.find(FENCE).unwrap_or(rest.len());
            start..hidden_to
        })
    })
}

pub(super) fn find(text: &str) -> Vec<Range<usize>> {
    let mut blocks: Vec<_> = blocks(text).collect();
    if blocks.is_empty() {
        return Vec::new();
    }
    blocks.retain(Block::holds_a_key);
    let follows_a_header = |key: usize| {
        blocks.iter().any(|block| {
            (block.header.end..block.end().min(block.header.end + FIRST_GAP)).contains(&key)
        })
    };
    let apart = detached(text)
        .filter(|key| !follows_a_header(key.first_line.start) && key.is_whole())
        .map(|key| key.first_line);
    blocks
        .iter()
        .map(|block| block.header.clone())
        .chain(apart)
        .collect()
}

impl Block<'_> {
    const fn end(&self) -> usize {
        self.header.end + self.body.len()
    }

    fn holds_a_key(&self) -> bool {
        let start = self
            .body
            .get(..self.body.floor_char_boundary(READ))
            .unwrap_or(self.body);
        LINE.as_ref().is_some_and(|line| line.is_match(start))
            || is_random(&key_at_start(start), SHORTEST_KEY)
            || (self.closed || KEY_FORMATS.iter().any(|format| start.contains(format))) && {
                let rest = without_public_text(start);
                holds_a_long_run(&rest) || self.closed && holds_pieces(&rest)
            }
    }
}

fn without_public_text(body: &str) -> Cow<'_, str> {
    PUBLIC_TEXT
        .as_ref()
        .map_or(Cow::Borrowed(body), |other| other.replace_all(body, " "))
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
            || share(|c| *c == b'/') * 8 <= key.len()
                && share(u8::is_ascii_digit) * 30 >= key.len()
                && share(u8::is_ascii_uppercase) * 8 >= key.len()
                && share(u8::is_ascii_lowercase) * 8 >= key.len()
                && changes(key) * 100 >= (key.len() - 1) * 44)
}

fn key_at_start(body: &str) -> String {
    let Some(field) = FIELD.as_ref() else {
        return String::new();
    };
    let table = HEX_BYTE
        .as_ref()
        .and_then(|byte| byte.find(body))
        .map_or(body.len(), |byte| byte.start());
    let rest = field.replace_all(body.get(..table).unwrap_or(body), "");
    let mut key = String::new();
    let mut chars = rest.chars().peekable();
    let mut last = None;
    let mut width = 0;
    let mut before = 0;
    while let Some(c) = chars.next() {
        match c {
            '\\' => _ = chars.next_if(|next| matches!(next, 'n' | 'r' | 't')),
            '=' if chars.peek().copied().is_some_and(is_key_char) => break,
            ',' if last.is_some_and(is_key_char) => break,
            ',' if !key.is_empty() => {
                if width != 0 && key.len() - before != width {
                    break;
                }
                width = key.len() - before;
                before = key.len();
            }
            '=' | '"' | '\'' | '`' | ',' | ';' | '|' | '>' | '*' | '#' | '&' | '_' | '%' => {}
            _ if is_key_char(c) => key.push(c),
            _ if c.is_whitespace() => {}
            _ => break,
        }
        last = Some(c);
    }
    key
}

fn is_key_piece(piece: &str) -> bool {
    piece.len() >= LONG_PIECE
        && (starts_like_a_key(piece)
            || piece.contains(|c: char| c.is_ascii_uppercase())
                && piece.contains(|c: char| c.is_ascii_lowercase())
                && changes(piece) * 5 >= (piece.len() - 1) * 2)
}

fn holds_a_long_run(body: &str) -> bool {
    let before_a_token = body.split(WEB_TOKEN_START).next().unwrap_or(body);
    LONG_RUN.as_ref().is_some_and(|run| {
        run.find_iter(before_a_token)
            .map(|run| run.as_str())
            .any(|run| is_random(run, LONG_RUN_CHARS))
    })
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
    let long = joined(&pieces, is_key_piece);
    let shortest = if long.starts_with(SHORT_KEY_START) {
        SHORT_KEY_PIECES
    } else {
        LONG_PIECES
    };
    is_random(&long, shortest)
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
