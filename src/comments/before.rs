use super::{
    CLIKE, Lexed, Syntax, is_identifier_before, lex, make, rust_literal, skip_quoted, skip_regex,
    starts_regex, triple_string,
};
use crate::generate::Random;
use crate::lang::Lang;

const COMPARED_UP_TO: usize = 2048;

pub(super) fn compare(text: &str, syntax: Syntax, rust: bool, found: &Lexed) {
    if text.len() > COMPARED_UP_TO {
        return;
    }
    let mut lexer = OldLexer {
        text,
        bytes: text.as_bytes(),
        syntax,
        rust,
        found: Lexed::default(),
        end: 0,
        last: None,
    };
    lexer.code(0, false);
    let mut old = lexer.found;
    old.strings.dedup();
    assert_eq!(found.comments, old.comments, "{text:?}");
    let mut strings = found.strings.clone();
    strings.dedup();
    assert_eq!(strings, old.strings, "{text:?}");
}

struct OldLexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    syntax: Syntax,
    rust: bool,
    found: Lexed,
    end: usize,
    last: Option<usize>,
}

impl OldLexer<'_> {
    fn code(&mut self, from: usize, until_brace: bool) {
        let (bytes, syntax, rust) = (self.bytes, self.syntax, self.rust);
        let mut depth = 0_usize;
        let mut i = from;
        while let Some(&byte) = bytes.get(i) {
            if syntax.escapes_outside_strings && byte == b'\\' {
                self.last = Some(i);
                i += 2;
                continue;
            }
            if let Some(next) = self.literal(i) {
                i = self.string(i, next);
                continue;
            }
            if syntax.javascript && byte == b'`' {
                i = self.template(i);
                self.last = i.checked_sub(1);
                continue;
            }
            if syntax.javascript && byte == b'/' && starts_regex(bytes, i, self.last) {
                i = self.string(i, skip_regex(bytes, i));
                continue;
            }
            if syntax.quotes.contains(&byte) {
                if !(rust || syntax.quotes == CLIKE.quotes)
                    || byte != b'\''
                    || !is_identifier_before(bytes, i)
                {
                    let multiline = byte == b'`' || (byte == b'"' && !syntax.javascript);
                    i = self.string(i, skip_quoted(bytes, i, byte, multiline));
                    continue;
                }
                self.last = Some(i);
                i += 1;
                continue;
            }
            if until_brace {
                match byte {
                    b'{' => depth += 1,
                    b'}' if depth == 0 => {
                        self.end = i + 1;
                        return;
                    }
                    b'}' => depth -= 1,
                    _ => {}
                }
            }
            if let Some(end) = self.comment(i) {
                self.found.comments.push(make(self.text, i, end));
                i = end;
                continue;
            }
            if !byte.is_ascii_whitespace() {
                self.last = Some(i);
            }
            i += 1;
        }
        self.end = bytes.len();
    }

    fn string(&mut self, start: usize, end: usize) -> usize {
        self.found.strings.push((start, end));
        self.last = end.checked_sub(1);
        end
    }

    fn literal(&self, i: usize) -> Option<usize> {
        if self.rust {
            return rust_literal(self.bytes, i);
        }
        if self.syntax.triple_quotes {
            return triple_string(self.bytes, i);
        }
        None
    }

    fn template(&mut self, open: usize) -> usize {
        let bytes = self.bytes;
        let mut segment = open;
        let mut i = open + 1;
        while let Some(&byte) = bytes.get(i) {
            match byte {
                b'\\' => i += 2,
                b'`' => {
                    self.found.strings.push((segment, i + 1));
                    return i + 1;
                }
                b'$' if bytes.get(i + 1) == Some(&b'{') => {
                    self.found.strings.push((segment, i + 2));
                    self.last = Some(i + 1);
                    self.code(i + 2, true);
                    i = self.end;
                    segment = i.saturating_sub(1);
                }
                _ => i += 1,
            }
        }
        self.found.strings.push((segment, bytes.len()));
        bytes.len()
    }

    fn comment(&self, i: usize) -> Option<usize> {
        let (bytes, syntax) = (self.bytes, self.syntax);
        let rest = bytes.get(i..)?;
        if !syntax.block_open.is_empty() && rest.starts_with(syntax.block_open.as_bytes()) {
            return Some(old_block_end(bytes, i, syntax));
        }
        let marker = syntax
            .line
            .iter()
            .find(|marker| rest.starts_with(marker.as_bytes()))?;
        let preceded_ok = !syntax.hash_needs_space
            || i == 0
            || bytes.get(i - 1).is_some_and(u8::is_ascii_whitespace);
        if !preceded_ok || (marker == &"#" && self.rust) {
            return None;
        }
        Some(memchr::memchr(b'\n', rest).map_or(bytes.len(), |nl| i + nl))
    }
}

fn old_block_end(bytes: &[u8], start: usize, syntax: Syntax) -> usize {
    let open = syntax.block_open.as_bytes();
    let close = syntax.block_close.as_bytes();
    let mut depth = 0_usize;
    let mut i = start;
    while i < bytes.len() {
        let rest = bytes.get(i..).unwrap_or(&[]);
        if rest.starts_with(open) && (syntax.nested || depth == 0) {
            depth += 1;
            i += open.len();
        } else if rest.starts_with(close) {
            depth = depth.saturating_sub(1);
            i += close.len();
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    bytes.len()
}

const PIECES: [&str; 52] = [
    "`",
    "`",
    "${",
    "${",
    "{",
    "}",
    "}",
    "\\",
    "\\`",
    "\\$",
    "$",
    "\"",
    "'",
    "//",
    "/*",
    "*/",
    "/",
    "[",
    "]",
    "#",
    " #",
    "#!",
    "--",
    "\"\"\"",
    "'''",
    "r\"",
    "r#\"",
    "\"#",
    "br##\"",
    "\"##",
    "c\"",
    "b'",
    "'a",
    "'a'",
    "'\\''",
    "'\u{e9}'",
    "\n",
    "\n",
    "\r\n",
    " ",
    " ",
    "a",
    "return",
    "typeof ",
    "x_",
    ")",
    "=",
    "\u{e9}",
    "\u{1f980}",
    "<!--",
    "-->",
    "<script>",
];

const LANGS: [Lang; 10] = [
    Lang::JavaScript,
    Lang::JavaScript,
    Lang::TypeScript,
    Lang::Rust,
    Lang::Python,
    Lang::Shell,
    Lang::Sql,
    Lang::Go,
    Lang::Vue,
    Lang::Toml,
];

#[test]
fn comments_and_strings_are_found_like_the_old_lexer_did() {
    let (mut comments, mut strings) = (0, 0);
    for seed in 0..60_000 {
        let random = &mut Random::new(seed);
        let lang = LANGS[random.below(LANGS.len())];
        let found = lex(&random.text(&PIECES, 40), lang);
        comments += found.comments.len();
        strings += found.strings.len();
    }
    assert!(
        comments > 20_000 && strings > 20_000,
        "{comments} {strings}"
    );
}
