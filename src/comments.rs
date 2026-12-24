use crate::lang::{CommentStyle, Lang};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Comment {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) body: String,
}

#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent per-language syntax switches"
)]
struct Syntax {
    line: &'static [&'static str],
    block_open: &'static str,
    block_close: &'static str,
    nested: bool,
    quotes: &'static [u8],
    hash_needs_space: bool,
    literals: Literals,
    escapes_outside_strings: bool,
    javascript: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Literals {
    Plain,
    Python,
    Java,
    Kotlin,
    Swift,
}

#[derive(Debug, Default)]
pub(crate) struct Lexed {
    pub(crate) comments: Vec<Comment>,
    pub(crate) strings: Vec<(usize, usize)>,
}

impl Lexed {
    pub(crate) fn in_string(&self, at: usize) -> bool {
        let after = self.strings.partition_point(|&(start, _)| start <= at);
        after
            .checked_sub(1)
            .and_then(|index| self.strings.get(index))
            .is_some_and(|&(_, end)| at < end)
    }

    pub(crate) fn comment_at(&self, at: usize) -> Option<&Comment> {
        let after = self.comments.partition_point(|comment| comment.start <= at);
        after
            .checked_sub(1)
            .and_then(|index| self.comments.get(index))
            .filter(|comment| at < comment.end)
    }

    fn shifted(self, by: usize) -> Self {
        Self {
            comments: self
                .comments
                .into_iter()
                .map(|comment| Comment {
                    start: comment.start + by,
                    end: comment.end + by,
                    body: comment.body,
                })
                .collect(),
            strings: self
                .strings
                .into_iter()
                .map(|(start, end)| (start + by, end + by))
                .collect(),
        }
    }
}

const CLIKE: Syntax = Syntax {
    line: &["//"],
    block_open: "/*",
    block_close: "*/",
    nested: false,
    quotes: b"\"'`",
    hash_needs_space: false,
    literals: Literals::Plain,
    escapes_outside_strings: true,
    javascript: false,
};

const SCRIPT: Syntax = Syntax {
    javascript: true,
    ..CLIKE
};

pub(crate) fn find(text: &str, lang: Lang) -> Vec<Comment> {
    lex(text, lang).comments
}

pub(crate) fn lex(text: &str, lang: Lang) -> Lexed {
    let rust = lang == Lang::Rust;
    if lang == Lang::Php {
        return php(text);
    }
    match lang.comment_style() {
        CommentStyle::CLike => scan(
            text,
            Syntax {
                nested: matches!(lang, Lang::Rust | Lang::Swift | Lang::Kotlin),
                quotes: if rust { b"\"" } else { CLIKE.quotes },
                javascript: lang.is_js_family(),
                literals: match lang {
                    Lang::Java => Literals::Java,
                    Lang::Kotlin => Literals::Kotlin,
                    Lang::Swift => Literals::Swift,
                    _ => Literals::Plain,
                },
                ..CLIKE
            },
            rust,
        ),
        CommentStyle::Hash => scan(
            text,
            Syntax {
                line: &["#"],
                block_open: "",
                block_close: "",
                nested: false,
                quotes: b"\"'",
                hash_needs_space: true,
                literals: Literals::Plain,
                escapes_outside_strings: false,
                javascript: false,
            },
            false,
        ),
        CommentStyle::HashPython => scan(
            text,
            Syntax {
                line: &["#"],
                block_open: "",
                block_close: "",
                nested: false,
                quotes: b"\"'",
                hash_needs_space: false,
                literals: Literals::Python,
                escapes_outside_strings: false,
                javascript: false,
            },
            false,
        ),
        CommentStyle::Sql => scan(
            text,
            Syntax {
                line: &["--"],
                block_open: "/*",
                block_close: "*/",
                nested: false,
                quotes: b"'\"",
                hash_needs_space: false,
                literals: Literals::Plain,
                escapes_outside_strings: false,
                javascript: false,
            },
            false,
        ),
        CommentStyle::Markup => Lexed {
            comments: markup(text),
            strings: Vec::new(),
        },
        CommentStyle::MarkupWithScript => markup_with_scripts(text),
        CommentStyle::None => Lexed::default(),
    }
}

fn php(text: &str) -> Lexed {
    let mut found = Lexed::default();
    let mut at = 0;
    while let Some(open) = find_from(text, at, "<?") {
        at = open + 2;
        let name = text.get(at..at + 3).unwrap_or("");
        if !name.eq_ignore_ascii_case("xml") {
            at = php_code(text, at, &mut found);
        }
    }
    found
}

pub(crate) fn php_code_end(text: &str, from: usize) -> usize {
    php_code(text, from, &mut Lexed::default())
}

fn php_code(text: &str, from: usize, found: &mut Lexed) -> usize {
    let bytes = text.as_bytes();
    let mut i = from;
    while let Some(&byte) = bytes.get(i) {
        if !PHP_MARKS.contains(&byte) {
            i += 1;
            continue;
        }
        let next = bytes.get(i + 1);
        let end = match (byte, next) {
            (b'?', Some(b'>')) => return i + 2,
            (b'/', Some(b'*')) => {
                let end = find_from(text, i + 2, "*/").map_or(bytes.len(), |close| close + 2);
                found.comments.push(make(text, i, end));
                Some(end)
            }
            (b'/', Some(b'/')) | (b'#', _) if (byte, next) != (b'#', Some(&b'[')) => {
                let rest = bytes.get(i..).unwrap_or(&[]);
                let line = memchr::memchr2(b'\n', b'\r', rest).unwrap_or(rest.len());
                let line = i + line;
                let close = text.get(i..line).and_then(|line| line.find("?>"));
                let end = close.map_or(line, |close| i + close);
                found.comments.push(make(text, i, end));
                Some(end)
            }
            (b'_', Some(b'_')) if ends_php(bytes, i) => return bytes.len(),
            _ => {
                let end = php_string(text, i);
                found.strings.extend(end.map(|end| (i, end)));
                end
            }
        };
        i = end.unwrap_or(i + 1);
    }
    bytes.len()
}

const PHP_MARKS: &[u8] = b"?/#_'\"`<";

fn ends_php(bytes: &[u8], at: usize) -> bool {
    let name = b"__halt_compiler";
    let is_name = |byte: Option<&u8>| byte.is_some_and(|&b| is_word(b) || !b.is_ascii());
    bytes
        .get(at..at + name.len())
        .is_some_and(|word| word.eq_ignore_ascii_case(name))
        && !is_name(bytes.get(at + name.len()))
        && !is_name(at.checked_sub(1).and_then(|before| bytes.get(before)))
        && !bytes
            .get(..at)
            .is_some_and(|ahead| ahead.ends_with(b"$") || ahead.ends_with(b"->"))
}

fn php_string(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    match bytes.get(start)? {
        b'\'' => Some(skip_quoted(bytes, start, b'\'', true).min(bytes.len())),
        &quote @ (b'"' | b'`') => Some(php_quoted(bytes, start + 1, quote)),
        b'<' => php_heredoc(text, start),
        _ => None,
    }
}

fn php_quoted(bytes: &[u8], from: usize, quote: u8) -> usize {
    let mut open = vec![quote];
    let mut i = from;
    while let (Some(&close), Some(&byte)) = (open.last(), bytes.get(i)) {
        let next = bytes.get(i + 1);
        if byte == close {
            _ = open.pop();
        } else if close == b'}' {
            match byte {
                b'\'' => {
                    i = skip_quoted(bytes, i, byte, true);
                    continue;
                }
                b'"' | b'`' => open.push(byte),
                b'{' => open.push(b'}'),
                _ => {}
            }
        } else if byte == b'\\' {
            i += 1;
        } else if matches!((byte, next), (b'{', Some(b'$')) | (b'$', Some(b'{'))) {
            open.push(b'}');
            i += 1;
        }
        i += 1;
    }
    i.min(bytes.len())
}

fn php_heredoc(text: &str, start: usize) -> Option<usize> {
    let rest = text.get(start..)?.strip_prefix("<<<")?;
    let named = rest.trim_start_matches([' ', '\t']);
    let quote = named.chars().next().filter(|c| matches!(c, '"' | '\''));
    let named = quote.map_or(named, |quote| named.strip_prefix(quote).unwrap_or(named));
    let is_name = |c: char| c.is_alphanumeric() || c == '_' || !c.is_ascii();
    let name = named.get(..named.find(|c| !is_name(c))?)?;
    let behind = named.get(name.len()..)?;
    let behind = quote.map_or(Some(behind), |quote| behind.strip_prefix(quote))?;
    if name.is_empty() || !behind.starts_with(['\r', '\n']) {
        return None;
    }
    let mut at = text.len() - behind.len();
    for line in behind.split_inclusive(['\r', '\n']) {
        let trimmed = line.trim_start_matches([' ', '\t']);
        if let Some(after) = trimmed.strip_prefix(name)
            && !after.starts_with(is_name)
        {
            return Some(at + line.len() - after.len());
        }
        at += line.len();
    }
    Some(text.len())
}

fn markup(text: &str) -> Vec<Comment> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = find_from(text, from, "<!--") {
        let comment = markup_comment(text, start);
        from = comment.end;
        found.push(comment);
    }
    found
}

fn find_from(text: &str, from: usize, wanted: &str) -> Option<usize> {
    text.get(from..)?.find(wanted).map(|at| from + at)
}

fn markup_comment(text: &str, start: usize) -> Comment {
    let end = find_from(text, start + 4, "-->").map_or(text.len(), |close| close + 3);
    let body = text.get(start..end).unwrap_or("").to_owned();
    Comment { start, end, body }
}

fn tag_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut lexer = Lexer::new(text, SCRIPT, false);
    lexer.in_page = true;
    let mut quote = None;
    let mut before = b'<';
    let mut at = start + 1;
    while let Some(&byte) = bytes.get(at) {
        match (quote, byte) {
            (Some(open), _) if open == byte => quote = None,
            (None, b'"' | b'\'') if before == b'=' => quote = Some(byte),
            (None, b'{') => {
                lexer.last = Some(at);
                _ = lexer.code(at + 1, true);
                at = lexer.end;
                before = b'}';
                continue;
            }
            (None, b'>') => return Some(at),
            (None, b'<') => return Some(at - 1),
            _ => {}
        }
        if !byte.is_ascii_whitespace() {
            before = byte;
        }
        at += 1;
    }
    None
}

fn trusted_tag_end(text: &str, start: usize) -> Option<usize> {
    let end = tag_end(text, start)?;
    let inside = text.get(start + 1..end)?;
    let hides = inside.contains("<!--") || inside.contains("<script");
    (!hides || !inside.contains('\n')).then_some(end)
}

fn next_mark(bytes: &[u8], from: usize) -> Option<usize> {
    memchr::memchr2(b'<', b'{', bytes.get(from..)?).map(|at| from + at)
}

fn braces(lexer: &mut Lexer<'_>, open: usize) -> Option<usize> {
    let (strings, comments) = (lexer.found.strings.len(), lexer.found.comments.len());
    if let Some(name) = lexer.bytes.get(open + 1..)?.strip_prefix(b"/") {
        let length = name.iter().position(|b| !b.is_ascii_lowercase())?;
        if name.get(length) == Some(&b'}') {
            return Some(open + length + 3);
        }
    }
    lexer.last = Some(open);
    if lexer.code(directive_end(lexer.bytes, open + 1), true) {
        return Some(lexer.end);
    }
    lexer.found.strings.truncate(strings);
    lexer.found.comments.truncate(comments);
    None
}

fn directive_end(bytes: &[u8], start: usize) -> usize {
    let Some([b'@' | b'#' | b':', name @ ..]) = bytes.get(start..) else {
        return start;
    };
    let length = |name: &[u8]| {
        let is_letter = |b: &&u8| b.is_ascii_lowercase();
        name.iter().take_while(is_letter).count()
    };
    let word = length(name);
    let condition = name.get(word..).unwrap_or(&[]);
    let more = if condition.starts_with(b" if ") { 3 } else { 0 };
    start + 1 + word + more
}

fn opens_tag(rest: &str, name: &str) -> bool {
    rest.strip_prefix(name).is_some_and(|behind| {
        behind.starts_with(|next: char| next.is_ascii_whitespace() || matches!(next, '/' | '>'))
    })
}

fn script_code(text: &str, start: usize, end: usize, found: &mut Lexed) -> bool {
    let Some(inner) = text.get(start..end) else {
        return true;
    };
    let mut lexer = Lexer::new(inner, SCRIPT, false);
    lexer.last_note = inner.rfind("-->");
    _ = lexer.code(0, false);
    let is_whole = !lexer.is_broken;
    if !is_whole {
        _ = lexer.found.strings.pop_if(|(_, end)| *end >= inner.len());
    }
    let Lexed { comments, strings } = lexer.found.shifted(start);
    found.comments.extend(comments);
    found.strings.extend(strings);
    is_whole
}

fn markup_with_scripts(text: &str) -> Lexed {
    let bytes = text.as_bytes();
    let open = text.len() - text.trim_start().len() + 3;
    let front = text
        .trim_start()
        .starts_with("---")
        .then(|| find_from(text, open, "\n---"))
        .flatten();
    let mut found = front.map_or_else(Lexed::default, |close| {
        scan(text.get(open..close).unwrap_or(""), SCRIPT, false).shifted(open)
    });
    let mut from = front.unwrap_or(0);
    let last_close = text.rfind("</script").unwrap_or(0);
    let last_style_close = text.rfind("</style").unwrap_or(0);
    let last_tag_end = text.rfind('>').unwrap_or(0);
    let last_script = text.rfind("<script").unwrap_or(0);
    let mut all_tags_end = true;
    let mut code = Lexer::new(text, SCRIPT, false);
    code.in_page = true;
    code.last_note = text.rfind("-->");
    let mut read_until = 0;
    let mut style_until = 0;
    let mut spare = text.len().saturating_mul(16);
    while let Some(start) = next_mark(bytes, from) {
        if bytes.get(start) == Some(&b'{') {
            from = start + 1;
            if read_until.max(style_until) <= start && start < last_script {
                read_until = braces(&mut code, start).unwrap_or_else(|| {
                    spare = spare.saturating_sub(text.len() - start);
                    if spare == 0 { text.len() } else { from }
                });
            }
            continue;
        }
        let rest = text.get(start..).unwrap_or("");
        if rest.starts_with("<!--") {
            let comment = markup_comment(text, start);
            from = comment.end;
            found.comments.push(comment);
            continue;
        }
        from = start + 1;
        let is_tag = bytes.get(from).is_some_and(u8::is_ascii_alphabetic);
        let is_script = opens_tag(rest, "<script");
        let is_text = code.found.in_string(start) || code.found.comment_at(start).is_some();
        if is_text || !is_tag || !(all_tags_end || is_script && start < last_tag_end) {
            continue;
        }
        let careful = all_tags_end.then(|| trusted_tag_end(text, start)).flatten();
        all_tags_end &= careful.is_some();
        let end = careful.or_else(|| is_script.then(|| find_from(text, start, ">")).flatten());
        let Some(end) = end else { continue };
        from = end + 1;
        let opens = bytes.get(end) == Some(&b'>') && bytes.get(end - 1) != Some(&b'/');
        let has_style = from <= last_style_close && style_until <= start;
        if opens && has_style && opens_tag(rest, "<style") {
            style_until = find_from(text, from, "</style").unwrap_or(0);
        }
        if is_script && opens {
            let close = (from <= last_close)
                .then(|| find_from(text, from, "</script"))
                .flatten()
                .unwrap_or(text.len());
            let is_whole = script_code(text, from, close, &mut found);
            if !is_whole {
                spare = spare.saturating_sub(close - from);
            }
            if is_whole || spare == 0 {
                from = close;
            }
        }
    }
    found.comments.sort_by_key(|comment| comment.start);
    let mut end = 0;
    found.comments.retain(|comment| {
        let is_new = comment.start >= end;
        end = end.max(comment.end);
        is_new
    });
    found.strings.sort_unstable();
    found.strings.dedup();
    found
}

fn scan(text: &str, syntax: Syntax, rust: bool) -> Lexed {
    let mut lexer = Lexer::new(text, syntax, rust);
    _ = lexer.code(0, false);
    lexer.found
}

struct Lexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    syntax: Syntax,
    rust: bool,
    found: Lexed,
    end: usize,
    last: Option<usize>,
    last_note: Option<usize>,
    in_page: bool,
    is_broken: bool,
    open_regex: Option<usize>,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str, syntax: Syntax, rust: bool) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            syntax,
            rust,
            found: Lexed::default(),
            end: 0,
            last: None,
            last_note: None,
            in_page: false,
            is_broken: false,
            open_regex: None,
        }
    }

    fn code(&mut self, from: usize, until_brace: bool) -> bool {
        let (bytes, syntax, rust) = (self.bytes, self.syntax, self.rust);
        let mut depth = 0_usize;
        let mut outer = Vec::new();
        let mut i = from;
        while let Some(&byte) = bytes.get(i) {
            if syntax.escapes_outside_strings && byte == b'\\' {
                self.last = Some(i);
                i += 2;
                continue;
            }
            if byte == b'<' && self.opens_note(i) {
                let end = self.note_end(i);
                if let Some(end) = end {
                    self.found.comments.push(make(self.text, i, end));
                }
                if end.is_none() {
                    self.last = Some(i + 3);
                }
                i = end.unwrap_or(i + 4);
                continue;
            }
            if self.in_page && matches!(byte, b'"' | b'\'' | b'`') && !self.opens_value(i) {
                self.last = Some(i);
                i += 1;
                continue;
            }
            if let Some(next) = self.literal(i) {
                i = self.string(i, next);
                continue;
            }
            if syntax.javascript && byte == b'`' {
                let (end, is_open) = self.template(i, i + 1);
                if is_open {
                    outer.push(std::mem::take(&mut depth));
                }
                i = end;
                continue;
            }
            if syntax.javascript
                && byte == b'/'
                && !self.closes_a_tag(i)
                && starts_regex(bytes, i, self.last)
            {
                i = self.string(i, skip_regex(bytes, i));
                continue;
            }
            if syntax.quotes.contains(&byte) {
                if !(rust || syntax.quotes == CLIKE.quotes)
                    || byte != b'\''
                    || !is_identifier_before(bytes, i)
                {
                    let multiline = byte == b'`' || (byte == b'"' && !syntax.javascript);
                    let end = skip_quoted(bytes, i, byte, multiline);
                    let is_closed = end > i + 1 && bytes.get(end - 1) == Some(&byte);
                    self.is_broken |= !is_closed;
                    i = if self.in_page && !is_closed {
                        i + 1
                    } else {
                        self.string(i, end)
                    };
                    continue;
                }
                self.last = Some(i);
                i += 1;
                continue;
            }
            if until_brace || !outer.is_empty() {
                match byte {
                    b'{' => depth += 1,
                    b'}' if depth == 0 => {
                        let Some(depth_outside) = outer.pop() else {
                            self.end = i + 1;
                            return true;
                        };
                        let (end, is_open) = self.template(i, i + 1);
                        if is_open {
                            outer.push(depth_outside);
                        } else {
                            depth = depth_outside;
                        }
                        i = end;
                        continue;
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
        false
    }

    fn closes_a_tag(&self, i: usize) -> bool {
        let is_behind_value = self.last.and_then(|last| self.bytes.get(last)) == Some(&b'}');
        (self.in_page || is_behind_value) && is_tag_slash(self.bytes, i)
    }

    fn opens_note(&self, i: usize) -> bool {
        self.last_note.is_some_and(|last| i + 4 <= last)
            && self
                .bytes
                .get(i..)
                .is_some_and(|rest| rest.starts_with(b"<!--"))
    }

    fn note_end(&self, i: usize) -> Option<usize> {
        let end = find_from(self.text, i + 4, "-->")? + 3;
        let is_first = self.last.is_none() && self.found.comments.is_empty();
        let hides_code = is_first && self.text.get(i..end)?.contains('\n');
        (!hides_code).then_some(end)
    }

    fn opens_value(&self, i: usize) -> bool {
        let before = self.last.and_then(|last| self.bytes.get(last));
        let is_arrow = || {
            let ahead = self.last.and_then(|last| last.checked_sub(1));
            ahead.and_then(|ahead| self.bytes.get(ahead)) == Some(&b'=')
        };
        let is_tagged = self.last.is_some_and(|last| last + 1 == i)
            && self.bytes.get(i) == Some(&b'`')
            && before.is_some_and(|b| b.is_ascii_alphanumeric() || b"_$)]".contains(b));
        is_tagged || (before != Some(&b'>') || is_arrow()) && starts_value(self.bytes, i, self.last)
    }

    fn string(&mut self, start: usize, end: usize) -> usize {
        self.found.strings.push((start, end));
        self.last = end.checked_sub(1);
        end
    }

    fn literal(&mut self, i: usize) -> Option<usize> {
        if self.rust {
            return rust_literal(self.bytes, i);
        }
        match self.syntax.literals {
            Literals::Plain => None,
            Literals::Python => triple_string(self.bytes, i),
            Literals::Swift if matches!(self.bytes.get(i), Some(b'/' | b'#')) => self
                .swift_regex(i)
                .or_else(|| fenced_string(self.bytes, i, self.syntax)),
            _ => fenced_string(self.bytes, i, self.syntax),
        }
    }

    fn swift_regex(&mut self, start: usize) -> Option<usize> {
        let bytes = self.bytes;
        let rest = bytes.get(start..)?;
        let hashes = rest
            .iter()
            .take(255)
            .take_while(|&&byte| byte == b'#')
            .count();
        let body = start + hashes + 1;
        let first = *bytes.get(body)?;
        if bytes.get(body - 1) != Some(&b'/') {
            return None;
        }
        let is_bare = hashes == 0;
        if is_bare && (b" \t/*".contains(&first) || !starts_value(bytes, start, self.last)) {
            return None;
        }
        let is_block = !is_bare && matches!(first, b'\r' | b'\n');
        if is_block && self.open_regex.is_some() {
            return None;
        }
        let (mut i, mut depth, mut in_class) = (body, 0_usize, false);
        while let Some(&byte) = bytes.get(i) {
            match byte {
                b'\\' => i += 1,
                b'\n' if !is_block => return None,
                b'/' if is_bare => {
                    let is_spaced = bytes.get(i - 1).is_some_and(|byte| b" \t".contains(byte));
                    return (!is_spaced).then_some(i + 1);
                }
                b'/' => {
                    let marks = bytes.get(i + 1..i + 1 + hashes);
                    if marks.is_some_and(|marks| marks.iter().all(|&byte| byte == b'#')) {
                        return Some(i + 1 + hashes);
                    }
                }
                b'[' => in_class = true,
                b']' => in_class = false,
                b'(' if !in_class => depth += 1,
                b')' if !in_class && is_bare => depth = depth.checked_sub(1)?,
                _ => {}
            }
            i += 1;
        }
        self.open_regex = is_block.then_some(start).or(self.open_regex);
        None
    }

    fn template(&mut self, segment: usize, from: usize) -> (usize, bool) {
        let bytes = self.bytes;
        let mut i = from;
        while let Some(&byte) = bytes.get(i) {
            match byte {
                b'\\' => i += 2,
                b'`' => return (self.string(segment, i + 1), false),
                b'$' if bytes.get(i + 1) == Some(&b'{') => {
                    return (self.string(segment, i + 2), true);
                }
                _ => i += 1,
            }
        }
        self.is_broken = true;
        (self.string(segment, bytes.len()), false)
    }

    fn comment(&mut self, i: usize) -> Option<usize> {
        let bytes = self.bytes;
        let rest = bytes.get(i..)?;
        let open = self.syntax.block_open.as_bytes();
        if !open.is_empty() && rest.starts_with(open) {
            let end = note_end(bytes, i, &mut self.syntax);
            return Some(end.unwrap_or(bytes.len()));
        }
        let syntax = self.syntax;
        let marker = syntax
            .line
            .iter()
            .find(|marker| rest.starts_with(marker.as_bytes()))?;
        let preceded_ok = !syntax.hash_needs_space
            || i == 0
            || bytes.get(i - 1).is_some_and(u8::is_ascii_whitespace);
        let is_address = self.in_page
            && i.checked_sub(1)
                .and_then(|before| bytes.get(before))
                .is_some_and(|b| !b.is_ascii_whitespace() && !b"{}(),;[]".contains(b));
        if is_address {
            return None;
        }
        if !preceded_ok || (marker == &"#" && self.rust) {
            return None;
        }
        Some(memchr::memchr(b'\n', rest).map_or(bytes.len(), |nl| i + nl))
    }
}

fn make(text: &str, start: usize, end: usize) -> Comment {
    Comment {
        start,
        end,
        body: text.get(start..end).unwrap_or("").trim_end().to_owned(),
    }
}

fn is_identifier_before(bytes: &[u8], i: usize) -> bool {
    i > 0
        && bytes
            .get(i - 1)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

fn skip_quoted(bytes: &[u8], start: usize, quote: u8, multiline: bool) -> usize {
    let mut i = start + 1;
    while let Some(&byte) = bytes.get(i) {
        if byte == b'\\' {
            i += 2;
            continue;
        }
        if byte == quote {
            return i + 1;
        }
        if byte == b'\n' && !multiline {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

const REGEX_KEYWORDS: &[&[u8]] = &[
    b"return",
    b"typeof",
    b"case",
    b"do",
    b"else",
    b"in",
    b"of",
    b"new",
    b"delete",
    b"void",
    b"throw",
    b"instanceof",
    b"yield",
    b"await",
    b"default",
];

fn starts_regex(bytes: &[u8], i: usize, last: Option<usize>) -> bool {
    !matches!(bytes.get(i + 1), Some(b'/' | b'*')) && starts_value(bytes, i, last)
}

fn is_tag_slash(bytes: &[u8], i: usize) -> bool {
    let is_behind_open = i > 0 && bytes.get(i - 1) == Some(&b'<');
    is_behind_open || bytes.get(i + 1) == Some(&b'>')
}

fn starts_value(bytes: &[u8], i: usize, last: Option<usize>) -> bool {
    let Some(last) = last else {
        return true;
    };
    let before = bytes.get(..i).unwrap_or(&[]);
    let Some(&previous) = before.get(last) else {
        return true;
    };
    let ends_value = |at: usize| match before.get(at) {
        Some(b')' | b']') => true,
        Some(&byte) if is_word(byte) => {
            let word = before.get(..=at).unwrap_or(&[]);
            let start = word
                .iter()
                .rposition(|&b| !is_word(b))
                .map_or(0, |at| at + 1);
            let is_property = word.get(..start).is_some_and(|ahead| ahead.ends_with(b"."));
            let is_property = is_property && !word.get(..start).is_some_and(|w| w.ends_with(b".."));
            is_property
                || !word
                    .get(start..)
                    .is_some_and(|word| REGEX_KEYWORDS.contains(&word))
        }
        _ => false,
    };
    let run = before.get(..=last).unwrap_or(&[]);
    let same = run.iter().rev().take_while(|&&byte| byte == previous);
    let is_postfix = match previous {
        b'!' => true,
        b'+' | b'-' => same.clone().nth(1).is_some(),
        _ => false,
    };
    if is_postfix {
        let marks = if previous == b'!' { same.count() } else { 2 };
        return !last.checked_sub(marks).is_some_and(ends_value);
    }
    if previous == b'.' {
        return !last
            .checked_sub(1)
            .and_then(|at| before.get(at))
            .is_some_and(u8::is_ascii_digit);
    }
    b"(,=:[!&|?{};+-*%>~^".contains(&previous) || is_word(previous) && !ends_value(last)
}

const fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

fn skip_regex(bytes: &[u8], start: usize) -> usize {
    let mut class = false;
    let mut i = start + 1;
    while let Some(&byte) = bytes.get(i) {
        match byte {
            b'\\' => i += 2,
            b'\n' => return i,
            b'[' => {
                class = true;
                i += 1;
            }
            b']' => {
                class = false;
                i += 1;
            }
            b'/' if !class => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len()
}

fn triple_string(bytes: &[u8], i: usize) -> Option<usize> {
    let rest = bytes.get(i..)?;
    let fence: &[u8] = if rest.starts_with(b"\"\"\"") {
        b"\"\"\""
    } else if rest.starts_with(b"'''") {
        b"'''"
    } else {
        return None;
    };
    let body = rest.get(3..)?;
    let close = memchr::memmem::find(body, fence).map_or(bytes.len(), |at| i + 3 + at + 3);
    Some(close)
}

#[derive(Clone, Copy)]
enum Open {
    Code { opener: u8, closer: u8 },
    Text { is_block: bool, marks: u8 },
}

fn text_opening(bytes: &[u8], i: usize, literals: Literals) -> Option<(Open, usize)> {
    let rest = bytes.get(i..)?;
    let count = |mark: u8, found: &mut dyn Iterator<Item = &u8>| {
        let found = found.take(255).take_while(|&&byte| byte == mark).count();
        u8::try_from(found).unwrap_or(u8::MAX)
    };
    let hashes = match literals {
        Literals::Swift => count(b'#', &mut rest.iter()),
        _ => 0,
    };
    let quotes = rest.get(usize::from(hashes)..)?;
    let is_block = quotes.starts_with(b"\"\"\"");
    let opens = is_block || quotes.starts_with(b"\"") && literals != Literals::Java;
    let width = usize::from(hashes) + if is_block { 3 } else { 1 };
    if !opens {
        return None;
    }
    let marks = match literals {
        Literals::Kotlin => count(b'$', &mut bytes.get(..i)?.iter().rev()).max(1),
        _ => hashes,
    };
    Some((Open::Text { is_block, marks }, i + width))
}

fn fenced_string(bytes: &[u8], start: usize, mut syntax: Syntax) -> Option<usize> {
    let literals = syntax.literals;
    let (opened, mut i) = text_opening(bytes, start, literals)?;
    let mut open = vec![opened];
    let mut has_notes = true;
    while let (Some(&inside), Some(&byte)) = (open.last(), bytes.get(i)) {
        let rest = bytes.get(i..).unwrap_or(&[]);
        match inside {
            Open::Code { opener, closer } => {
                if let Some((text, behind)) = text_opening(bytes, i, literals) {
                    open.push(text);
                    i = behind;
                    continue;
                }
                if byte == b'`' || byte == b'\'' && literals == Literals::Kotlin {
                    i = skip_quoted(bytes, i, byte, false);
                    continue;
                }
                if rest.starts_with(b"//") {
                    i = memchr::memchr(b'\n', rest).map_or(bytes.len(), |end| i + end);
                    continue;
                }
                if has_notes && rest.starts_with(b"/*") {
                    let end = note_end(bytes, i, &mut syntax);
                    has_notes = end.is_some();
                    i = end.unwrap_or(i + 2);
                    continue;
                }
                if byte == opener {
                    open.push(inside);
                } else if byte == closer {
                    _ = open.pop();
                }
                i += 1;
            }
            Open::Text { is_block, marks } => {
                let marks = usize::from(marks);
                if literals == Literals::Kotlin && byte == b'$' {
                    let run = rest.iter().take_while(|&&byte| byte == b'$').count();
                    i += run;
                    if run >= marks && bytes.get(i) == Some(&b'{') {
                        open.push(Open::Code {
                            opener: b'{',
                            closer: b'}',
                        });
                        i += 1;
                    }
                    continue;
                }
                let hashes = if literals == Literals::Swift {
                    marks
                } else {
                    0
                };
                let has_hashes = |from: usize| {
                    let found = rest.get(from..from + hashes);
                    found.is_some_and(|found| found.iter().all(|&byte| byte == b'#'))
                };
                let is_raw = is_block && literals == Literals::Kotlin;
                if byte == b'\\' && !is_raw && has_hashes(1) {
                    let behind = i + 1 + hashes;
                    if literals == Literals::Swift && bytes.get(behind) == Some(&b'(') {
                        open.push(Open::Code {
                            opener: b'(',
                            closer: b')',
                        });
                    }
                    i = behind + 1;
                    continue;
                }
                let most = if is_raw { usize::MAX } else { 3 };
                let quotes = rest.iter().take(most).take_while(|&&byte| byte == b'"');
                let quotes = quotes.count();
                let width = match (is_block, is_raw) {
                    (false, _) => 1,
                    (true, true) => quotes.max(3),
                    (true, false) => 3,
                };
                if quotes >= width && has_hashes(width) {
                    _ = open.pop();
                    i += width + hashes;
                } else if byte == b'\n' && !is_block {
                    _ = open.pop();
                } else {
                    i += 1;
                }
            }
        }
    }
    Some(i.min(bytes.len()))
}

fn note_end(bytes: &[u8], start: usize, syntax: &mut Syntax) -> Option<usize> {
    let end = block_end(bytes, start, *syntax);
    if end.is_some() || !syntax.nested {
        return end;
    }
    syntax.nested = false;
    block_end(bytes, start, *syntax)
}

fn rust_literal(bytes: &[u8], i: usize) -> Option<usize> {
    let rest = bytes.get(i..)?;
    let first = *rest.first()?;
    if is_identifier_before(bytes, i) && first != b'\'' {
        return None;
    }
    if first == b'\'' {
        if rest.get(1) == Some(&b'\\') {
            let close = memchr::memchr(b'\'', rest.get(3..)?)?;
            return Some(i + 3 + close + 1);
        }
        let width = std::str::from_utf8(rest.get(1..rest.len().min(6))?)
            .ok()
            .or_else(|| std::str::from_utf8(rest.get(1..2)?).ok())
            .and_then(|s| s.chars().next())
            .map(char::len_utf8)?;
        if rest.get(1 + width) == Some(&b'\'') {
            return Some(i + 2 + width);
        }
        return Some(i + 1);
    }
    let mut j = usize::from(first == b'b' || first == b'c');
    if rest.get(j) != Some(&b'r') {
        return None;
    }
    j += 1;
    let mut hashes = 0;
    while rest.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    if rest.get(j) != Some(&b'"') {
        return None;
    }
    let mut terminator = vec![b'"'];
    terminator.extend(std::iter::repeat_n(b'#', hashes));
    let body = rest.get(j + 1..)?;
    Some(
        memchr::memmem::find(body, &terminator)
            .map_or(bytes.len(), |at| i + j + 1 + at + terminator.len()),
    )
}

fn block_end(bytes: &[u8], start: usize, syntax: Syntax) -> Option<usize> {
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
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{find, lex};
    use crate::lang::Lang;

    fn bodies(text: &str, lang: Lang) -> Vec<String> {
        find(text, lang).into_iter().map(|c| c.body).collect()
    }

    fn strings(text: &str, lang: Lang) -> Vec<&str> {
        lex(text, lang)
            .strings
            .into_iter()
            .filter_map(|(start, end)| text.get(start..end))
            .collect()
    }

    #[test]
    fn ignores_comment_markers_inside_strings() {
        let src = "const url = \"https://x.dev\"; // real\nconst r = /a\\/\\//;";
        assert_eq!(bodies(src, Lang::JavaScript), vec!["// real"], "js");
    }

    #[test]
    fn handles_rust_lifetimes_chars_and_raw_strings() {
        let src =
            "fn f<'a>(x: &'a str) -> char { let _ = r#\"// no\"#; '/' } /* yes /* nested */ */";
        assert_eq!(
            bodies(src, Lang::Rust),
            vec!["/* yes /* nested */ */"],
            "rust"
        );
    }

    #[test]
    fn python_docstrings_are_not_comments() {
        let src = "def f():\n    \"\"\"# not a comment\"\"\"\n    return '#'  # yes\n";
        assert_eq!(bodies(src, Lang::Python), vec!["# yes"], "python");
    }

    #[test]
    fn shell_hash_needs_whitespace() {
        let src = "echo ${#arr[@]} $# # yes\n";
        assert_eq!(bodies(src, Lang::Shell), vec!["# yes"], "shell");
    }

    #[test]
    fn comments_of_pages_and_their_scripts_stay_apart() {
        for (page, comments) in [
            (
                "<script>/* a <!-- b */ c</script><!-- d -->",
                vec!["/* a <!-- b */", "<!-- d -->"],
            ),
            (
                "<script>a = \"<!--\"; // b\n</script><p>--></p>",
                vec!["// b"],
            ),
            (
                "<!-- <script> // a\n --><script>b // c\n</script>",
                vec!["<!-- <script> // a\n -->", "// c"],
            ),
            (
                "---\n// a <!-- b\n---\n<!-- c -->",
                vec!["// a <!-- b", "<!-- c -->"],
            ),
            ("\n---\n// a\n---\n<!-- c -->", vec!["// a", "<!-- c -->"]),
            ("<script>/*<!--", vec!["/*<!--"]),
            ("<script", vec![]),
            (
                "<script src=\"/a.js\" />\n<!-- a -->\n<script>// b\n</script>",
                vec!["<!-- a -->", "// b"],
            ),
            ("<!-- a", vec!["<!-- a"]),
            (
                "<template>\n  <script-editor />\n  <!-- a -->\n</template>\n",
                vec!["<!-- a -->"],
            ),
            (
                "<script is:inline src=\"/a.js\" />\n<!-- a -->\n<p>a</p>\n",
                vec!["<!-- a -->"],
            ),
            (
                "<p>{\"<script>\"}</p>\n<!-- a -->\n<p>b</p>\n",
                vec!["<!-- a -->"],
            ),
            (
                "<p title=\"<!--\">a</p>\n<script>\n// a\n</script>\n",
                vec!["// a"],
            ),
            (
                "<p title={\"<!--\"} b={() => 1}>a</p><script>// a\n</script>",
                vec!["// a"],
            ),
            (
                "<script generic=\"T extends A<B>\">// a\n</script>",
                vec!["// a"],
            ),
            (
                "<p title={t('it\\'s')}>x</p>\n<!-- a -->\n<script>\n  // b\n</script>\n<p title={t('it\\'s')}>y</p>\n",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "<b on:click={() => a.replace(/\"/g, '')}/>\n<!-- a -->\n<b on:click={() => a.replace(/\"/g, '')}/>",
                vec!["<!-- a -->"],
            ),
            (
                "<A {/* don't track */ ...props} /> <!-- a --> <A {/* don't track */ ...props} />",
                vec!["<!-- a -->"],
            ),
            (
                "<A b={<i>don't</i>}/>\n<!-- a -->\n<A b={<i>don't</i>}/>",
                vec!["<!-- a -->"],
            ),
            (
                "<A b={`}${c('`')}>`} d='>' />\n<!-- a -->\n",
                vec!["<!-- a -->"],
            ),
            (
                "<svelte:head>\n  {@html `\n    <script type=\"application/ld+json\">\n      ${a(b)}\n    </${'script'}>\n  `}\n</svelte:head>\n<!-- a -->\n<p>a</p>\n",
                vec!["<!-- a -->"],
            ),
            (
                "{@html `${a}<script>${b}<${\"/\"}script>`}\n<!-- a -->\n<script>// b\n</script>",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "<p>{'the <script> tag'}</p>\n<!-- a -->\n<script>\n// b\n</script>\n",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "{/* a <script> */}\n<!-- a -->\n<script>\n// b\n</script>\n",
                vec!["<!-- a -->", "// b"],
            ),
            ("<A b=\"c\" />\"<script>\n// a\n</script>\n", vec!["// a"]),
            (
                "<p>{ don't</p><script>// a\n</script><p>don't</p>",
                vec!["// a"],
            ),
            (
                "<style>a{b:url(//c)}</style><p>it's</p><script>// a\n</script><p>it's {d}</p>",
                vec!["// a"],
            ),
            (
                "{a && <p>b</p>}<script>// a\n</script>{'<b c=\"'}<!-- a -->",
                vec!["// a", "<!-- a -->"],
            ),
        ] {
            assert_eq!(bodies(page, Lang::Vue), comments, "{page}");
        }
    }

    #[test]
    fn a_script_named_in_a_page_opens_no_script() {
        for (page, comments) in [
            (
                "{/if}\n<p>{'<script>'}</p>\n<!-- a -->\n<script>\n// b\n</script>\n",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "<svelte:head>\n  {#if a.b}\n    <meta c={a.b} />\n  {/if}\n  {@html `<script type=\"d\">${e(f)}</${'script'}>`}\n</svelte:head>\n\n<!-- a -->\n<h1>{g}</h1>\n",
                vec!["<!-- a -->"],
            ),
            (
                "{/if}\n{@html `<script>a<\\/script>`}\n<!-- a -->\n",
                vec!["<!-- a -->"],
            ),
            (
                "<p>an emoticon :{ here</p>\n<p>{'<script>'}</p>\n<!-- a -->\n<script>\n// b\n</script>\n",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "<p>\\{ a</p>\n<p>{'<script>'}</p>\n<!-- a -->\n<script>\n// b\n</script>\n",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "{ok && (\n  <p>The ` key</p>\n)}\n<p>{'<script>'}</p>\n<!-- a -->\n<script>\n// b\n</script>\n",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "{#if x === '\\\\'}a{/if}\n{@html `<script>${b}</${'script'}>`}\n<!-- a -->\n",
                vec!["<!-- a -->"],
            ),
            (
                "{ok && (\n  <p>The ` key</p>\n)}\n<script>\nconst a = `x}`; // b\n</script>\n<!-- a -->\n",
                vec!["// b", "<!-- a -->"],
            ),
            (
                "{\n  // the <script> below\n  a\n}\n<!-- a -->\n<script>\n// b\n</script>\n",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "{list.map((x) => {\n  // the <script> below\n  return x;\n})}\n<!-- a -->\n",
                vec!["<!-- a -->"],
            ),
            (
                "{@const x = 1 // see <script>\n  }\n<!-- a -->\n",
                vec!["<!-- a -->"],
            ),
            (
                "<style src=\"./a.css\" />\n<p>{'<script>'}</p>\n<!-- a -->\n<script>\n// b\n</script>\n<style>\na{}\n</style>\n",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "<style-guide />\n<p>{'<script>'}</p>\n<!-- a -->\n<script>\n// b\n</script>\n<style>\na{}\n</style>\n",
                vec!["<!-- a -->", "// b"],
            ),
            (
                "<p>&quot;<script>&quot;</p>\n<!-- a -->\n<p>don't</p>\n",
                vec!["<!-- a -->"],
            ),
            (
                "<script>\n<!--\na(); // b\n//-->\n</script>\n<!-- c -->",
                vec!["// b", "//-->", "<!-- c -->"],
            ),
            (
                "<script>\na = /<!--/; b = '-->';\n// c\n</script>\n<!-- d -->",
                vec!["// c", "<!-- d -->"],
            ),
            (
                "{@html `<script>a<\\/script>`}\n<!-- a -->\n<p>a ` b</p>\n",
                vec!["<!-- a -->"],
            ),
            (
                "{:else if '<script>' == a}\n<!-- a -->\n<p>don't</p>\n",
                vec!["<!-- a -->"],
            ),
            ("a <b don't <!-- a --> don't", vec!["<!-- a -->"]),
            ("<a b=\"<!-- a -->", vec!["<!-- a -->"]),
            ("<a b=\"\n<script c>// a\n</script>", vec!["// a"]),
        ] {
            assert_eq!(bodies(page, Lang::Vue), comments, "{page}");
        }
    }

    #[test]
    fn a_page_of_open_tags_is_read_in_one_pass() {
        let start = std::time::Instant::now();
        for part in [
            "<a {",
            "<a b=\"",
            "<script ",
            "<script>",
            "<a <",
            "<!--",
            "<a b='<script>",
            "{",
            "{`<script>`",
            "{}<style>",
            "<style>",
            "<style ",
            "<script>`",
            "<script>'\n",
            "<script><!--",
            "{ `",
            "{/if",
            "{'",
            "<a b={`${",
            "{`${<script>",
        ] {
            for end in ["", ">", "</script>", "\"'}>"] {
                drop(find(&(part.repeat(50_000) + end), Lang::Vue));
            }
        }
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn markup_and_vue_script() {
        let src = "<template><!-- a --></template>\n<script>\n// b\n</script>";
        assert_eq!(bodies(src, Lang::Vue), vec!["<!-- a -->", "// b"], "vue");
    }

    #[test]
    fn template_literals_split_around_expressions() {
        let src = "const t = `a ${f({ b: \"c\" }) /* d */} e`;";
        assert_eq!(
            strings(src, Lang::TypeScript),
            vec!["`a ${", "\"c\"", "} e`"],
            "segments"
        );
        assert_eq!(bodies(src, Lang::TypeScript), vec!["/* d */"], "comment");
    }

    #[test]
    fn slashes_behind_values_open_no_regex() {
        for (code, comments) in [
            ("const a = b! / 2; // c\nd = 1 / 3;\n", vec!["// c"]),
            ("a = b()! / 2; // c\n", vec!["// c"]),
            (
                "const b = <Foo a={1} />; // c\nconst d = 1 / 2;\n",
                vec!["// c"],
            ),
            ("a = !/\"/.test(b); // c\"\n", vec!["// c\""]),
            ("a.replace(/>/g, '\"'); // c\n", vec!["// c"]),
            ("a != /\"/; // c\n", vec!["// c"]),
            ("return!/\"/.test(b); // c\n", vec!["// c"]),
            ("return /\"/; // c\n", vec!["// c"]),
            ("let y = a++ / 2; // c\nb = 1 / 3;\n", vec!["// c"]),
            ("let y = a[0]-- / 2; // c\nb = 1 / 3;\n", vec!["// c"]),
            ("a = b + +/\"/.c; // c\n", vec!["// c"]),
            ("a = b.in / 2; // c\nb = 1 / 3;\n", vec!["// c"]),
            ("a = b.of! / 2; // c\nb = 1 / 3;\n", vec!["// c"]),
            ("a = b!! / 2; // c\nb = 1 / 3;\n", vec!["// c"]),
            ("a = !!/\"/.test(b); // c\n", vec!["// c"]),
            ("export default /\"/; // c\n", vec!["// c"]),
            ("a = [.../\"/.exec(b)]; // c\n", vec!["// c"]),
            ("a = [...typeof /\"/]; // c\n", vec!["// c"]),
            ("a = 1. / 2; // c\nb = 1 / 3;\n", vec!["// c"]),
        ] {
            assert_eq!(bodies(code, Lang::TypeScript), comments, "{code}");
        }
    }

    #[test]
    fn block_comments_nest_where_the_language_says_so() {
        let code = "a /* b /**/ c\n*/ d // e\n";
        for lang in [Lang::Rust, Lang::Swift, Lang::Kotlin] {
            assert_eq!(bodies(code, lang), ["/* b /**/ c\n*/", "// e"], "{lang:?}");
        }
        for lang in [Lang::Java, Lang::Go, Lang::C] {
            assert_eq!(bodies(code, lang), ["/* b /**/", "// e"], "{lang:?}");
        }
    }

    #[test]
    fn a_nested_comment_that_never_closes_hides_no_other_comment() {
        let code = "/* a /* b */ c\n// d\n/* /* e */\n";
        assert_eq!(
            bodies(code, Lang::Kotlin),
            ["/* a /* b */", "// d", "/* /* e */"]
        );
        let many = "/* /* */ ".repeat(50_000);
        assert_eq!(bodies(&many, Lang::Swift).len(), 50_000);
    }

    #[test]
    fn texts_of_kotlin_swift_and_java_hold_no_comments() {
        for (code, lang, comments) in [
            (
                "val a = \"\"\"\n  \"a/**\" \"b/**/c\"\n\"\"\"\n// d\n",
                Lang::Kotlin,
                vec!["// d"],
            ),
            ("a(\"\"\"b /* \\\"\"\") // c\n", Lang::Kotlin, vec!["// c"]),
            (
                "a(\"\"\"b /* \"\"\"\"\") // c\n",
                Lang::Kotlin,
                vec!["// c"],
            ),
            (
                "a(\"\"\"${b(\"/*\", '\"', \"\"\"}\"\"\")} /* \"\"\") // c\n",
                Lang::Kotlin,
                vec!["// c"],
            ),
            (
                "a(\"${if (b) { \"/*\" } else \"}\"} /*\") // c\n",
                Lang::Kotlin,
                vec!["// c"],
            ),
            (
                "a('\"') /* b */ + '\"' // c\n",
                Lang::Kotlin,
                vec!["/* b */", "// c"],
            ),
            ("a = \"b\n/* c */\n", Lang::Kotlin, vec!["/* c */"]),
            (
                "let a = \"\"\"\n  \"/*\"\n  \"\"\"\n/* b */\n// c\n",
                Lang::Swift,
                vec!["/* b */", "// c"],
            ),
            ("a(#\"b\" /* \\\"#) // c\n", Lang::Swift, vec!["// c"]),
            (
                "a(##\"\"\"\n\"\"\"# /* \n\"\"\"##) // c\n",
                Lang::Swift,
                vec!["// c"],
            ),
            ("a(\"\\(b(\"/*\")) /*\") // c\n", Lang::Swift, vec!["// c"]),
            (
                "a(#\"\\(b /* \\#(c(\"/*\"))\"#) // d\n",
                Lang::Swift,
                vec!["// d"],
            ),
            (
                "#if a // b\n#endif /* c */\n",
                Lang::Swift,
                vec!["// b", "/* c */"],
            ),
            (
                "a = \"\"\"\n  \"/* \\\"\"\" /*\n  \"\"\"; // b\n",
                Lang::Java,
                vec!["// b"],
            ),
            ("a = \"/*\"; // b\n", Lang::Java, vec!["// b"]),
            ("a($$\"\"\"${\"\"\") // c\n", Lang::Kotlin, vec!["// c"]),
            (
                "a($$\"\"\"it is ${it's} $$${b(\"/*\")}\"\"\") // c\n",
                Lang::Kotlin,
                vec!["// c"],
            ),
            ("a(\"$${b(\"/*\")}\") // c\n", Lang::Kotlin, vec!["// c"]),
            (
                "a(\"b ${ /* \" } */ c } d\") // e\n",
                Lang::Kotlin,
                vec!["// e"],
            ),
            (
                "a(\"b ${ c // \" }\n } d\") // e\n",
                Lang::Kotlin,
                vec!["// e"],
            ),
            ("a(\"${`b\"c`}\") // d\n", Lang::Kotlin, vec!["// d"]),
            ("let b = /\"/ // c\n", Lang::Swift, vec!["// c"]),
            ("let b = #/a\"b/# // c\n", Lang::Swift, vec!["// c"]),
            (
                "let b = #/\n  a\" /* b\n/# // c\n",
                Lang::Swift,
                vec!["// c"],
            ),
            ("let b = c / d; e(\"/\") // f\n", Lang::Swift, vec!["// f"]),
            ("a(1, /) + b(\"/*\", /) // c\n", Lang::Swift, vec!["// c"]),
            ("a(\"\"\"b ${", Lang::Kotlin, Vec::new()),
            ("a(\"\\", Lang::Swift, Vec::new()),
        ] {
            assert_eq!(bodies(code, lang), comments, "{code}");
        }
        for (piece, lang) in [
            ("\"${/*", Lang::Kotlin),
            ("$", Lang::Kotlin),
            ("#/\n", Lang::Swift),
            ("#", Lang::Swift),
            ("= /a", Lang::Swift),
            ("#\"\"\"\"", Lang::Swift),
        ] {
            assert!(bodies(&piece.repeat(50_000), lang).len() < 2, "{piece}");
        }
        let deep = "\"${".repeat(100_000);
        assert_eq!(bodies(&deep, Lang::Kotlin), Vec::<String>::new());
    }

    #[test]
    fn php_comments_stand_only_in_php_code() {
        for (code, comments) in [
            (
                "don't # a\n<?php # b\n$c = 'd'; // e\n",
                vec!["# b", "// e"],
            ),
            (
                "<?php\n#[A] // b\nfunction c() {} /* d\n */\n",
                vec!["// b", "/* d\n */"],
            ),
            (
                "<?php # a ?> it's // b\n<?= 1 // c ?> # d",
                vec!["# a", "// c"],
            ),
            ("<?xml version='1.0' # a ?>\n<?php # b\r\n1;", vec!["# b"]),
            ("<?php \"{$a[\"b # c\"]} # d\" # e", vec!["# e"]),
            ("<?php \"${a} \\\" # b\" . `c # d` # e", vec!["# e"]),
            ("<?php '\\'# a' # b", vec!["# b"]),
            (
                "<?php\n$a = <<<B\n  c # d ' \\\n  BC\n  B . 'e'; # f\n",
                vec!["# f"],
            ),
            ("<?php\n$a = <<< 'B'\r\n# c\r\nB; # d\r\n", vec!["# d"]),
            ("<?php\n$a = <<<\"B\"\nB; # c\n", vec!["# c"]),
            ("<?php 1 << 2; # a", vec!["# a"]),
            ("<?php __HALT_compiler(); # a\n", Vec::new()),
            ("<?php my__halt_compiler(); # a\n", vec!["# a"]),
            ("<?php $a->__halt_compiler; # a\n", vec!["# a"]),
            ("<?php $__halt_compiler; # a\n", vec!["# a"]),
            ("no code # a // b", Vec::new()),
            ("<?php \"{$a['", Vec::new()),
            ("<?php '\\", Vec::new()),
            ("<?php <<<A", Vec::new()),
            ("<?php /* é", vec!["/* é"]),
        ] {
            assert_eq!(bodies(code, Lang::Php), comments, "{code}");
        }
        assert_eq!(
            strings("<?php\n$a = <<<B\n c\n B . \"{$d['e']}\";", Lang::Php),
            ["<<<B\n c\n B", "\"{$d['e']}\""],
            "strings"
        );
    }

    #[test]
    fn regex_literals_hold_quotes_and_slashes() {
        let src = "const q = (v) => `'${v.replace(/'/g, `\\'`)}'`;\nconst k = `${a ?? \"\"}${/^[\\w$-]*/.exec(b)}`;\n// after\nconst r = a / b; // div\nreturn /x\\/[/]y/.test(s) // re\nconst p = [/a/, // word\n  /b%/, // kept\n];\n";
        assert_eq!(
            bodies(src, Lang::JavaScript),
            vec!["// after", "// div", "// re", "// word", "// kept"],
            "comments"
        );
        assert!(
            strings(src, Lang::JavaScript).contains(&"/x\\/[/]y/"),
            "regex"
        );
    }

    #[test]
    fn go_raw_strings_have_no_expressions() {
        let src = "var s = `${x}` // c\n";
        assert_eq!(strings(src, Lang::Go), vec!["`${x}`"], "go");
    }
}
