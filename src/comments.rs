pub(crate) mod every;

use crate::lang::{CommentStyle, Lang};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Comment {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) body: String,
}

const DEEPEST: usize = 200;

pub(crate) struct Marks([bool; 256]);

impl Marks {
    pub(crate) fn new(bytes: impl IntoIterator<Item = u8>) -> Self {
        let mut marks = [false; 256];
        for byte in bytes {
            if let Some(mark) = marks.get_mut(usize::from(byte)) {
                *mark = true;
            }
        }
        Self(marks)
    }

    fn has(&self, byte: u8) -> bool {
        self.0.get(usize::from(byte)).is_some_and(|mark| *mark)
    }

    pub(crate) fn next(&self, bytes: &[u8], from: usize, last: &mut Option<usize>) -> usize {
        let rest = bytes.get(from..).unwrap_or(&[]);
        let plain = rest
            .iter()
            .position(|byte| self.has(*byte))
            .unwrap_or(rest.len());
        let skipped = rest.get(..plain).unwrap_or(&[]);
        if let Some(index) = skipped.iter().rposition(|byte| !byte.is_ascii_whitespace()) {
            *last = Some(from + index);
        }
        from + plain
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Literals {
    Quoted,
    Rust,
    Python,
    Triple,
    Kotlin,
    Swift,
    Css,
    Cpp,
    CSharp,
    Go,
}

#[derive(Debug, Clone, Copy)]
struct Syntax {
    line: &'static [&'static str],
    block_open: &'static str,
    block_close: &'static str,
    nested: bool,
    quotes: &'static [u8],
    literals: Literals,
    escapes_outside_strings: bool,
    javascript: bool,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct Lexed {
    pub(crate) comments: Vec<Comment>,
    pub(crate) after_code: Vec<Comment>,
    pub(crate) strings: Vec<(usize, usize)>,
    pub(crate) is_doubtful: bool,
    pub(crate) has_doubtful_comments: bool,
    pub(crate) needs_parser: bool,
}

pub(crate) fn is_within(spans: &[(usize, usize)], at: usize) -> bool {
    let after = spans.partition_point(|&(start, _)| start <= at);
    after
        .checked_sub(1)
        .and_then(|index| spans.get(index))
        .is_some_and(|&(_, end)| at < end)
}

impl Lexed {
    pub(crate) fn in_string(&self, at: usize) -> bool {
        is_within(&self.strings, at)
    }

    pub(crate) fn comment_at(&self, at: usize) -> Option<&Comment> {
        let after = self.comments.partition_point(|comment| comment.start <= at);
        after
            .checked_sub(1)
            .and_then(|index| self.comments.get(index))
            .filter(|comment| at < comment.end)
    }

    pub(crate) fn every_comment(&self) -> impl Iterator<Item = &Comment> {
        self.comments.iter().chain(&self.after_code)
    }

    pub(crate) fn shifted(self, by: usize) -> Self {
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
            after_code: self.after_code,
            strings: self
                .strings
                .into_iter()
                .map(|(start, end)| (start + by, end + by))
                .collect(),
            is_doubtful: self.is_doubtful,
            has_doubtful_comments: self.has_doubtful_comments,
            needs_parser: self.needs_parser,
        }
    }
}

const CLIKE: Syntax = Syntax {
    line: &["//"],
    block_open: "/*",
    block_close: "*/",
    nested: false,
    quotes: b"\"'`",
    literals: Literals::Quoted,
    escapes_outside_strings: true,
    javascript: false,
};

const SCRIPT: Syntax = Syntax {
    javascript: true,
    ..CLIKE
};

pub(crate) fn lex(text: &str, lang: Lang) -> Lexed {
    if let Some(lexed) = crate::quoting::lex(text, lang) {
        return lexed;
    }
    let rust = lang == Lang::Rust;
    match lang.comment_style() {
        CommentStyle::CLike => scan(
            text,
            Syntax {
                nested: matches!(lang, Lang::Rust | Lang::Swift | Lang::Kotlin),
                literals: match lang {
                    Lang::Rust => Literals::Rust,
                    Lang::C | Lang::Cpp => Literals::Cpp,
                    Lang::CSharp => Literals::CSharp,
                    Lang::Kotlin => Literals::Kotlin,
                    Lang::Java => Literals::Triple,
                    Lang::Swift => Literals::Swift,
                    Lang::Css | Lang::Scss => Literals::Css,
                    Lang::Go => Literals::Go,
                    _ => Literals::Quoted,
                },
                quotes: if rust { b"\"" } else { CLIKE.quotes },
                javascript: lang.is_js_family(),
                ..CLIKE
            },
        ),
        CommentStyle::HashPython => scan(
            text,
            Syntax {
                line: &["#"],
                block_open: "",
                block_close: "",
                nested: false,
                quotes: b"\"'",
                literals: Literals::Python,
                escapes_outside_strings: false,
                javascript: false,
            },
        ),
        CommentStyle::Markup => Lexed {
            comments: markup(text),
            ..Lexed::default()
        },
        CommentStyle::MarkupWithScript => {
            let mut found = Lexed::default();
            let mut around = markup(text).into_iter().peekable();
            let mut blocks = script_blocks(text);
            blocks.sort_unstable();
            let (mut commented, mut scripted) = (0, 0);
            for (start, end) in blocks {
                while let Some(comment) = around.next_if(|comment| comment.start < start) {
                    if comment.start >= scripted {
                        commented = comment.end;
                        found.comments.push(comment);
                    }
                }
                if start >= commented
                    && let Some(inner) = text.get(start..end)
                {
                    let lexed = scan(inner, SCRIPT).shifted(start);
                    found.is_doubtful |= lexed.is_doubtful;
                    found.comments.extend(lexed.comments);
                    found.strings.extend(lexed.strings);
                    scripted = end;
                }
            }
            found
                .comments
                .extend(around.filter(|comment| comment.start >= scripted));
            found.comments.sort_by_key(|comment| comment.start);
            found
        }
        CommentStyle::Hash | CommentStyle::Sql | CommentStyle::None => Lexed::default(),
    }
}

fn markup(text: &str) -> Vec<Comment> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(open) = text.get(from..).and_then(|rest| rest.find("<!")) {
        let start = from + open;
        let rest = text.get(start..).unwrap_or("");
        if rest.starts_with("<![CDATA[") {
            from = rest
                .find("]]>")
                .map_or(text.len(), |close| start + close + 3);
            continue;
        }
        if !rest.starts_with("<!--") {
            from = start + 2;
            continue;
        }
        let end = text
            .get(start + 4..)
            .and_then(|rest| rest.find("-->"))
            .map_or(text.len(), |close| start + 4 + close + 3);
        let body = text.get(start..end).unwrap_or("").to_owned();
        found.push(Comment { start, end, body });
        from = end;
    }
    found
}

pub(crate) fn templates(text: &str) -> Vec<(usize, usize)> {
    let mut blocks = script_blocks(text);
    blocks.retain(|&(start, _)| {
        let before = text.get(..start).unwrap_or("");
        before
            .ends_with('>')
            .then(|| before.rfind('<').and_then(|open| before.get(open..)))
            .flatten()
            .is_some_and(is_template)
    });
    blocks
}

fn is_template(tag: &str) -> bool {
    let tag = tag.to_ascii_lowercase();
    ["text/", "x-", "/html"]
        .iter()
        .any(|kind| tag.contains(kind))
        && tag.contains("type=")
        && !tag.contains("javascript")
        && !tag.contains("babel")
        && !tag.contains("jsx")
}

pub(crate) fn script_blocks(text: &str) -> Vec<(usize, usize)> {
    let mut blocks = Vec::new();
    let mut from = 0;
    let find = |from: usize, name: &[u8]| {
        let bytes = text.as_bytes();
        let mut at = from;
        loop {
            at = position(bytes, at, b"<")?;
            if bytes
                .get(at..at + name.len())
                .is_some_and(|found| found.eq_ignore_ascii_case(name))
            {
                return Some(at);
            }
            at += 1;
        }
    };
    while let Some(tag) = find(from, b"<script") {
        let Some(body_start) = text
            .get(tag..)
            .and_then(|rest| rest.find('>'))
            .map(|gt| tag + gt + 1)
        else {
            break;
        };
        let body_end = find(body_start, b"</script").unwrap_or(text.len());
        blocks.push((body_start, body_end));
        from = body_end;
    }
    if text.starts_with("---")
        && let Some(close) = text.get(3..).and_then(|rest| rest.find("\n---"))
    {
        blocks.push((3, 3 + close));
    }
    blocks
}

fn scan(text: &str, syntax: Syntax) -> Lexed {
    let openers = match syntax.literals {
        Literals::Rust => &b"rbc'"[..],
        Literals::Swift => b"#",
        Literals::Css => b"uU",
        Literals::Cpp => b"R",
        Literals::CSharp => b"@$#",
        _ => b"",
    };
    let markers = syntax.line.iter().chain([&syntax.block_open]);
    let marks = Marks::new(
        markers
            .filter_map(|marker| marker.bytes().next())
            .chain(syntax.quotes.iter().copied())
            .chain(openers.iter().copied())
            .chain(b"\\\"'`{}".iter().copied()),
    );
    let mut lexer = Lexer {
        marks,
        text,
        bytes: text.as_bytes(),
        syntax,
        found: Lexed::default(),
        last: None,
        braces: Vec::new(),
        unclosed_regex: None,
    };
    lexer.code();
    #[cfg(test)]
    before::compare(text, syntax, &lexer.found);
    lexer.found
}

struct Lexer<'a> {
    marks: Marks,
    text: &'a str,
    bytes: &'a [u8],
    syntax: Syntax,
    found: Lexed,
    last: Option<usize>,
    braces: Vec<usize>,
    unclosed_regex: Option<Unclosed>,
}

#[derive(Clone, Copy)]
struct Unclosed {
    hashes: usize,
    line_end: usize,
}

impl Lexer<'_> {
    fn code(&mut self) {
        let (bytes, syntax) = (self.bytes, self.syntax);
        let rust = syntax.literals == Literals::Rust;
        let mut i = self.after_shebang();
        loop {
            i = self.marks.next(bytes, i, &mut self.last);
            let Some(&byte) = bytes.get(i) else { break };
            if syntax.escapes_outside_strings && byte == b'\\' {
                self.found.needs_parser = true;
                self.last = Some(i);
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
            if let Some(next) = self.literal(i) {
                i = self.string(i, next);
                continue;
            }
            if syntax.javascript && byte == b'`' {
                self.found.needs_parser = true;
                i = self.template(i);
                continue;
            }
            if syntax.javascript && byte == b'/' && starts_regex(bytes, i, self.last) {
                self.found.needs_parser = true;
                i = self.string(i, skip_regex(bytes, i));
                continue;
            }
            if syntax.javascript
                && byte == b'/'
                && !self.found.is_doubtful
                && may_hide_a_quote(bytes, i)
            {
                self.found.is_doubtful = true;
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
                self.last = Some(i);
                i += 1;
                continue;
            }
            if let Some(depth) = self.braces.last_mut() {
                match byte {
                    b'{' => *depth += 1,
                    b'}' if *depth == 0 => {
                        _ = self.braces.pop();
                        i = self.template(i);
                        continue;
                    }
                    b'}' => *depth -= 1,
                    _ => {}
                }
            }
            if let Some(end) = self.comment(i) {
                self.found.is_doubtful |= self.is_left_open(i, end);
                self.found.comments.push(make(self.text, i, end));
                i = end;
                continue;
            }
            self.found.needs_parser |= byte == b'/';
            if !byte.is_ascii_whitespace() {
                self.last = Some(i);
            }
            i += 1;
        }
        if !self.braces.is_empty() {
            let end = bytes.len();
            self.found.strings.push((end.saturating_sub(1), end));
        }
    }

    fn after_shebang(&self) -> usize {
        let bytes = self.bytes;
        let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        if self.syntax.javascript && text.starts_with(b"#!") {
            line_end_of_a_script(
                bytes,
                0,
                memchr::memchr(b'\n', bytes).unwrap_or(bytes.len()),
            )
        } else {
            0
        }
    }

    fn string(&mut self, start: usize, end: usize) -> usize {
        self.found.strings.push((start, end));
        self.last = end.checked_sub(1);
        end
    }

    fn is_left_open(&self, start: usize, end: usize) -> bool {
        let (open, close) = (self.syntax.block_open, self.syntax.block_close);
        let comment = self.bytes.get(start..end).unwrap_or(&[]);
        !open.is_empty()
            && comment.starts_with(open.as_bytes())
            && (comment.len() < open.len() + close.len() || !comment.ends_with(close.as_bytes()))
    }

    fn literal(&mut self, i: usize) -> Option<usize> {
        let bytes = self.bytes;
        match self.syntax.literals {
            Literals::Quoted => None,
            Literals::Rust => rust_literal(bytes, i),
            Literals::Triple => triple_string(bytes, i, Fence::Escaped),
            Literals::Python => hole_string(bytes, i, Hole::Python)
                .or_else(|| triple_string(bytes, i, Fence::Escaped)),
            Literals::Kotlin => hole_string(bytes, i, Hole::Kotlin),
            Literals::Swift => raw_swift_string(bytes, i)
                .or_else(|| swift_regex(bytes, i, self.last, &mut self.unclosed_regex))
                .or_else(|| hole_string(bytes, i, Hole::Swift)),
            Literals::Css => bare_url(bytes, i),
            Literals::Cpp => cpp_raw_string(bytes, i),
            Literals::CSharp => verbatim_string(bytes, i, 0)
                .or_else(|| triple_string(bytes, i, Fence::Any))
                .or_else(|| hole_string(bytes, i, Hole::CSharp)),
            Literals::Go => (bytes.get(i) == Some(&b'`'))
                .then(|| position(bytes, i + 1, b"`").map_or(bytes.len(), |close| close + 1)),
        }
    }

    fn template(&mut self, segment: usize) -> usize {
        let mut i = segment + 1;
        while let Some(&byte) = self.bytes.get(i) {
            match byte {
                b'\\' => i += 2,
                b'`' => return self.string(segment, i + 1),
                b'$' if self.bytes.get(i + 1) == Some(&b'{') => {
                    self.braces.push(0);
                    return self.string(segment, i + 2);
                }
                _ => i += 1,
            }
        }
        self.string(segment, self.bytes.len())
    }

    fn comment(&self, i: usize) -> Option<usize> {
        let (bytes, syntax) = (self.bytes, self.syntax);
        let rest = bytes.get(i..)?;
        if !syntax.block_open.is_empty() && rest.starts_with(syntax.block_open.as_bytes()) {
            return Some(block_end(bytes, i, syntax));
        }
        let marker = syntax
            .line
            .iter()
            .find(|marker| rest.starts_with(marker.as_bytes()))?;
        if marker == &"#" && self.syntax.literals == Literals::Rust {
            return None;
        }
        let mut end = i;
        loop {
            let line = bytes.get(end..).unwrap_or(&[]);
            end += memchr::memchr(b'\n', line).unwrap_or(line.len());
            if syntax.javascript {
                return Some(line_end_of_a_script(bytes, i, end));
            }
            let comment = bytes.get(i..end).unwrap_or(&[]);
            let comment = comment.strip_suffix(b"\r").unwrap_or(comment);
            if syntax.literals != Literals::Cpp || !comment.ends_with(b"\\") || end >= bytes.len() {
                return Some(end);
            }
            end += 1;
        }
    }
}

fn message_directive_end(bytes: &[u8], hash: usize) -> Option<usize> {
    let before = bytes.get(..hash).unwrap_or(&[]);
    let mut indent = before.iter().rev().take_while(|byte| **byte != b'\n');
    if !indent.all(u8::is_ascii_whitespace) {
        return None;
    }
    let rest = bytes.get(hash + 1..).unwrap_or(&[]).trim_ascii_start();
    [&b"region"[..], b"endregion", b"error", b"warning"]
        .iter()
        .any(|word| rest.starts_with(word))
        .then(|| position(bytes, hash, b"\n").unwrap_or(bytes.len()))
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

fn separates_digits(bytes: &[u8], i: usize) -> bool {
    let before = bytes.get(..i).unwrap_or(&[]);
    let is_part = |byte: &&u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'\'');
    let first = before.iter().rev().take(LONGEST_NUMBER).take_while(is_part);
    first.last().is_some_and(u8::is_ascii_digit)
}

const LONGEST_NUMBER: usize = 100;

fn skip_quoted(bytes: &[u8], start: usize, quote: u8, multiline: bool) -> usize {
    let mut i = start + 1;
    while let Some(&byte) = bytes.get(i) {
        if byte == b'\\' && quote != b'`' {
            let is_joined = bytes.get(i + 1..i + 3) == Some(b"\r\n");
            i += if is_joined { 3 } else { 2 };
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

fn line_end_of_a_script(bytes: &[u8], start: usize, end: usize) -> usize {
    let line = bytes.get(start..end).unwrap_or(&[]);
    let is_an_end = |at: usize| match line.get(at) {
        Some(b'\r') => at + 1 < line.len(),
        _ => matches!(line.get(at + 1..at + 3), Some(b"\x80\xa8" | b"\x80\xa9")),
    };
    memchr::memchr2_iter(b'\r', 0xe2, line)
        .find(|at| is_an_end(*at))
        .map_or(end, |at| start + at)
}

fn starts_regex(bytes: &[u8], i: usize, last: Option<usize>) -> bool {
    let is_next = |set: &[u8]| bytes.get(i + 1).is_some_and(|next| set.contains(next));
    let closes_a_tag = is_next(b">") && last.and_then(|last| bytes.get(last)) == Some(&b'}');
    !is_next(b"/*") && !closes_a_tag && starts_value(bytes, i, last)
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

const LONGEST_REGEX: usize = 500;

fn may_hide_a_quote(bytes: &[u8], slash: usize) -> bool {
    if matches!(bytes.get(slash + 1), Some(b'/' | b'*')) {
        return false;
    }
    let before = bytes.get(..slash).unwrap_or(&[]);
    if before
        .iter()
        .rev()
        .find(|byte| !matches!(byte, b' ' | b'\t'))
        != Some(&b')')
    {
        return false;
    }
    let near = bytes
        .get(slash..bytes.len().min(slash + LONGEST_REGEX))
        .unwrap_or(&[]);
    let end = skip_regex(near, 0);
    if end >= LONGEST_REGEX {
        return true;
    }
    let body = near.get(1..end).and_then(|body| body.strip_suffix(b"/"));
    body.is_some_and(|body| {
        let is_odd = |quote: u8| memchr::memchr_iter(quote, body).count() % 2 == 1;
        b"\"'`".iter().any(|quote| is_odd(*quote))
            || position(body, 0, b"/*").is_some()
            || position(body, 0, b"//").is_some()
    })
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

fn is_encoding_before(bytes: &[u8], i: usize) -> bool {
    let before = bytes.get(..i).unwrap_or(&[]);
    [&b"u8"[..], b"L", b"u", b"U"]
        .into_iter()
        .any(|prefix| before.ends_with(prefix) && !is_identifier_before(bytes, i - prefix.len()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hole {
    Python,
    Kotlin,
    Swift,
    CSharp,
}

impl Hole {
    const fn marks(self) -> (&'static [u8], u8, u8) {
        match self {
            Self::Python | Self::CSharp => (b"{", b'{', b'}'),
            Self::Kotlin => (b"${", b'{', b'}'),
            Self::Swift => (b"\\(", b'(', b')'),
        }
    }

    const fn fence(self) -> Fence {
        match self {
            Self::Python | Self::Swift => Fence::Escaped,
            Self::Kotlin => Fence::Three,
            Self::CSharp => Fence::Any,
        }
    }

    fn opens_at(self, bytes: &[u8], quote: usize) -> bool {
        let before = bytes.get(..quote).unwrap_or(&[]);
        match self {
            Self::Kotlin | Self::Swift => true,
            Self::CSharp => before.ends_with(b"$"),
            Self::Python => {
                let letters = before
                    .iter()
                    .rev()
                    .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
                    .count();
                let prefix = before.get(quote - letters..).unwrap_or(&[]);
                [&b"f"[..], b"t", b"fr", b"rf", b"tr", b"rt"]
                    .iter()
                    .any(|known| prefix.eq_ignore_ascii_case(known))
            }
        }
    }
}

fn run_of(bytes: &[u8], from: usize, mark: u8, most: usize) -> usize {
    let rest = bytes.get(from..).unwrap_or(&[]).iter().take(most);
    rest.take_while(|byte| **byte == mark).count()
}

fn hole_string(bytes: &[u8], start: usize, hole: Hole) -> Option<usize> {
    let quote = *bytes.get(start)?;
    let is_quote = quote == b'"' || (quote == b'\'' && hole == Hole::Python);
    (is_quote && hole.opens_at(bytes, start)).then(|| skip_holes(bytes, start, hole, 0))
}

fn skip_holes(bytes: &[u8], start: usize, hole: Hole, depth: usize) -> usize {
    let quote = bytes.get(start).copied().unwrap_or(b'"');
    let (open, _, _) = hole.marks();
    let is_triple = run_of(bytes, start, quote, 3) == 3 && hole != Hole::CSharp;
    let most = if hole == Hole::Kotlin { usize::MAX } else { 3 };
    let mut i = start + if is_triple { 3 } else { 1 };
    while let Some(&byte) = bytes.get(i) {
        let rest = bytes.get(i..).unwrap_or(&[]);
        if rest.starts_with(open) {
            let is_doubled =
                matches!(hole, Hole::Python | Hole::CSharp) && rest.get(1) == Some(&b'{');
            i = if is_doubled || depth >= DEEPEST {
                i + 2
            } else {
                skip_hole(bytes, i + open.len(), hole, depth + 1)
            };
        } else if byte == b'\\' && !(is_triple && hole == Hole::Kotlin) {
            i += if rest.get(1) == Some(&b'{') { 1 } else { 2 };
        } else if byte == quote && is_triple {
            let closing = run_of(bytes, i, quote, most);
            if closing >= 3 {
                return i + if hole == Hole::Kotlin { closing } else { 3 };
            }
            i += closing;
        } else if byte == quote {
            return i + 1;
        } else if byte == b'\n' && !is_triple {
            return i;
        } else {
            i += 1;
        }
    }
    bytes.len()
}

fn skip_hole(bytes: &[u8], from: usize, hole: Hole, depth: usize) -> usize {
    let (_, open, close) = hole.marks();
    let is_python = hole == Hole::Python;
    let mut nested = 0_usize;
    let mut brackets = 0_usize;
    let mut i = from;
    while let Some(&byte) = bytes.get(i) {
        if byte == close {
            if nested == 0 {
                return i + 1;
            }
            nested -= 1;
        } else if byte == open {
            nested += 1;
        } else if !is_python && bytes.get(i..).is_some_and(|rest| rest.starts_with(b"/*")) {
            i = position(bytes, i + 2, b"*/").map_or(bytes.len(), |end| end + 2);
            continue;
        } else if !is_python && bytes.get(i..).is_some_and(|rest| rest.starts_with(b"//")) {
            i = position(bytes, i, b"\n").unwrap_or(bytes.len());
            continue;
        } else if hole == Hole::CSharp && matches!(byte, b'@' | b'$') {
            i = verbatim_string(bytes, i, depth).unwrap_or(i + 1);
            continue;
        } else if matches!(byte, b'"' | b'\'') {
            i = if (byte == b'"' || is_python) && hole.opens_at(bytes, i) {
                skip_holes(bytes, i, hole, depth)
            } else {
                triple_string(bytes, i, hole.fence())
                    .unwrap_or_else(|| skip_quoted(bytes, i, byte, false))
            };
            continue;
        } else if is_python {
            match byte {
                b'(' | b'[' => brackets += 1,
                b')' | b']' => brackets = brackets.saturating_sub(1),
                b':' if nested == 0 && brackets == 0 => return skip_format(bytes, i, depth),
                _ => {}
            }
        }
        i += 1;
    }
    bytes.len()
}

fn skip_format(bytes: &[u8], from: usize, depth: usize) -> usize {
    let mut i = from;
    while let Some(&byte) = bytes.get(i) {
        match byte {
            b'}' => return i + 1,
            b'\n' => return i,
            b'{' if depth < DEEPEST => i = skip_hole(bytes, i + 1, Hole::Python, depth + 1),
            _ => i += 1,
        }
    }
    bytes.len()
}

fn swift_regex(
    bytes: &[u8],
    start: usize,
    last: Option<usize>,
    unclosed: &mut Option<Unclosed>,
) -> Option<usize> {
    if start > 0 && bytes.get(start - 1) == Some(&b'#') {
        return None;
    }
    let hashes = run_of(bytes, start, b'#', usize::MAX);
    if bytes.get(start + hashes) != Some(&b'/') {
        return None;
    }
    let body = start + hashes + 1;
    let first = bytes.get(body)?;
    let is_plain = hashes == 0;
    if is_plain && (first.is_ascii_whitespace() || !starts_regex(bytes, start, last)) {
        return None;
    }
    let spans_lines = !is_plain
        && bytes
            .get(body..)?
            .iter()
            .find(|byte| !matches!(byte, b' ' | b'\t' | b'\r'))
            == Some(&b'\n');
    let is_known = |known: Unclosed| known.hashes <= hashes && body < known.line_end;
    if !spans_lines && unclosed.is_some_and(is_known) {
        return None;
    }
    let mut i = body;
    let end = loop {
        let Some(&byte) = bytes.get(i) else {
            if !spans_lines {
                let line_end = bytes.len();
                *unclosed = Some(Unclosed { hashes, line_end });
            }
            return spans_lines.then_some(bytes.len());
        };
        if byte == b'\\' {
            i += 2;
            continue;
        }
        if byte == b'\n' && !spans_lines {
            *unclosed = Some(Unclosed {
                hashes,
                line_end: i,
            });
            return None;
        }
        let closing = bytes.get(i + 1..i + 1 + hashes);
        if byte == b'/' && closing.is_some_and(|marks| marks.iter().all(|mark| *mark == b'#')) {
            break i + 1 + hashes;
        }
        i += 1;
    };
    let holds_text = |byte: &u8| *byte == b'"' || !byte.is_ascii();
    (!is_plain || bytes.get(body..i)?.iter().any(holds_text)).then_some(end)
}

fn raw_swift_string(bytes: &[u8], start: usize) -> Option<usize> {
    if start > 0 && bytes.get(start - 1) == Some(&b'#') {
        return None;
    }
    let rest = bytes.get(start..)?;
    let hashes = rest.iter().take_while(|byte| **byte == b'#').count();
    if hashes == 0 || rest.get(hashes) != Some(&b'"') {
        return None;
    }
    let quotes = if rest.get(hashes..)?.starts_with(b"\"\"\"") {
        3
    } else {
        1
    };
    let close = [b"\"".repeat(quotes), b"#".repeat(hashes)].concat();
    Some(
        position(bytes, start + hashes + quotes, &close).map_or(bytes.len(), |at| at + close.len()),
    )
}

const LONGEST_SASS_HOLE: usize = 1024;

fn skip_sass_hole(bytes: &[u8], from: usize) -> Option<usize> {
    let mut open = 0_usize;
    let rest = bytes.get(from..)?.iter().take(LONGEST_SASS_HOLE);
    for (index, byte) in rest.enumerate() {
        match byte {
            b'{' => open += 1,
            b'}' if open == 0 => return Some(from + index + 1),
            b'}' => open -= 1,
            b'\n' => return None,
            _ => {}
        }
    }
    None
}

fn bare_url(bytes: &[u8], start: usize) -> Option<usize> {
    let rest = bytes.get(start..)?;
    if !rest.get(..4)?.eq_ignore_ascii_case(b"url(") {
        return None;
    }
    let first = rest.iter().skip(4).find(|byte| !byte.is_ascii_whitespace());
    if matches!(first, Some(b'"' | b'\'')) {
        return None;
    }
    let mut i = start + 4;
    loop {
        match bytes.get(i)? {
            b')' => return Some(i + 1),
            b'(' | b'"' | b'\'' | b'\n' => return None,
            b'\\' => i += 2,
            b'#' if bytes.get(i + 1) == Some(&b'{') => i = skip_sass_hole(bytes, i + 2)?,
            _ => i += 1,
        }
    }
}

pub(crate) fn position(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    memchr::memmem::find(bytes.get(from..)?, needle).map(|at| from + at)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fence {
    Escaped,
    Three,
    Any,
}

fn triple_string(bytes: &[u8], start: usize, fence: Fence) -> Option<usize> {
    let rest = bytes.get(start..)?;
    let quote = *rest.first().filter(|byte| matches!(byte, b'"' | b'\''))?;
    let most = |is_whole: bool| if is_whole { usize::MAX } else { 3 };
    let opening = run_of(bytes, start, quote, most(fence == Fence::Any));
    if opening < 3 {
        return None;
    }
    let is_escaped = fence == Fence::Escaped;
    let width = if fence == Fence::Any { opening } else { 3 };
    let mut i = start + width;
    while let Some(&byte) = bytes.get(i) {
        if is_escaped && byte == b'\\' {
            i += 2;
        } else if byte == quote {
            let closing = run_of(bytes, i, quote, most(!is_escaped));
            if closing >= width {
                return Some(i + if is_escaped { width } else { closing });
            }
            i += closing;
        } else {
            i += 1;
        }
    }
    Some(bytes.len())
}

fn cpp_raw_string(bytes: &[u8], start: usize) -> Option<usize> {
    if !bytes.get(start..)?.starts_with(b"R\"")
        || (is_identifier_before(bytes, start) && !is_encoding_before(bytes, start))
    {
        return None;
    }
    let body = start + 2;
    let mut name = bytes.get(body..)?.iter().take(17);
    let open = body + name.position(|byte| *byte == b'(')?;
    let delimiter = bytes.get(body..open)?;
    if delimiter
        .iter()
        .any(|byte| byte.is_ascii_whitespace() || b"\\)\"".contains(byte))
    {
        return None;
    }
    let close = [b")", delimiter, b"\""].concat();
    Some(position(bytes, open, &close).map_or(bytes.len(), |at| at + close.len()))
}

fn verbatim_string(bytes: &[u8], start: usize, depth: usize) -> Option<usize> {
    let rest = bytes.get(start..)?;
    let open = [&b"@\""[..], b"$@\"", b"@$\""]
        .into_iter()
        .find(|open| rest.starts_with(open))
        .map(<[u8]>::len)?;
    let mut i = start + open;
    if open == 3 {
        while let Some(&byte) = bytes.get(i) {
            let is_doubled = bytes.get(i + 1) == Some(&byte);
            i = match byte {
                b'"' if !is_doubled => return Some(i + 1),
                b'{' if !is_doubled && depth < DEEPEST => {
                    skip_hole(bytes, i + 1, Hole::CSharp, depth + 1)
                }
                b'"' | b'{' if is_doubled => i + 2,
                _ => i + 1,
            };
        }
        return Some(bytes.len());
    }
    while let Some(at) = position(bytes, i, b"\"") {
        if bytes.get(at + 1) != Some(&b'"') {
            return Some(at + 1);
        }
        i = at + 2;
    }
    Some(bytes.len())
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

fn block_end(bytes: &[u8], start: usize, syntax: Syntax) -> usize {
    let open = syntax.block_open.as_bytes();
    let close = syntax.block_close.as_bytes();
    if !syntax.nested {
        let body = start + open.len();
        return bytes
            .get(body..)
            .and_then(|rest| memchr::memmem::find(rest, close))
            .map_or(bytes.len(), |at| body + at + close.len());
    }
    let mut depth = 0_usize;
    let mut i = start;
    while i < bytes.len() {
        let rest = bytes.get(i..).unwrap_or(&[]);
        if rest.starts_with(open) {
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

#[cfg(test)]
mod before;

#[cfg(test)]
mod tests {
    use super::lex;
    use crate::lang::Lang;

    fn bodies(text: &str, lang: Lang) -> Vec<String> {
        lex(text, lang)
            .comments
            .into_iter()
            .map(|c| c.body)
            .collect()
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
    fn a_comment_of_a_script_ends_where_its_line_ends() {
        let src = "// a\r// b\u{2028}/* c */ x; // d\u{2029}y; // e \u{201c}f\u{201d}\r\n// g";
        assert_eq!(
            bodies(src, Lang::JavaScript),
            [
                "// a",
                "// b",
                "/* c */",
                "// d",
                "// e \u{201c}f\u{201d}",
                "// g"
            ]
        );
    }

    #[test]
    fn a_shebang_holds_no_comment() {
        let src = "#!/usr/bin/env -S node // x /* y 'z\n// a";
        assert_eq!(bodies(src, Lang::JavaScript), ["// a"]);
        assert_eq!(
            bodies(&format!("\u{feff}{src}"), Lang::TypeScript),
            ["// a"]
        );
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
    fn markup_and_vue_script() {
        let src = "<template><!-- a --></template>\n<script>\n// b\n</script>";
        assert_eq!(bodies(src, Lang::Vue), vec!["<!-- a -->", "// b"], "vue");
        let src =
            "<!-- <script>// a</script> -->\n<script>\nb /* <!-- c --> */\n</script>\n<!-- d -->";
        assert_eq!(
            bodies(src, Lang::Vue),
            vec![
                "<!-- <script>// a</script> -->",
                "/* <!-- c --> */",
                "<!-- d -->"
            ],
            "comments inside of others"
        );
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
    fn strings_inside_an_interpolation_belong_to_the_string() {
        for (lang, text) in [
            (Lang::Python, "f\"{d[\"q\"]}{{\""),
            (Lang::Python, "rf'{d['}']:>{w}}'"),
            (Lang::Python, "f\"\"\"a{\"\"\"x\ny\"\"\"}b\"\"\""),
            (Lang::Kotlin, "\"${\"\"\"x\ny\"\"\"}\""),
            (Lang::Kotlin, "\"\"\"a \\ \"x\" ${b(\"\"\"c\"\"\")}\"\"\"\""),
            (Lang::Kotlin, "\"${f(\"${g(\"}\")}\")}\""),
            (Lang::Swift, "\"\\(f(\"q)\"))\""),
            (Lang::CSharp, "\"{f(\"q\")}\""),
        ] {
            let text = if lang == Lang::CSharp {
                format!("x = ${text} ;")
            } else {
                format!("x = {text} ;")
            };
            let found = strings(&text, lang);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(text.ends_with(&format!("{} ;", found[0])), "{found:?}");
        }
        assert_eq!(strings("x = \"{\" + \"}\"", Lang::Python).len(), 2);
    }

    #[test]
    fn a_swift_regex_may_hold_quotes() {
        for (text, comments) in [
            ("let r = /\"/ // c\n", vec!["// c"]),
            ("let r = #/\"\"\"/# // c\n", vec!["// c"]),
            ("let r = ##/\"/#\"/## // c\n", vec!["// c"]),
            ("let r = #/\n \" // no\n/# // c\n", vec!["// c"]),
            ("f(1, /) // c \" /\n", vec!["// c \" /"]),
            ("let a = b / 2 // \"c\" / d\n", vec!["// \"c\" / d"]),
        ] {
            let found: Vec<_> = lex(text, Lang::Swift)
                .comments
                .into_iter()
                .map(|comment| comment.body)
                .collect();
            assert_eq!(found, comments, "{text}");
        }
    }

    #[test]
    fn prefixed_and_raw_literals_do_not_flip_the_lexer() {
        assert_eq!(
            strings("a = L'\"' + u8'\"' + 1'000 + \"b\";", Lang::Cpp),
            ["'\"'", "'\"'", "\"b\""]
        );
        assert_eq!(
            strings("a = #\"\\\"# + \"b\"", Lang::Swift),
            ["#\"\\\"#", "\"b\""]
        );
        assert_eq!(strings("a++ / 2; t = '/ q'", Lang::JavaScript), ["'/ q'"]);
        assert_eq!(bodies("a { b: url(//c/d) } // e", Lang::Scss), ["// e"]);
    }

    #[test]
    fn hostile_interpolations_neither_overflow_nor_hang() {
        for lang in [
            Lang::Python,
            Lang::Kotlin,
            Lang::Swift,
            Lang::CSharp,
            Lang::Cpp,
            Lang::Css,
            Lang::Scss,
        ] {
            for piece in [
                "f\"{", "\"${", "\"\\(", "$\"{", "{\"", "url(", "url(a)", "url(#{", "#", "R\"",
                "f\"{a:{",
            ] {
                drop(lex(&piece.repeat(50_000), lang));
            }
        }
    }

    #[test]
    fn literals_that_look_like_others_end_where_the_compiler_ends_them() {
        for (text, lang) in [
            ("a(COLOR\"hi (%s)\", \"x\"); // b\n", Lang::Cpp),
            ("a(\"%\"PRIdPTR\" (b\"); // b\n", Lang::Cpp),
            ("a = u8R\"x(\" // c)x\"; // b\n", Lang::Cpp),
            ("val a = \"\"\"\"\"\"\n// b\n", Lang::Kotlin),
            ("val a = \"\"\"\"c\" // d\"\"\"\"\n// b\n", Lang::Kotlin),
            ("a = f\"{x!r:'>10}\"  # b\n", Lang::Python),
            ("a = f\"{x[1:2]:%H'%M}\"  # b\n", Lang::Python),
            ("a = f\"{x!r:{'>'}{w}}\"  # b\n", Lang::Python),
            ("if\"{\" == a:  # b\n", Lang::Python),
            ("a = f\"{\n  b[\"c\"]\n}\"  # b\n", Lang::Python),
            ("a = f\"{\n  b\n}\"\nc = '''\n# d\n'''\n# b\n", Lang::Python),
            ("a{b:url(https://c/#{d($e)}/f)} // b\n", Lang::Scss),
            ("a{b:url(//c?d=\\\"e\\\":\\(4\\))} // b\n", Lang::Scss),
            ("a{b:url($c + \"/d)\")} // b\n", Lang::Scss),
            ("a{b:url(//c/d)} // b\n", Lang::Scss),
        ] {
            let found = bodies(text, lang);
            assert_eq!(found.len(), 1, "{text} {found:?}");
            assert!(found.iter().all(|body| body.ends_with(" b")), "{text}");
        }
    }

    #[test]
    fn go_raw_strings_have_no_expressions() {
        let src = "var s = `${x}` // c\n";
        assert_eq!(strings(src, Lang::Go), vec!["`${x}`"], "go");
    }
}
