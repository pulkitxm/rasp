use std::collections::BTreeMap;

const EFFORT_PER_BYTE: usize = 64;
const NOTE_WORDS: [&[u8]; 6] = [b"prompt", b"pro", b"remark", b"rem", b"host", b"define"];
const DOCUMENT_WORDS: [&[u8]; 2] = [b"doc", b"document"];
const NOTE_SIGNS: &[u8] = br"\.:@!";

pub(super) fn never_closed(text: &str) -> bool {
    Readings::new(text.as_bytes()).all_stay_open()
}

struct Readings<'a> {
    text: &'a [u8],
    open: BTreeMap<usize, usize>,
    effort: usize,
}

impl<'a> Readings<'a> {
    fn new(text: &'a [u8]) -> Self {
        Self {
            text,
            open: BTreeMap::from([(0, 0)]),
            effort: text.len().saturating_mul(EFFORT_PER_BYTE),
        }
    }

    fn all_stay_open(mut self) -> bool {
        while let Some((at, depth)) = self.open.pop_first() {
            let Some(byte) = self.text.get(at) else {
                return depth > 0;
            };
            if self.effort == 0 {
                return false;
            }
            self.note(at, depth);
            if !self.step(at, *byte, depth) {
                return false;
            }
        }
        true
    }

    fn step(&mut self, at: usize, byte: u8, depth: usize) -> bool {
        match byte {
            b'\'' | b'"' | b'`' => return self.string(at, byte, depth),
            b'(' => self.reach(at + 1, depth + 1),
            b')' => self.reach(at + 1, depth.saturating_sub(1)),
            b';' => {
                if let Some(data) = self.end_of_data(at) {
                    self.reach(data, depth);
                }
                self.reach(at + 1, depth);
            }
            b'-' if self.at(at).starts_with(b"--") => {
                self.skip_line(at, depth);
                if self
                    .text
                    .get(at + 2)
                    .is_some_and(|next| !next.is_ascii_whitespace())
                {
                    self.reach(at + 2, depth);
                }
            }
            b'/' if self.at(at).starts_with(b"/*") => {
                let Some(end) = self.find(at + 2, b"*/") else {
                    return false;
                };
                self.reach(end, depth);
                if let Some(end) = self.nested_comment(at) {
                    self.reach(end, depth);
                }
            }
            b'/' if self.at(at).starts_with(b"//") => {
                self.skip_line(at, depth);
                self.reach(at + 1, depth);
            }
            b'#' | b'\\' => {
                self.skip_line(at, depth);
                self.reach(at + 1, depth);
            }
            b'{' => {
                if let Some(end) = self.find(at + 1, b"}") {
                    self.reach(end, depth);
                }
                self.reach(at + 1, depth);
            }
            b'[' => {
                if let Some(end) = self.quoted(at + 1, b']', false) {
                    self.reach(end, depth);
                }
                self.reach(at + 1, depth);
            }
            b'$' => {
                if let Some(end) = self.dollar_quoted(at) {
                    self.reach(end, depth);
                }
                self.reach(at + 1, depth);
            }
            _ => self.reach(at + 1, depth),
        }
        true
    }

    fn skip_line(&mut self, at: usize, depth: usize) {
        let end = self.end_of_line(at);
        self.reach(end, depth);
    }

    fn string(&mut self, at: usize, quote: u8, depth: usize) -> bool {
        let ends = [
            self.quoted(at + 1, quote, false),
            self.quoted(at + 1, quote, true),
            self.tripled(at, quote),
            self.delimited(at),
        ];
        for end in ends.into_iter().flatten() {
            self.reach(end, depth);
        }
        ends.iter().any(Option::is_some)
    }

    fn reach(&mut self, at: usize, depth: usize) {
        let at = at.min(self.text.len());
        _ = self
            .open
            .entry(at)
            .and_modify(|known| *known = depth.min(*known))
            .or_insert(depth);
    }

    fn at(&self, at: usize) -> &'a [u8] {
        self.text.get(at..).unwrap_or_default()
    }

    const fn spend(&mut self, bytes: usize) {
        self.effort = self.effort.saturating_sub(bytes + 1);
    }

    fn find(&mut self, from: usize, end: &[u8]) -> Option<usize> {
        let rest = self.at(from);
        let found = memchr::memmem::find(rest, end);
        self.spend(found.unwrap_or(rest.len()));
        found.map(|found| from + found + end.len())
    }

    fn end_of_line(&mut self, at: usize) -> usize {
        let rest = self.at(at);
        let length = memchr::memchr2(b'\n', b'\r', rest).unwrap_or(rest.len());
        self.spend(length);
        at + length
    }

    fn quoted(&mut self, from: usize, end: u8, escapes: bool) -> Option<usize> {
        let mut at = from;
        loop {
            let rest = self.at(at);
            let found = if escapes {
                memchr::memchr2(end, b'\\', rest)
            } else {
                memchr::memchr(end, rest)
            };
            self.spend(found.unwrap_or(rest.len()));
            at += found?;
            if self.text.get(at) == Some(&b'\\') && escapes || self.text.get(at + 1) == Some(&end) {
                at += 2;
            } else {
                return Some(at + 1);
            }
        }
    }

    fn tripled(&mut self, at: usize, quote: u8) -> Option<usize> {
        let quotes = [quote; 3];
        self.at(at)
            .starts_with(&quotes)
            .then(|| self.find(at + 3, &quotes))
            .flatten()
    }

    fn delimited(&mut self, at: usize) -> Option<usize> {
        let before = self.text.get(at.checked_sub(1)?)?;
        if !before.eq_ignore_ascii_case(&b'q') {
            return None;
        }
        let close = match self.text.get(at + 1)? {
            b'(' => b')',
            b'[' => b']',
            b'{' => b'}',
            b'<' => b'>',
            same => *same,
        };
        self.find(at + 2, &[close, b'\''])
    }

    fn dollar_quoted(&mut self, at: usize) -> Option<usize> {
        let name = self
            .at(at + 1)
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_' || !byte.is_ascii())
            .count();
        let tag = self.text.get(at..at + name + 2)?;
        (tag.last() == Some(&b'$'))
            .then(|| self.find(at + tag.len(), tag))
            .flatten()
    }

    fn nested_comment(&mut self, from: usize) -> Option<usize> {
        let mut depth = 0_usize;
        let mut at = from;
        loop {
            let rest = self.at(at);
            let found = memchr::memchr2_iter(b'/', b'*', rest)
                .find(|found| matches!(rest.get(*found..found + 2), Some(b"/*" | b"*/")));
            self.spend(found.unwrap_or(rest.len()));
            at += found?;
            depth = if self.text.get(at) == Some(&b'/') {
                depth + 1
            } else {
                depth - 1
            };
            at += 2;
            if depth == 0 {
                return Some(at);
            }
        }
    }

    fn note(&mut self, at: usize, depth: usize) {
        let word = self
            .at(at)
            .iter()
            .take_while(|byte| byte.is_ascii_alphabetic())
            .count();
        let end = at + word;
        self.spend(word);
        let is = |known: &&[u8]| {
            self.text
                .get(at..end)
                .is_some_and(|word| word.eq_ignore_ascii_case(known))
        };
        let sign = self
            .at(at)
            .first()
            .is_some_and(|byte| NOTE_SIGNS.contains(byte));
        let (note, document, data) = (
            sign || NOTE_WORDS.iter().any(is),
            DOCUMENT_WORDS.iter().any(is),
            is(&b"format".as_slice()),
        );
        if data {
            let line = self.end_of_line(end);
            let name = self.text.get(end..line).unwrap_or_default().trim_ascii();
            if !name.is_empty() && name.iter().all(u8::is_ascii_alphanumeric) {
                self.reach(self.text.len(), depth);
            }
        }
        if (note || document) && self.starts_line(at) {
            self.skip_line(at, depth);
            if document {
                let end = self.find(at, b"\n#").unwrap_or(self.text.len());
                self.reach(end, depth);
            }
        }
    }

    fn starts_line(&mut self, at: usize) -> bool {
        let before = self.text.get(..at).unwrap_or_default();
        let indent = before
            .iter()
            .rev()
            .take_while(|byte| matches!(byte, b' ' | b'\t'))
            .count();
        self.spend(indent);
        before
            .get(..at - indent)
            .and_then(<[u8]>::last)
            .is_none_or(|byte| matches!(byte, b'\n' | b'\r'))
    }

    fn end_of_data(&mut self, at: usize) -> Option<usize> {
        let before = self.text.get(at.saturating_sub(4096)..at)?;
        self.spend(before.len());
        _ = memchr::memmem::find(&before.to_ascii_lowercase(), b"stdin")?;
        Some(self.find(at, b"\n\\.").unwrap_or(self.text.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::never_closed;

    #[test]
    fn a_bracket_that_no_reading_closes_counts() {
        for text in [
            "select from where ((;",
            "select a from b where (c = 1;\nselect ')';",
            "select (a -- )\n;",
            "select (a /* ) */;",
            "select ($$ ) $$;",
            "select \u{e9}t\u{e9}, (",
            "create table s (id bigint default nextval('users_id_seq'::regclass), name text;",
            "create table s (\n  prompt text,\n  a int;\nselect 1;",
        ] {
            assert!(never_closed(text), "{text}");
        }
    }

    #[test]
    fn a_bracket_that_some_database_closes_does_not_count() {
        for text in [
            "",
            "select (a);",
            "select 'it\\'s (';",
            "select '(\\'",
            "# note (\nselect 1;",
            "// note (\nselect 1;",
            "select [odd ( name] from t;",
            "select [a]] (b] from [t];",
            "select '(' || \"(\" || `(`;",
            "select $body$ ( $body$;",
            "select $\u{e9}$ ( $\u{e9}$;",
            "select abs(5--3);",
            "create table t (a$$ int);",
            "select count(sys.x$ksp$tab) from dual;",
            "select regexp_replace(name, E'it\\'s', '\\') from users;",
            "/* outer /* inner */ still ( here */ select 1::int as a, x -> 5 from t;",
            "select '''it's (a''' as x;",
            ".print a list (first\nselect 1;",
            "PRO a list (first\nselect 1;",
            "PROMPT it's a list (first\nselect 1;",
            "  REM a list (first\r\nselect 1;",
            ":setvar a (\nselect 1;",
            "\\echo (\nselect 1;",
            "select 1 \\echo (\n;",
            "COPY t (a) FROM stdin;\n:(;\n\\.\nselect 1;",
            "select q'[it's (]' from dual;",
            "select nq'!it's (!' from dual;",
            "select a) from b;",
            "create rule r as on insert to t do also (select 1; select 2);",
            "CREATE MACRO m AS (select 1; select 2;);",
            "for (int i = 0; i < n; i++) {}",
            "{ note one ( ; } select 1;",
            "DOC\n  Run this script (as SYS;\n#\nselect 1;",
            "INSERT INTO t FORMAT CSV\n1,\"a\",:(\n",
            "COPY t FROM STDIN WITH (FORMAT csv, DELIMITER ';');\n1;sad :(;2\n\\.\nselect 1;",
            "'",
            "$",
            "[",
            "/*",
        ] {
            assert!(!never_closed(text), "{text}");
        }
    }

    #[test]
    fn a_large_file_takes_little_time() {
        let started = std::time::Instant::now();
        for part in ["$a$", "'\\", "\"", "[", "/*", "(", "q'(", "#", "$a$b$"] {
            _ = never_closed(&part.repeat(200_000));
        }
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }
}
