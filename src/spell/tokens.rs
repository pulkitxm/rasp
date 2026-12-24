use typos::tokens::{Case, Identifier, Tokenizer, Word};
use typos::{Dictionary, Status, Typo};

const NEVER_LONGER: usize = 1023;
const SHORTEST_HASH: usize = 32;
const SHORTEST_PLAIN_BASE64: usize = 90;
const SHORTEST_JWT_PART: usize = 20;
const SSH_KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAI";
const SSH_KEY_REST: usize = 43;
const UUID_PARTS: [usize; 5] = [8, 4, 4, 4, 12];

const WORD: u16 = 1;
const LOWER_HEX: u16 = 1 << 1;
const UPPER_HEX: u16 = 1 << 2;
const DIGIT: u16 = 1 << 3;
const NUMBER: u16 = 1 << 4;
const HEX_NUMBER: u16 = 1 << 5;
const BASE64: u16 = 1 << 6;
const JWT: u16 = 1 << 7;
const SCHEME: u16 = 1 << 8;
const LOCAL: u16 = 1 << 9;
const DOMAIN: u16 = 1 << 10;
const PATH: u16 = 1 << 11;
const SEPARATOR: u16 = 1 << 12;

static CLASSES: [u16; 128] = classes();

const fn is_one_of(byte: u8, set: &[u8]) -> bool {
    let mut rest = set;
    while let [first, tail @ ..] = rest {
        if *first == byte {
            return true;
        }
        rest = tail;
    }
    false
}

const fn classes_of(byte: u8) -> u16 {
    let (letter, digit) = (byte.is_ascii_alphabetic(), byte.is_ascii_digit());
    let any = letter || digit;
    let is_separator = !any && !is_one_of(byte, b"_\\%#");
    let number = digit || is_one_of(byte, b"_'");
    let flags = [
        (any || byte == b'_', WORD),
        (digit || matches!(byte, b'a'..=b'f'), LOWER_HEX),
        (digit || matches!(byte, b'A'..=b'F'), UPPER_HEX),
        (digit, DIGIT),
        (number, NUMBER),
        (number || byte.is_ascii_hexdigit(), HEX_NUMBER),
        (any || is_one_of(byte, b"+/"), BASE64),
        (any || is_one_of(byte, b"_-"), JWT),
        (
            digit || byte.is_ascii_lowercase() || is_one_of(byte, b"+.-"),
            SCHEME,
        ),
        (any || is_one_of(byte, b"!#$%&'*+-/=?^_`{|}~()."), LOCAL),
        (any || is_one_of(byte, b"-()."), DOMAIN),
        (any || is_one_of(byte, b"-._~!$&'()*+,;=%:@/?#"), PATH),
        (is_separator, SEPARATOR),
    ];
    let mut found = 0;
    let mut rest: &[(bool, u16)] = &flags;
    while let [(is_set, class), tail @ ..] = rest {
        if *is_set {
            found |= *class;
        }
        rest = tail;
    }
    found
}

#[expect(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    reason = "runs while compiling, over the 128 ASCII bytes"
)]
const fn classes() -> [u16; 128] {
    let mut table = [0; 128];
    let mut byte = 0;
    while byte < table.len() {
        table[byte] = classes_of(byte as u8);
        byte += 1;
    }
    table
}

fn is(byte: u8, class: u16) -> bool {
    CLASSES
        .get(usize::from(byte))
        .is_some_and(|classes| classes & class != 0)
}

#[derive(Clone, Copy, Default)]
struct Run {
    start: usize,
    end: usize,
}

#[derive(Default)]
struct Runs {
    local: Run,
    user: Run,
    password: Run,
    scheme: Run,
    host: Run,
    mail_host: Run,
    base64: Run,
    jwt: Run,
    path: Run,
}

struct Scanner<'c> {
    text: &'c str,
    at: usize,
    offset: usize,
    runs: Runs,
}

impl<'c> Scanner<'c> {
    fn new(text: &'c str, offset: usize) -> Self {
        Self {
            text,
            at: 0,
            offset,
            runs: Runs::default(),
        }
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.text.as_bytes().get(at).copied()
    }

    fn is_at(&self, at: usize, byte: u8) -> bool {
        self.byte(at) == Some(byte)
    }

    fn has(&self, at: usize, expected: &str) -> bool {
        self.text
            .as_bytes()
            .get(at..)
            .is_some_and(|rest| rest.starts_with(expected.as_bytes()))
    }

    fn end_of(&self, from: usize, class: u16) -> usize {
        let rest = self.text.as_bytes().get(from..).unwrap_or_default();
        let len = rest.iter().position(|byte| !is(*byte, class));
        from + len.unwrap_or(rest.len())
    }

    fn end_within(&self, from: usize, class: u16, longest: usize) -> usize {
        let rest = self.text.as_bytes().get(from..).unwrap_or_default();
        from + rest
            .iter()
            .take(longest)
            .take_while(|byte| is(**byte, class))
            .count()
    }

    fn known_end(&mut self, from: usize, class: u16, run: fn(&mut Runs) -> &mut Run) -> usize {
        let known = *run(&mut self.runs);
        if (known.start..known.end).contains(&from) {
            return known.end;
        }
        let end = self.end_of(from, class);
        *run(&mut self.runs) = Run { start: from, end };
        end
    }

    fn end_where(&self, from: usize, ascii: u16, other: fn(char) -> bool) -> usize {
        let mut at = from;
        loop {
            at = self.end_of(at, ascii);
            match self.char_beyond_ascii(at) {
                Some(found) if other(found) => at += found.len_utf8(),
                _ => return at,
            }
        }
    }

    fn char_beyond_ascii(&self, at: usize) -> Option<char> {
        let rest = self.text.get(at..)?;
        rest.chars().next().filter(|found| !found.is_ascii())
    }

    fn word_end(&self, from: usize) -> usize {
        self.end_where(from, WORD, unicode_ident::is_xid_continue)
    }

    fn separator_end(&self, from: usize) -> usize {
        self.end_where(from, SEPARATOR, |found| {
            !unicode_ident::is_xid_continue(found)
        })
    }

    fn closed(&self, end: usize) -> Option<usize> {
        let starts_word = match self.byte(end) {
            None => return Some(end),
            Some(byte) if byte.is_ascii() => is(byte, WORD),
            Some(_) => self
                .char_beyond_ascii(end)
                .is_some_and(unicode_ident::is_xid_continue),
        };
        (!starts_word).then(|| self.separator_end(end))
    }

    fn ignored(&mut self, from: usize) -> Option<usize> {
        let first = self.byte(from)?;
        self.uuid(from)
            .or_else(|| self.email(from))
            .or_else(|| self.url(from))
            .or_else(|| self.jwt(from))
            .or_else(|| self.ssh_key(from))
            .or_else(|| self.base64(from))
            .or_else(|| self.hash(from))
            .or_else(|| self.number(from, first))
            .or_else(|| match first {
                b'#' => self.color(from),
                b'\\' => self.escape(from),
                b'%' => self.printf(from),
                _ => None,
            })
            .or_else(|| self.other(from, first))
    }

    fn uuid(&self, from: usize) -> Option<usize> {
        if !self.is_at(from + UUID_PARTS[0], b'-') {
            return None;
        }
        [LOWER_HEX, UPPER_HEX]
            .into_iter()
            .find_map(|class| {
                let mut at = from;
                for (index, len) in UUID_PARTS.into_iter().enumerate() {
                    if index > 0 {
                        at = self.is_at(at, b'-').then_some(at + 1)?;
                    }
                    let end = self.end_within(at, class, len);
                    at = (end == at + len).then_some(end)?;
                }
                Some(at)
            })
            .and_then(|end| self.closed(end))
    }

    fn email(&mut self, from: usize) -> Option<usize> {
        let at = self.known_end(from, LOCAL, |runs| &mut runs.local);
        if !(1..=NEVER_LONGER).contains(&(at - from)) || !self.is_at(at, b'@') {
            return None;
        }
        let end = self.known_end(at + 1, DOMAIN, |runs| &mut runs.mail_host);
        (end > at + 1).then(|| self.closed(end)).flatten()
    }

    fn user_info(&mut self, from: usize, run: fn(&mut Runs) -> &mut Run) -> Option<usize> {
        let mut end = self.known_end(from, LOCAL, run);
        if !(1..=NEVER_LONGER).contains(&(end - from)) {
            return None;
        }
        if self.is_at(end, b':') {
            let password = end + 1;
            end = self
                .known_end(password, LOCAL, |runs| &mut runs.password)
                .min(password + NEVER_LONGER);
        }
        self.is_at(end, b'@').then_some(end + 1)
    }

    fn url(&mut self, from: usize) -> Option<usize> {
        let scheme = self.known_end(from, SCHEME, |runs| &mut runs.scheme);
        let has_scheme = (1..=NEVER_LONGER).contains(&(scheme - from)) && self.has(scheme, "://");
        let (start, user) = if has_scheme {
            let after: fn(&mut Runs) -> &mut Run = |runs| &mut runs.user;
            (scheme + 3, after)
        } else {
            let here: fn(&mut Runs) -> &mut Run = |runs| &mut runs.local;
            (from, here)
        };
        let host = self.user_info(start, user).unwrap_or(start);
        let mut end = self
            .known_end(host, DOMAIN, |runs| &mut runs.host)
            .min(host + NEVER_LONGER);
        if end == host {
            return None;
        }
        if self.is_at(end, b':') {
            let port = self.end_within(end + 1, DIGIT, NEVER_LONGER);
            if port > end + 1 {
                end = port;
            }
        }
        if !self.is_at(end, b'/') {
            return None;
        }
        let end = self.known_end(end + 1, PATH, |runs| &mut runs.path);
        self.closed(end)
    }

    fn jwt(&mut self, from: usize) -> Option<usize> {
        if !self.has(from, "ey") {
            return None;
        }
        let first = self.known_end(from, JWT, |runs| &mut runs.jwt);
        if first < from + 2 + SHORTEST_JWT_PART || !self.has(first, ".ey") {
            return None;
        }
        let second = self.end_of(first + 3, JWT);
        if second < first + 3 + SHORTEST_JWT_PART || !self.is_at(second, b'.') {
            return None;
        }
        let end = self.end_of(second + 1, JWT);
        (end > second + SHORTEST_JWT_PART)
            .then(|| self.closed(end))
            .flatten()
    }

    fn ssh_key(&self, from: usize) -> Option<usize> {
        if !self.has(from, SSH_KEY) {
            return None;
        }
        let rest = from + SSH_KEY.len();
        let end = self.end_within(rest, BASE64, SSH_KEY_REST);
        (end == rest + SSH_KEY_REST)
            .then(|| self.closed(end))
            .flatten()
    }

    fn base64(&mut self, from: usize) -> Option<usize> {
        let end = self.known_end(from, BASE64, |runs| &mut runs.base64);
        let len = end - from;
        if len == 0 {
            return None;
        }
        let padding = (4 - len % 4) % 4;
        if padding == 0 && len < SHORTEST_PLAIN_BASE64 {
            let taken = self.text.as_bytes().get(from..end)?;
            if !taken.iter().any(|byte| matches!(byte, b'/' | b'+')) {
                return None;
            }
        }
        (0..padding)
            .all(|at| self.is_at(end + at, b'='))
            .then(|| self.closed(end + padding))
            .flatten()
    }

    fn hash(&self, from: usize) -> Option<usize> {
        [LOWER_HEX, UPPER_HEX]
            .into_iter()
            .map(|class| self.end_of(from, class))
            .find(|end| end - from >= SHORTEST_HASH)
            .and_then(|end| self.closed(end))
    }

    fn number(&self, from: usize, first: u8) -> Option<usize> {
        if !is(first, NUMBER) {
            return None;
        }
        self.ordinal(from)
            .or_else(|| self.hexadecimal(from))
            .or_else(|| self.closed(self.end_of(from, NUMBER)))
    }

    fn underscores_end(&self, from: usize) -> usize {
        let rest = self.text.as_bytes().get(from..).unwrap_or_default();
        from + rest.iter().take_while(|byte| **byte == b'_').count()
    }

    fn ordinal(&self, from: usize) -> Option<usize> {
        let digits = self.underscores_end(from);
        let end = self.end_of(digits, DIGIT);
        if end == digits
            || !["st", "nd", "rd", "th"]
                .iter()
                .any(|suffix| self.has(end, suffix))
        {
            return None;
        }
        self.closed(self.underscores_end(end + 2))
    }

    fn hexadecimal(&self, from: usize) -> Option<usize> {
        if !self.has(from, "0x") && !self.has(from, "0X") {
            return None;
        }
        let end = self.end_of(from + 2, HEX_NUMBER);
        (end > from + 2)
            .then(|| self.closed(self.word_end(end)))
            .flatten()
    }

    fn color(&self, from: usize) -> Option<usize> {
        [LOWER_HEX, UPPER_HEX].into_iter().find_map(|class| {
            let end = self.end_within(from + 1, class, 8);
            (end >= from + 4).then(|| self.closed(end)).flatten()
        })
    }

    fn escape(&self, from: usize) -> Option<usize> {
        let rest = self.text.as_bytes().get(from..)?;
        let slashes = rest
            .iter()
            .take(NEVER_LONGER)
            .take_while(|byte| **byte == b'\\')
            .count();
        self.closed(self.word_end(from + slashes))
    }

    fn printf(&self, from: usize) -> Option<usize> {
        let end = self.word_end(from + 1);
        (end > from + 1).then(|| self.closed(end)).flatten()
    }

    fn other(&self, from: usize, first: u8) -> Option<usize> {
        if first.is_ascii() {
            return (!is(first, WORD)).then(|| self.separator_end(from + 1));
        }
        let found = self.char_beyond_ascii(from)?;
        (!unicode_ident::is_xid_continue(found))
            .then(|| self.separator_end(from + found.len_utf8()))
    }
}

impl<'c> Iterator for Scanner<'c> {
    type Item = Identifier<'c>;

    fn next(&mut self) -> Option<Identifier<'c>> {
        while let Some(end) = self.ignored(self.at) {
            self.at = end;
        }
        let start = self.at;
        let end = self.word_end(start);
        self.at = end;
        let token = self
            .text
            .get(start..end)
            .filter(|token| !token.is_empty())?;
        Some(Identifier::new_unchecked(
            token,
            Case::None,
            self.offset + start,
        ))
    }
}

pub(super) fn check<'c>(
    content: &'c [u8],
    tokenizer: &'c Tokenizer,
    dictionary: &'c dyn Dictionary,
) -> impl Iterator<Item = Typo<'c>> {
    identifiers(tokenizer, content).flat_map(move |identifier| {
        let whole = dictionary.correct_ident(identifier);
        let words = whole
            .is_none()
            .then(|| identifier.split())
            .into_iter()
            .flatten()
            .filter_map(move |word: Word<'c>| {
                found(word.token(), word.offset(), dictionary.correct_word(word)?)
            });
        whole
            .and_then(|status| found(identifier.token(), identifier.offset(), status))
            .into_iter()
            .chain(words)
    })
}

fn found<'c>(token: &'c str, offset: usize, corrections: Status<'c>) -> Option<Typo<'c>> {
    (!corrections.is_valid()).then(|| Typo {
        byte_offset: offset,
        typo: token.into(),
        corrections,
    })
}

fn identifiers<'c>(
    tokenizer: &'c Tokenizer,
    content: &'c [u8],
) -> Box<dyn Iterator<Item = Identifier<'c>> + 'c> {
    if let Ok(text) = std::str::from_utf8(content)
        && (text.is_ascii() || reads_unicode(tokenizer))
    {
        return Box::new(Scanner::new(text, 0));
    }
    if !reads_unicode(tokenizer) {
        return Box::new(tokenizer.parse_bytes(content));
    }
    let mut offset = 0;
    Box::new(content.utf8_chunks().flat_map(move |chunk| {
        let start = offset;
        offset += chunk.valid().len() + chunk.invalid().len();
        Scanner::new(chunk.valid(), start)
    }))
}

fn reads_unicode(tokenizer: &Tokenizer) -> bool {
    tokenizer.parse_str("\u{e9}").next().is_some()
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
mod tests;
