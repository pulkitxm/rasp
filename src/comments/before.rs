use super::{
    CLIKE, Lexed, Lexer, Literals, Marks, Syntax, is_encoding_before, lex, make, may_hide_a_quote,
    message_directive_end, separates_digits, skip_quoted, skip_regex, starts_regex,
};
use crate::generate::Random;
use crate::lang::Lang;

const COMPARED_UP_TO: usize = 2048;

pub(super) fn compare(text: &str, syntax: Syntax, found: &Lexed) {
    if text.len() > COMPARED_UP_TO {
        return;
    }
    let mut old = OldLexer {
        new: Lexer {
            marks: Marks::new([]),
            text,
            bytes: text.as_bytes(),
            syntax,
            found: Lexed::default(),
            last: None,
            braces: Vec::new(),
            elements: Vec::new(),
            unclosed_regex: None,
        },
        end: 0,
    };
    old.code(0, false);
    let mut old = old.new.found;
    old.strings.dedup();
    assert_eq!(found.comments, old.comments, "{text:?}");
    let mut strings = found.strings.clone();
    strings.dedup();
    assert_eq!(strings, old.strings, "{text:?}");
    assert_eq!(found.is_doubtful, old.is_doubtful, "{text:?}");
}

struct OldLexer<'a> {
    new: Lexer<'a>,
    end: usize,
}

impl OldLexer<'_> {
    fn code(&mut self, from: usize, until_brace: bool) {
        let (bytes, syntax) = (self.new.bytes, self.new.syntax);
        let rust = syntax.literals == Literals::Rust;
        let mut depth = 0_usize;
        let mut i = from;
        while let Some(&byte) = bytes.get(i) {
            if syntax.escapes_outside_strings && byte == b'\\' {
                self.new.last = Some(i);
                i += 2;
                continue;
            }
            if byte == b'#'
                && syntax.literals == Literals::CSharp
                && let Some(end) = message_directive_end(bytes, i)
            {
                i = end;
                continue;
            }
            if let Some(next) = self.new.literal(i) {
                i = self.string(i, next);
                continue;
            }
            if syntax.javascript && byte == b'`' {
                i = self.template(i);
                self.new.last = i.checked_sub(1);
                continue;
            }
            if syntax.javascript && byte == b'/' && starts_regex(bytes, i, self.new.last) {
                i = self.string(i, skip_regex(bytes, i));
                continue;
            }
            if syntax.javascript && byte == b'/' && may_hide_a_quote(bytes, i) {
                self.new.found.is_doubtful = true;
            }
            if syntax.quotes.contains(&byte) {
                if !(rust || syntax.quotes == CLIKE.quotes)
                    || byte != b'\''
                    || !separates_digits(bytes, i)
                    || (syntax.literals == Literals::Cpp && is_encoding_before(bytes, i))
                {
                    let multiline = byte == b'`' || (byte == b'"' && rust);
                    i = self.string(i, skip_quoted(bytes, i, byte, multiline));
                    continue;
                }
                self.new.last = Some(i);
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
                self.new.found.is_doubtful |= self.new.is_left_open(i, end);
                self.new.found.comments.push(make(self.new.text, i, end));
                i = end;
                continue;
            }
            if !byte.is_ascii_whitespace() {
                self.new.last = Some(i);
            }
            i += 1;
        }
        self.end = bytes.len();
    }

    fn string(&mut self, start: usize, end: usize) -> usize {
        self.new.found.strings.push((start, end));
        self.new.last = end.checked_sub(1);
        end
    }

    fn template(&mut self, open: usize) -> usize {
        let bytes = self.new.bytes;
        let mut segment = open;
        let mut i = open + 1;
        while let Some(&byte) = bytes.get(i) {
            match byte {
                b'\\' => i += 2,
                b'`' => {
                    self.new.found.strings.push((segment, i + 1));
                    return i + 1;
                }
                b'$' if bytes.get(i + 1) == Some(&b'{') => {
                    self.new.found.strings.push((segment, i + 2));
                    self.new.last = Some(i + 1);
                    self.code(i + 2, true);
                    i = self.end;
                    segment = i.saturating_sub(1);
                }
                _ => i += 1,
            }
        }
        self.new.found.strings.push((segment, bytes.len()));
        bytes.len()
    }

    fn comment(&self, i: usize) -> Option<usize> {
        let (bytes, syntax) = (self.new.bytes, self.new.syntax);
        let open = syntax.block_open.as_bytes();
        if !open.is_empty() && bytes.get(i..)?.starts_with(open) {
            return Some(old_block_end(bytes, i, syntax));
        }
        self.new.comment(i)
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

const LANGS: [Lang; 15] = [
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
    Lang::CSharp,
    Lang::Kotlin,
    Lang::Swift,
    Lang::Css,
    Lang::Cpp,
];

#[test]
fn comments_and_strings_are_found_like_the_old_lexer_did() {
    let (mut comments, mut strings) = (0, 0);
    for seed in 0..70_000 {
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
