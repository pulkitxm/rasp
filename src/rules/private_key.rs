use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;

static HEADER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new("-----BEGIN (?:[A-Z0-9]+(?:[ -][A-Z0-9]+){0,5} )?PRIVATE KEY(?: BLOCK)?-----").ok()
});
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
const ESCAPED_KEY_CHAR: &str = r"(?:[A-Za-z0-9+/]|\\+(?:/|u002[BbFf])|%2[BbFf])";
static KEY_START: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(&format!(
        concat!(
            "MII[A-Za-z]{any}[AQgw]IBA(?:D[A-D]|A[JK]|Q[KQR])",
            "|MI[GH]{any}AgE(?:AMB|BB)",
            "|M[C-H]{any}CAQEE[D-S]",
            "|M[C-H]{any}CAQ[AE]w(?:BQYDK2V|[EF][AQgw]YHKoZIzj0C|CwYJYIZIAWUD)",
            "|M[C-H]{any}w(?:GwYJKoZIhvcNAQUD|HAYKKoZIhvcNAQwB)",
            "|MII[A-Za-z]{any}[DTjz][A-D]{any}Bg[ko]qhkiG9w0B(?:BQ|DAE)",
            "|MI[GH]{any}M{any}{any}GC[Si]qGSIb3DQE[FM]",
            "|b3BlbnNzaC1rZXktdjEA",
            "|DEK-Info(?::|%3A)(?: |%20|[+])?[A-Za-z0-9-]+(?:,|%2C)",
            "|{pgp}",
        ),
        any = ESCAPED_KEY_CHAR,
        pgp = pgp_start(),
    ))
    .ok()
});
static PGP_START: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(&pgp_start()).ok());
static BEFORE_KEY: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:^|[^A-Za-z0-9+/\\]|\\[nrt]|\\x[0-9A-Fa-f]{2}|\\u[0-9A-Fa-f]{4}|%[0-9A-Fa-f]{2}",
        r"|\[[0-9;]{1,11}m)[+/]*$"
    ))
    .ok()
});
static KEY_REST: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"^(?:[A-Za-z0-9+/=]|\\+(?:[nr] ?|/|u002[BbFf])|%2[BbFf]|["'`]\s*(?:[+.\\]|\.\.|<<|&(?: _)?)?\s*["'`])*"#,
    )
    .ok()
});
static OPENSSH_REST: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:[A-Za-z0-9+/=]|\\+(?:[nr] ?|/|u002[BbFf])|%2[BbFf]|\r?\n[ \t]*[A-Za-z0-9+/]{16}",
        r#"|["'`]\s*(?:[+.\\]|\.\.|<<|&(?: _)?)?\s*["'`])*"#,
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
        r#"\b[A-Za-z][A-Za-z0-9+.-]*://[^\s"'`<>()\\,|:;=#%\[\]]*"#,
        r#"(?:(?:[:;=#%&][^\s"'`<>()\\,|:;=#%&\[\]]{0,11})+(?P<end>[\s"'`<>()\\,|]|$))?"#,
        r"|\b(?i:sha256)[-:][A-Za-z0-9+/]{43}=?(?:[^A-Za-z0-9+/=]|$)",
        r"|\b(?i:sha384)[-:][A-Za-z0-9+/]{64}(?:[^A-Za-z0-9+/=]|$)",
        r"|\b(?i:sha512)[-:][A-Za-z0-9+/]{86}(?:==)?(?:[^A-Za-z0-9+/=]|$)",
        "|;base64,[A-Za-z0-9+/=]+",
        "|\\b(?:MIIBIjAN|MIIBojAN|MIICIjAN|MIGfMA0G|MFkwEwYH|MHYwEAYH|MIGbMBAG|MCowBQYD",
        "|AAAA(?:[BC]3Nz|E2Vj|[GI]nNr))",
        r#"(?:[A-Za-z0-9+/=]|\\{1,2}[nr/]|\r?\n[ \t]*[A-Za-z0-9+/]{16}|["'`]\s*(?:[+.\\]|\.\.|<<|&(?: _)?)?\s*["'`])*"#,
    ))
    .ok()
});
static CERTIFICATE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\bMII[A-Za-z][A-Za-z0-9+/][DTjz]CC[A-D][A-Za-z0-9+/]{2}gAwIBAgI",
        r#"(?:[A-Za-z0-9+/=]|\\{1,2}[nr/]|["'`]\s*(?:[+.\\]|\.\.|<<|&(?: _)?)?\s*["'`])*"#,
    ))
    .ok()
});
static ENCODED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(&format!(
        concat!(
            "(?m){start}[A-Za-z0-9+/]{{46,}}",
            r"(?:[ \t]*\r?\n[ \t]*[A-Za-z0-9+/]{{40,}})*",
            r"(?:={{1,2}}|[ \t]*\r?\n[ \t]*[A-Za-z0-9+/]+={{0,2}}[ \t\r]*$)?",
        ),
        start = ENCODED_START,
    ))
    .ok()
});
pub(super) const ENCODED_START: &str = "LS0tLS1CRUdJTi";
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
const KEY_FORMATS: [&str; 2] = [ENCRYPTION_FIELD, "b3BlbnNzaC1rZXktdjE"];
const ENCRYPTION_FIELD: &str = "DEK-Info";
const NEXT_BLOCK: &str = "-----BEGIN";
const NEAR_THE_FIELD: usize = 2 * FIRST_GAP;
const START_PARTS: [&str; 8] = [
    "IBA",
    "AgE",
    "CAQ",
    "KoZIhvcNAQ",
    "qhkiG9w0B",
    "qGSIb3DQE",
    "b3BlbnNzaC1rZXktdjEA",
    ENCRYPTION_FIELD,
];
const OPENSSH_START: &str = "b3Blbn";
const CUTS: [&str; 2] = ["...", "\u{2026}"];
const WORD: usize = 8;
const LONGEST_BEFORE_A_KEY: usize = 24;
const SHORTEST_DETACHED_OPENSSH: usize = 100;

fn pgp_start() -> String {
    format!(
        concat!(
            "(?:l[A-P]|x[Q-Zab])[AEIMQUYcgkosw048][E-G][L-Za-f]{any}{{4}}",
            "[ABQRghwx][AEIMYk-z]",
            "|(?:lQ|x[cd]){any}{{2}}B[C-HS-Xi-n]{any}{{5}}[BQ-TWZa-c]",
        ),
        any = ESCAPED_KEY_CHAR,
    )
}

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
    start: usize,
    text: &'a str,
}

impl Detached<'_> {
    fn first_line(&self) -> Range<usize> {
        let line = self.text.lines().next().unwrap_or_default();
        self.start..self.start + line.len()
    }

    fn is_whole(&self, text: &str) -> bool {
        if self.text.starts_with(ENCRYPTION_FIELD) {
            return text
                .get(self.start..text.floor_char_boundary(self.start + NEAR_THE_FIELD))
                .is_some_and(holds_a_key_near_the_field);
        }
        let shortest = if self.text.starts_with(OPENSSH_START) {
            SHORTEST_DETACHED_OPENSSH
        } else {
            SHORTEST_KEY
        };
        let chars = count_key_chars(self.text);
        !is_filled_up(self.text)
            && (chars >= shortest
                || key_chars_by_its_start(self.text) == Some(chars)
                || text
                    .get(self.start..text.floor_char_boundary(self.start + READ))
                    .is_some_and(|rest| goes_on_in_even_lines(rest, shortest)))
    }
}

fn holds_a_key_near_the_field(text: &str) -> bool {
    let next_key = KEY_START
        .as_ref()
        .and_then(|start| start.find_at(text, ENCRYPTION_FIELD.len()));
    let near = CUTS.iter().fold(
        text.get(..next_key.map_or(text.len(), |key| key.start()))
            .unwrap_or(text),
        |near, cut| near.split(cut).next().unwrap_or(near),
    );
    let Some(header) = HEADER.as_ref() else {
        return false;
    };
    let near = header.replace_all(near, " ");
    let near = CERTIFICATE
        .as_ref()
        .map_or(Cow::Borrowed(&*near), |other| other.replace_all(&near, " "));
    let near = without_public_text(near.split(NEXT_BLOCK).next().unwrap_or(&near));
    is_random(&key_at_start(&near), SHORTEST_KEY) || holds_a_long_run(&near, SHORTEST_KEY)
}

fn count_key_chars(text: &str) -> usize {
    let Some(escaped) = ESCAPED_CHAR.as_ref() else {
        return 0;
    };
    let plain = escaped.replace_all(text, "+");
    let mut chars = plain.chars().peekable();
    let mut count = 0;
    while let Some(c) = chars.next() {
        if c == '\\' {
            _ = chars.next_if(|next| matches!(next, 'n' | 'r'));
        } else if is_key_char(c) {
            count += 1;
        }
    }
    count
}

pub(super) fn is_filled_up(key: &str) -> bool {
    let start = key
        .get(..key.floor_char_boundary(FILLED_FROM_START))
        .unwrap_or(key);
    start.as_bytes().windows(FILLED).any(|run| {
        run.iter()
            .all(|char| char.is_ascii_alphanumeric() && run.first() == Some(char))
    })
}

fn goes_on_in_even_lines(text: &str, shortest: usize) -> bool {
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
    let mut end = first.end;
    let mut is_next = true;
    let mut follows_a_plain_line = false;
    let mut length = start.len();
    let mut last = start.clone();
    let whole = key_chars_by_its_start(&start);
    for (place, line) in lines {
        if length >= shortest || place.start > end + GAP || line.get(..3) == start.get(..3) {
            break;
        }
        let follows = is_next
            && text
                .get(end..place.start)
                .is_some_and(|gap| !CUTS.iter().any(|cut| gap.contains(cut)));
        if follows && line.len() < start.len() && whole == Some(length + line.len()) {
            return true;
        }
        is_next &= line.len() < WORD;
        if line == last {
            continue;
        }
        let is_as_wide = line.len() == start.len();
        if !is_key_piece(&line) {
            if is_as_wide && !follows_a_plain_line {
                end = place.end;
                follows_a_plain_line = true;
            }
            continue;
        }
        if is_as_wide {
            end = place.end;
            follows_a_plain_line = false;
            is_next = true;
            length += line.len();
            last = line;
        } else if line.len() < start.len()
            && SHORT_KEY_STARTS
                .iter()
                .any(|short| start.starts_with(short))
        {
            return length + line.len() >= shortest;
        }
    }
    length >= shortest
}

fn may_start_a_key(before: &str) -> bool {
    let near = before.floor_char_boundary(before.len().saturating_sub(LONGEST_BEFORE_A_KEY));
    before
        .get(near..)
        .zip(BEFORE_KEY.as_ref())
        .is_some_and(|(before, allowed)| allowed.is_match(before))
}

fn key_chars_by_its_start(start: &str) -> Option<usize> {
    let mut bits = start.strip_prefix('M')?.bytes().map(|char| match char {
        b'A'..=b'Z' => char - b'A',
        b'a'..=b'z' => char - b'a' + 26,
        b'0'..=b'9' => char - b'0' + 52,
        b'+' => 62,
        _ => 63,
    });
    let length = (bits.next()? & 15) << 4 | bits.next()? >> 2;
    (length < 128).then(|| ((usize::from(length) + 2) * 8).div_ceil(6))
}

pub(super) fn may_start_in(text: &str) -> bool {
    text.as_bytes().windows(2).any(|pair| {
        matches!(
            pair,
            [b'M', b'C'..=b'I']
                | [b'b', b'3']
                | [b'K', b'-']
                | [b'l', b'A'..=b'Q']
                | [b'x', b'Q'..=b'd']
        )
    })
}

fn detached(text: &str) -> impl Iterator<Item = Detached<'_>> {
    let may_hold_a_start = may_start_in(text)
        && (START_PARTS.iter().any(|part| text.contains(part))
            || PGP_START.as_ref().is_some_and(|pgp| pgp.is_match(text)));
    let mut from = 0;
    std::iter::from_fn(move || {
        if !may_hold_a_start {
            return None;
        }
        loop {
            let start = KEY_START.as_ref()?.find_at(text, from)?;
            from = start.end();
            if !may_start_a_key(text.get(..start.start())?) {
                continue;
            }
            let rest = if start.as_str().starts_with(OPENSSH_START) {
                &OPENSSH_REST
            } else {
                &KEY_REST
            };
            from += rest.as_ref()?.find(text.get(from..)?)?.len();
            return Some(Detached {
                start: start.start(),
                text: text.get(start.start()..from)?,
            });
        }
    })
}

pub(super) fn to_hide(text: &str) -> impl Iterator<Item = Range<usize>> {
    text.contains(HEADER_NAME)
        .then(|| blocks(text))
        .into_iter()
        .flatten()
        .filter(|block| block.body.contains(is_key_char))
        .map(|block| block.header.start..block.end())
        .chain(keys_to_hide(text))
        .chain(encoded_with(text, |plain| plain.contains(HEADER_NAME)))
}

pub(super) fn find_encoded(text: &str) -> impl Iterator<Item = Range<usize>> {
    encoded_with(text, |plain| !find(plain).is_empty())
}

fn encoded_with(text: &str, holds: fn(&str) -> bool) -> impl Iterator<Item = Range<usize>> {
    let runs = text.contains(ENCODED_START).then_some(ENCODED.as_ref());
    let runs = runs.flatten().into_iter();
    runs.flat_map(move |run| run.find_iter(text))
        .filter(move |run| {
            let is_blank = |char: char| char.is_ascii_whitespace();
            let run = run.as_str().replace(is_blank, "");
            let run = run.trim_end_matches('=');
            let whole = run.get(..run.len() - run.len() % 4).unwrap_or(run);
            STANDARD
                .decode(whole)
                .is_ok_and(|plain| holds(&String::from_utf8_lossy(&plain)))
        })
        .map(|run| run.range())
}

fn keys_to_hide(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut hidden_to = 0;
    detached(text).filter_map(move |key| {
        let start = key.start;
        let rest = text.get(start.max(hidden_to)..)?;
        (start >= hidden_to).then(|| {
            let end = if key.text.starts_with(ENCRYPTION_FIELD) {
                None
            } else {
                rest.find(FENCE)
            };
            hidden_to = start + end.unwrap_or(rest.len());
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
        blocks
            .partition_point(|block| block.header.end <= key)
            .checked_sub(1)
            .and_then(|last| blocks.get(last))
            .is_some_and(|block| key < block.end().min(block.header.end + FIRST_GAP))
    };
    let apart = detached(text)
        .filter(|key| !follows_a_header(key.start) && key.is_whole(text))
        .map(|key| key.first_line());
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
        holds_a_line(start)
            || is_random(&key_at_start(start), SHORTEST_KEY)
            || (self.closed || KEY_FORMATS.iter().any(|format| start.contains(format))) && {
                let rest = without_public_text(start);
                holds_a_long_run(&rest, LONG_RUN_CHARS) || self.closed && holds_pieces(&rest)
            }
    }
}

fn holds_a_line(text: &str) -> bool {
    let mut length = 0;
    for (at, c) in text.chars().enumerate() {
        length = if is_key_char(c) { length + 1 } else { 0 };
        if length == LONG_RUN_CHARS {
            return at < FIRST_GAP + LONG_RUN_CHARS;
        }
    }
    false
}

fn without_public_text(body: &str) -> Cow<'_, str> {
    PUBLIC_TEXT.as_ref().map_or(Cow::Borrowed(body), |other| {
        other.replace_all(body, " ${end}")
    })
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

fn holds_a_long_run(body: &str, shortest: usize) -> bool {
    let before_a_token = body.split(WEB_TOKEN_START).next().unwrap_or(body);
    LONG_RUN.as_ref().is_some_and(|run| {
        run.find_iter(before_a_token)
            .map(|run| run.as_str())
            .any(|run| is_random(run, shortest))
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

#[cfg(test)]
mod tests {
    use regex::Regex;

    use super::{KEY_START, PGP_START, START_PARTS, holds_a_line, may_start_in};
    use crate::generate::Random;

    #[test]
    fn a_line_of_a_key_is_found_as_the_pattern_finds_it() {
        let pattern = Regex::new("^(?s:.{0,300}?)[A-Za-z0-9+/]{40}").unwrap();
        let mut random = Random::new(7);
        let mut found = 0;
        for _ in 0..4000 {
            let mut text = String::new();
            for _ in 0..=random.below(4) {
                let filler = ["\n", " ", "-", "\u{e4}"][random.below(4)];
                text.push_str(&filler.repeat(random.below(150)));
                text.extend("a+/9Z".chars().cycle().take(36 + random.below(9)));
            }
            let holds = holds_a_line(&text);
            assert_eq!(holds, pattern.is_match(&text), "{text:?}");
            found += usize::from(holds);
        }
        assert!((500..3500).contains(&found), "{found}");
    }

    #[test]
    fn the_quick_look_for_a_key_passes_every_start_of_one() {
        for start in [
            "MIIEpAIBAAKCAQEA",
            "MIIBOgIBADAN",
            "MIIEvQIBADAN",
            "MIGkAgEBBDCk",
            "MIG2AgEAMBAG",
            "MHcCAQEEIBkg",
            "MC4CAQAwBQYDK2V",
            "MDkCAQEwBQYDK2V",
            "MFgwGwYJKoZIhvcNAQUDMA4",
            "MIIFHDBOBgkqhkiG9w0BBQ0w",
            "MIHsMFcGCSqGSIb3DQEFDTBK",
            "b3BlbnNzaC1rZXktdjEA",
            "DEK-Info: AES-256-CBC,0123456789ABCDEF",
            "lFgEay4/oRYJ",
            "lIwFay5CMBYAAAA/",
            "lQOYBGsuP5gB",
        ] {
            let is_start = KEY_START.as_ref().is_some_and(|key| key.is_match(start));
            assert!(is_start, "{start}");
            assert!(may_start_in(start), "{start}");
            assert!(
                START_PARTS.iter().any(|part| start.contains(part))
                    || PGP_START.as_ref().is_some_and(|pgp| pgp.is_match(start)),
                "{start}"
            );
        }
        assert!(!may_start_in("a line of code, Main and b"));
    }
}
