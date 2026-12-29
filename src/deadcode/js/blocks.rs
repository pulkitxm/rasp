use std::borrow::Cow;
use std::path::Path;
use std::sync::LazyLock;

use oxc_allocator::Allocator;
use oxc_parser::{Parser, ParserReturn};
use oxc_span::{GetSpan as _, SourceType};
use regex::Regex;

use super::parse::{pattern_length, quoted_length, starts_pattern};
use crate::fmt::depth::{count, is_chain_longer_than, needs_room};

const OPEN: &str = "<script";
const CLOSE: &str = "</script";
const MOST_READ_TWICE: usize = 4 * 1024 * 1024;
const MOST_OF_A_LINE: usize = 1024;
const DEEPEST: usize = 1000;
const LONGEST_CHAIN: usize = 50_000;

type Range = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Syntax {
    Page,
    Component,
    Vue,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Script {
    pub(super) tag: Range,
    pub(super) body: Range,
    whole: usize,
    is_certain: bool,
}

fn within(source: &str, range: Range) -> &str {
    source.get(range.0..range.1).unwrap_or("")
}

fn hide(out: &mut Vec<u8>, text: &str) {
    let blanks = text.bytes();
    out.extend(blanks.map(|byte| if byte == b'\n' { byte } else { b' ' }));
}

pub(super) fn blank(source: &str, keep: &[Range]) -> String {
    let mut out = Vec::with_capacity(source.len());
    let mut from = 0;
    for (start, end) in keep {
        hide(&mut out, within(source, (from, *start)));
        out.extend_from_slice(within(source, (*start, *end)).as_bytes());
        from = *end;
    }
    hide(&mut out, source.get(from..).unwrap_or(""));
    String::from_utf8(out).unwrap_or_default()
}

fn apart(source: &str, keep: &[Range]) -> String {
    let mut text = blank(source, keep);
    for (_, end) in keep {
        if source.get(*end..).is_some_and(|rest| rest.starts_with('<')) {
            text.replace_range(*end..=*end, ";");
        }
    }
    text
}

pub(super) fn scripts(source: &str, start: usize, syntax: Syntax) -> Vec<Script> {
    let lower = (syntax == Syntax::Page).then(|| source.to_ascii_lowercase());
    let text = lower.as_deref().unwrap_or(source);
    let find = |from: usize, what: &str| {
        text.get(from..)
            .and_then(|rest| memchr::memmem::find(rest.as_bytes(), what.as_bytes()))
            .map(|at| from + at)
    };
    let mut marks: Vec<Mark> = if syntax == Syntax::Page {
        Vec::new()
    } else {
        MARKS.iter().map(|mark| Mark::new(*mark, start)).collect()
    };
    let blocks = if syntax == Syntax::Vue {
        custom_blocks(source)
    } else {
        Vec::new()
    };
    let mut found: Vec<Script> = Vec::new();
    let mut patience = MOST_READ_TWICE;
    let mut next_close = start;
    let mut from = start;
    let mut settled = start;
    while let Some(open) = find(from, OPEN) {
        from = open + OPEN.len();
        let block = block_at(&blocks, open);
        let around: Vec<Quote> = marks
            .iter_mut()
            .filter_map(|mark| mark.around(source, open, settled, &blocks))
            .chain(block)
            .collect();
        if let Some(comment) = around.iter().find(|quote| quote.is_comment) {
            from = comment.end;
            settled = from;
            continue;
        }
        let limit = around
            .iter()
            .map(|quote| quote.end)
            .chain(end_of_string(text, open).filter(|_| syntax != Syntax::Page))
            .min();
        let last = limit.unwrap_or(text.len());
        let bytes = text.as_bytes().get(..last).unwrap_or(&[]);
        if !bytes
            .get(from)
            .is_some_and(|byte| matches!(byte, b'>' | b'/') || byte.is_ascii_whitespace())
        {
            continue;
        }
        let end = if patience > 0 {
            tag_end(bytes, from, syntax)
        } else {
            None
        };
        let (end, is_closed) = if let Some(end) = end {
            end
        } else {
            patience = patience.saturating_sub(last - from);
            let rest = bytes.get(from..).unwrap_or(&[]);
            let Some(length) = memchr::memchr(b'>', rest) else {
                from = last;
                continue;
            };
            (from + length + 1, false)
        };
        if next_close < end {
            next_close = find(end, CLOSE).unwrap_or(text.len());
        }
        let whole = if is_closed { end } else { next_close };
        let close = whole.min(last);
        let is_certain = limit.is_none() && (syntax == Syntax::Page || begins_a_part(text, open));
        if is_certain {
            settled = close;
        }
        found.push(Script {
            tag: (from, end - 1),
            body: (end, close),
            whole,
            is_certain,
        });
        from = close;
    }
    found
}

fn tag_end(bytes: &[u8], from: usize, syntax: Syntax) -> Option<(usize, bool)> {
    let is_component = syntax != Syntax::Page;
    let mut at = from;
    let mut is_value = false;
    loop {
        let rest = bytes.get(at..)?;
        let byte = *rest.first()?;
        if byte == b'>' {
            let is_closed = is_component && bytes.get(at - 1) == Some(&b'/');
            return Some((at + 1, is_closed));
        }
        at += match byte {
            b'"' | b'\'' if is_value => memchr::memchr(byte, rest.get(1..)?)? + 2,
            b'`' if is_value && is_component => braces_length(rest)?,
            b'{' if is_component => braces_length(rest)?,
            _ => 1,
        };
        is_value = byte == b'=' || is_value && byte.is_ascii_whitespace();
    }
}

fn braces_length(bytes: &[u8]) -> Option<usize> {
    code_length(bytes, |_, is_closed| is_closed)
}

fn code_length(bytes: &[u8], ends: impl Fn(&[u8], bool) -> bool) -> Option<usize> {
    let mut open: Vec<u8> = Vec::new();
    let mut at = 0;
    loop {
        let rest = bytes.get(at..)?;
        let byte = *rest.first()?;
        if open.last() == Some(&b'`') {
            at += match byte {
                b'\\' => 2,
                b'$' if rest.starts_with(b"${") => {
                    open.push(b'{');
                    2
                }
                b'`' => {
                    _ = open.pop();
                    if ends(rest.get(1..)?, open.is_empty()) {
                        return Some(at + 1);
                    }
                    1
                }
                _ => 1,
            };
            continue;
        }
        at += match byte {
            b'{' | b'(' | b'[' | b'`' => {
                open.push(byte);
                1
            }
            b'}' | b')' | b']' => {
                _ = open.pop();
                1
            }
            b'"' | b'\'' => match quoted_length(rest, byte) {
                1 if rest.get(1) != Some(&b'\n') => return None,
                length => length,
            },
            b'/' if rest.starts_with(b"//") => memchr::memchr(b'\n', rest)?,
            b'/' if rest.starts_with(b"/*") => memchr::memmem::find(rest, b"*/")? + 2,
            b'/' if starts_pattern(bytes, at) => pattern_length(rest),
            _ => 1,
        };
        if ends(bytes.get(at..)?, open.is_empty()) {
            return Some(at);
        }
    }
}

fn holds_code(tag: &str) -> bool {
    static KIND: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"(?:^|\s)(?:type|lang)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#).ok()
    });
    KIND.as_ref().is_none_or(|kind| {
        kind.captures_iter(tag).all(|found| {
            let value = found
                .iter()
                .skip(1)
                .flatten()
                .next()
                .map_or("", |value| value.as_str())
                .trim();
            matches!(
                value,
                "" | "module" | "js" | "jsx" | "ts" | "tsx" | "babel" | "text/babel" | "text/jsx"
            ) || ["javascript", "typescript", "ecmascript"]
                .iter()
                .any(|name| value.contains(name))
        })
    })
}

fn is_plain_typescript(tag: &str) -> bool {
    static LANG: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"(?:^|\s)lang\s*=\s*["']?\s*(?:ts|typescript)\s*(?:["'\s]|$)"#).ok()
    });
    LANG.as_ref().is_some_and(|lang| lang.is_match(tag))
}

#[derive(Debug, Clone, Copy)]
struct Quote {
    start: usize,
    end: usize,
    is_comment: bool,
}

fn line_before(text: &str, at: usize) -> &[u8] {
    let near = text
        .as_bytes()
        .get(at.saturating_sub(MOST_OF_A_LINE)..at)
        .unwrap_or(&[]);
    memchr::memrchr(b'\n', near).map_or(near, |at| near.get(at..).unwrap_or(near))
}

fn begins_a_part(text: &str, at: usize) -> bool {
    line_before(text, at)
        .trim_ascii_end()
        .last()
        .is_none_or(|byte| b">})({&|?:".contains(byte))
}

fn end_of_string(text: &str, at: usize) -> Option<usize> {
    let line = line_before(text, at);
    let above = text
        .as_bytes()
        .get(..at)
        .and_then(|before| before.trim_ascii_end().last());
    let quote = if let Some(quote @ (b'\'' | b'`')) = above {
        *quote
    } else {
        *b"\"`"
            .iter()
            .find(|quote| memchr::memchr_iter(**quote, line).count() % 2 == 1)?
    };
    let rest = text.as_bytes().get(at..)?;
    memchr::memchr(quote, rest).map(|length| at + length)
}

const MARKS: &[(&str, &str)] = &[
    ("<!--", "-->"),
    ("{/*", ""),
    ("{@html", ""),
    ("{`", ""),
    ("<style", "</style"),
];

#[derive(Debug)]
struct Mark {
    open: &'static str,
    close: &'static str,
    from: usize,
    next: Option<Quote>,
    next_close: usize,
    is_over: bool,
}

impl Mark {
    const fn new((open, close): (&'static str, &'static str), from: usize) -> Self {
        Self {
            open,
            close,
            from,
            next: None,
            next_close: 0,
            is_over: false,
        }
    }

    fn around(
        &mut self,
        source: &str,
        at: usize,
        settled: usize,
        blocks: &[Quote],
    ) -> Option<Quote> {
        loop {
            match self.next.filter(|quote| quote.start >= settled) {
                Some(quote) if quote.end > at => return (quote.start <= at).then_some(quote),
                Some(quote) => self.from = quote.end,
                None => self.from = self.from.max(settled),
            }
            self.next = None;
            if self.is_over {
                return None;
            }
            self.next = self.find(source);
            self.is_over = self.next.is_none();
            if let Some(quote) = self.next
                && let Some(block) = block_at(blocks, quote.start)
            {
                (self.next, self.from) = (None, block.end);
            }
        }
    }

    fn find(&mut self, source: &str) -> Option<Quote> {
        let start = self.from + source.get(self.from..)?.find(self.open)?;
        let rest = source.get(start..)?;
        let end = if self.close.is_empty() {
            start + braces_length(rest.as_bytes())?
        } else {
            if self.next_close <= start {
                self.next_close = start + rest.find(self.close)? + self.close.len();
            }
            self.next_close
        };
        let string = end_of_string(source, start);
        let is_comment = matches!(self.open, "<!--" | "{/*");
        Some(Quote {
            start,
            end: string.filter(|_| is_comment).unwrap_or(end).min(end),
            is_comment: is_comment && string.is_none(),
        })
    }
}

fn block_at(blocks: &[Quote], at: usize) -> Option<Quote> {
    blocks
        .get(blocks.partition_point(|block| block.end <= at))
        .filter(|block| block.start <= at)
        .copied()
}

fn custom_blocks(source: &str) -> Vec<Quote> {
    let mut blocks = Vec::new();
    let mut from = 0;
    while let Some(at) = source.get(from..).and_then(|rest| {
        if from == 0 && rest.starts_with('<') {
            Some(0)
        } else {
            rest.find("\n<").map(|at| at + 1)
        }
    }) {
        let start = from + at;
        let rest = source.get(start + 1..).unwrap_or("");
        let length = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .unwrap_or(rest.len());
        let name = rest.get(..length).unwrap_or("");
        from = start + 1;
        if name.is_empty() {
            continue;
        }
        let Some(end) = rest.find(&format!("</{name}")) else {
            break;
        };
        from += end;
        if !matches!(name, "script" | "template" | "style") {
            blocks.push(Quote {
                start,
                end: from,
                is_comment: false,
            });
        }
    }
    blocks
}

pub(super) fn stops_early(ret: &ParserReturn<'_>, text: &str) -> bool {
    if ret.fatal_error || ret.diagnostics.is_empty() {
        return ret.fatal_error;
    }
    let program = &ret.program;
    let mut end = [
        program.hashbang.as_ref().map(|line| line.span.end),
        program
            .directives
            .last()
            .map(|directive| directive.span.end),
        program.body.last().map(|statement| statement.span().end),
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(0) as usize;
    let mut is_empty = |to: usize| {
        let gap = text.get(end..to.max(end)).unwrap_or("");
        end = end.max(to);
        gap.trim_matches(|c: char| c.is_whitespace() || matches!(c, ';' | '\u{feff}'))
            .is_empty()
    };
    for comment in &program.comments {
        if !is_empty(comment.span.start as usize) {
            return true;
        }
        _ = is_empty(comment.span.end as usize);
    }
    !is_empty(text.len())
}

pub(crate) fn is_too_deep(text: &str) -> bool {
    has_many_levels(text) || is_chain_longer_than(LONGEST_CHAIN, text)
}

fn has_many_levels(text: &str) -> bool {
    let bytes = text.as_bytes();
    let opens = |byte| matches!(byte, b'(' | b'[' | b'{' | b'<');
    let has_many = count(bytes, opens) > DEEPEST;
    has_many
        && [true, false]
            .into_iter()
            .all(|skips| nests_too_deep(bytes, skips))
}

pub(crate) fn chain_too_long(text: &str) -> Option<String> {
    is_chain_longer_than(LONGEST_CHAIN, text)
        .then(|| format!("nested more than {LONGEST_CHAIN} levels deep"))
}

pub(crate) fn with_room<T: Send>(text: &str, read: impl Fn() -> T + Sync) -> T {
    if needs_room(text) {
        crate::fmt::on_large_stack(&read).unwrap_or_else(|_| read())
    } else {
        read()
    }
}

fn nests_too_deep(bytes: &[u8], skips: bool) -> bool {
    let (mut brackets, mut tags) = (0_usize, 0_usize);
    let mut last = b' ';
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let next = bytes.get(at + 1).copied().unwrap_or(b' ');
        match byte {
            b'(' | b'[' | b'{' => brackets += 1,
            b')' | b']' | b'}' => brackets = brackets.saturating_sub(1),
            b'<' if next == b'/' => tags = tags.saturating_sub(1),
            b'/' if next == b'>' => tags = tags.saturating_sub(1),
            b'<' if next.is_ascii_alphabetic()
                && !(last.is_ascii_alphanumeric() || b"_$.)]".contains(&last)) =>
            {
                tags += 1;
            }
            _ => {}
        }
        if brackets > DEEPEST || tags > DEEPEST {
            return true;
        }
        let is_apostrophe = *byte == b'\'' && last.is_ascii_alphanumeric();
        last = *byte;
        let rest = bytes.get(at..).unwrap_or(&[]);
        at += match byte {
            _ if !skips || is_apostrophe => 1,
            b'"' | b'\'' | b'`' => quoted_length(rest, *byte),
            b'/' if next == b'/' => memchr::memchr(b'\n', rest).unwrap_or(rest.len()),
            b'/' if next == b'*' => {
                memchr::memmem::find(rest, b"*/").map_or(rest.len(), |end| end + 2)
            }
            b'/' if starts_pattern(bytes, at) => pattern_length(rest),
            _ => 1,
        };
    }
    false
}

fn is_refused(text: &str) -> bool {
    let is_too_deep = |jsx| crate::nesting::script_too_deep(text.as_bytes(), jsx).is_some();
    is_too_deep(true) || is_too_deep(false) || is_chain_longer_than(LONGEST_CHAIN, text)
}

fn parses(text: &str) -> bool {
    !has_many_levels(text)
        && (is_refused(text)
            || [SourceType::tsx(), SourceType::ts()]
                .into_iter()
                .any(|kind| {
                    let allocator = Allocator::default();
                    let ret = Parser::new(&allocator, text, kind).parse();
                    !stops_early(&ret, text)
                }))
}

fn component(source: &str, start: usize, syntax: Syntax) -> Vec<Script> {
    let mut patience = MOST_READ_TWICE;
    let mut found = Vec::new();
    let mut from = start;
    for mut script in scripts(source, start, syntax) {
        if script.body.0 < from {
            continue;
        }
        let is_code = script.is_certain && holds_code(within(source, script.tag));
        if !is_code && !parses(within(source, script.body)) {
            let whole = (script.body.0, script.whole);
            if script.whole == script.body.1 || patience == 0 {
                continue;
            }
            patience = patience.saturating_sub(whole.1 - whole.0);
            if !parses(within(source, whole)) {
                continue;
            }
            script.body = whole;
        }
        from = script.body.1;
        found.push(script);
    }
    found
}

fn frontmatter(source: &str) -> Option<Range> {
    let mut start = source.trim_start_matches('\u{feff}').trim_start();
    while let Some((_, after)) = start
        .strip_prefix("<!--")
        .and_then(|comment| comment.split_once("-->"))
    {
        start = after.trim_start();
    }
    let rest = start.strip_prefix("---")?;
    let open = source.len() - rest.len();
    let mut ends = rest.match_indices("\n---").map(|(at, _)| at).take(10);
    let first = ends.next()?;
    let end = ends
        .next()
        .into_iter()
        .chain(ends)
        .filter(|_| !parses(within(rest, (0, first))))
        .find(|end| parses(within(rest, (0, *end))))
        .unwrap_or(first);
    Some((open, open + end))
}

fn without_list_marks(line: &str) -> &str {
    static MARKS: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"^[\s>]*(?:(?:[-*+]|\d{1,9}[.)])\s+|>\s*)*").ok());
    MARKS
        .as_ref()
        .and_then(|marks| marks.find(line))
        .and_then(|found| line.get(found.end()..))
        .unwrap_or(line)
}

fn ends_a_block(rest: &[u8], is_closed: bool) -> bool {
    let next = rest
        .strip_prefix(b"\n")
        .or_else(|| rest.strip_prefix(b"\r\n"));
    let is_followed_by_a_blank_line = next.is_some_and(|next| {
        next.iter()
            .find(|byte| !matches!(byte, b' ' | b'\t' | b'\r'))
            .is_none_or(|byte| *byte == b'\n')
    });
    is_closed && (rest.is_empty() || is_followed_by_a_blank_line)
}

fn is_divider(text: &str) -> bool {
    let mut marks = text.bytes().filter(|byte| !byte.is_ascii_whitespace());
    let Some(first) = marks.next().filter(|mark| b"-*_".contains(mark)) else {
        return false;
    };
    let mut count = 1;
    marks.all(|mark| {
        count += 1;
        mark == first
    }) && count > 2
}

fn indent(text: &str, from: usize) -> (usize, &str) {
    let rest = text.trim_start_matches([' ', '\t']);
    let blank = text.get(..text.len() - rest.len()).unwrap_or("");
    let column = blank.bytes().fold(from, |column, byte| match byte {
        b'\t' => (column + 1).next_multiple_of(4),
        _ => column + 1,
    });
    (column, rest)
}

fn list_mark(text: &str) -> Option<(&str, &str)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let is_mark = match text.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' => digits == 0,
        b'.' | b')' => (1..10).contains(&digits),
        _ => false,
    };
    let (mark, rest) = text.split_at_checked(digits + 1)?;
    let ends = rest.is_empty() || rest.starts_with([' ', '\t', '\r', '\n']);
    (is_mark && ends && !is_divider(text)).then_some((mark, rest))
}

#[derive(Debug, Default)]
struct Lists {
    columns: Vec<usize>,
    is_in_a_paragraph: bool,
    is_empty: bool,
}

impl Lists {
    fn inner(&self) -> usize {
        self.columns.last().copied().unwrap_or(0)
    }

    fn close(&mut self, column: usize) {
        while self.inner() > column {
            _ = self.columns.pop();
        }
    }

    fn enter<'a>(&mut self, line: &'a str) -> &'a str {
        let (mut column, mut rest) = indent(line, 0);
        if rest.trim().is_empty() {
            self.is_in_a_paragraph = false;
            if std::mem::take(&mut self.is_empty) {
                _ = self.columns.pop();
            }
            return rest;
        }
        self.is_empty = false;
        let interrupts = |mark: &str, after: &str| {
            !self.columns.is_empty()
                || !after.trim().is_empty() && (mark == "1." || mark == "1)" || mark.len() == 1)
        };
        let mut mark = list_mark(rest)
            .filter(|(mark, after)| !self.is_in_a_paragraph || interrupts(mark, after));
        let is_lazy_line = column < self.inner() && is_underline(rest) && !is_divider(rest);
        let is_text = mark.is_none() && (is_prose(rest) || is_lazy_line);
        if !(self.is_in_a_paragraph && is_text) {
            self.close(column);
        }
        while let Some((own, after)) = mark {
            let begin = column + own.len();
            let (end, text) = indent(after, begin);
            self.is_empty = text.trim().is_empty();
            let is_far = end > begin + 4 || self.is_empty;
            self.columns.push(if is_far { begin + 1 } else { end });
            (column, rest) = (end, text);
            mark = list_mark(rest);
        }
        self.is_in_a_paragraph = is_prose(if rest.starts_with('>') {
            without_list_marks(rest)
        } else {
            rest
        }) || self.is_in_a_paragraph && is_lazy_line;
        rest
    }
}

fn holds_text(line: &str) -> bool {
    static TAG: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"</?[A-Za-z][\w.:-]*\s*/?>").ok());
    let outside = line
        .contains('<')
        .then(|| TAG.as_ref())
        .flatten()
        .map_or(Cow::Borrowed(line), |tag| tag.replace_all(line, ""));
    !outside.trim().is_empty() && !outside.contains(['<', '>', '{', '}'])
}

fn is_underline(text: &str) -> bool {
    ['=', '-']
        .iter()
        .any(|mark| text.trim().chars().all(|c| c == *mark))
}

fn is_prose(text: &str) -> bool {
    let text = text.trim();
    let is_block = text.starts_with('<') && !holds_text(text)
        || text.starts_with(['{', '#', '>'])
        || ["```", "~~~"].iter().any(|mark| text.starts_with(mark));
    !is_block && !is_underline(text) && !is_divider(text)
}

fn mdx(source: &str) -> (Vec<Range>, Vec<Range>) {
    let (mut keep, mut examples) = (Vec::new(), Vec::new());
    let mut patience = MOST_READ_TWICE;
    let mut fence: Option<(&str, bool, usize, usize)> = None;
    let mut lists = Lists::default();
    let start = source.len() - source.trim_start_matches('\u{feff}').len();
    let mut at = start;
    while let Some(line) = source
        .get(at..)
        .and_then(|rest| rest.split_inclusive('\n').next())
    {
        let next = at + line.len();
        let here = std::mem::replace(&mut at, next);
        let trimmed = line.trim_start();
        let is_marked = |text: &str| text.starts_with("```") || text.starts_with("~~~");
        let marks = |text: &'_ str| text.len() - text.trim_start_matches(['`', '~']).len();
        if let Some((open, is_quoted, column, begin)) = fence {
            let has_left = if is_quoted {
                !trimmed.starts_with('>')
            } else {
                !trimmed.is_empty() && indent(line, 0).0 < column
            };
            if has_left {
                examples.push((begin, here));
                fence = None;
            } else {
                let own = line
                    .trim_start_matches(|c: char| c == ' ' || c == '\t' || is_quoted && c == '>');
                let (own, after) = own.split_at(marks(own));
                if is_marked(own) && own.starts_with(open) && after.trim().is_empty() {
                    examples.push((begin, next));
                    fence = None;
                }
                continue;
            }
        }
        let follows_prose = lists.is_in_a_paragraph;
        let text = lists.enter(line);
        let is_quoted = text.starts_with('>');
        let text = if is_quoted {
            without_list_marks(text)
        } else {
            text
        };
        let length = marks(text);
        let (own, after) = text.split_at(length);
        if is_marked(own) && !(own.starts_with('`') && after.contains('`')) {
            fence = Some((own, is_quoted, lists.inner(), here));
            continue;
        }
        let is_esm = ["import", "export"].iter().any(|word| {
            trimmed.strip_prefix(word).is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_whitespace() || matches!(c, '{' | '*' | '"' | '\''))
            })
        });
        if !is_esm {
            let is_comment = trimmed.starts_with("<!--");
            let begin = if is_comment {
                Some(line.len() - trimmed.len())
            } else {
                line.find("{/*").into_iter().chain(line.find("{`")).min()
            };
            if let Some(begin) = begin
                && patience > 0
            {
                let rest = source.as_bytes().get(here + begin..).unwrap_or(&[]);
                let length = if is_comment {
                    memchr::memmem::find(rest, b"-->").map(|end| end + 3)
                } else {
                    braces_length(rest)
                };
                match length {
                    Some(length) => at = next.max(here + begin + length),
                    None => patience = patience.saturating_sub(rest.len()),
                }
            }
            continue;
        }
        let rest = source.as_bytes().get(here..).unwrap_or(&[]);
        let first = here + paragraph_length(rest);
        let mut end = first;
        let mut is_whole = parses(within(source, (here, first)));
        let may_go_on = is_open(within(source, (here, first)));
        if !is_whole && may_go_on && patience > 0 {
            let balanced = code_length(rest, ends_a_block).map(|length| here + length);
            patience = patience.saturating_sub(balanced.map_or(rest.len(), |end| end - here));
            if let Some(balanced) = balanced.filter(|end| *end > first)
                && parses(within(source, (here, balanced)))
            {
                (end, is_whole) = (balanced, true);
            }
        }
        while !is_whole && may_go_on && patience > 0 && end < source.len() {
            end += paragraph_length(source.as_bytes().get(end..).unwrap_or(&[]));
            patience = patience.saturating_sub(end - here);
            is_whole = parses(within(source, (here, end)));
        }
        if !is_whole {
            end = first;
        }
        let is_broken = !is_whole
            && !follows_prose
            && trimmed.len() == line.len()
            && is_code(within(source, (here, first)));
        if is_whole || is_broken {
            keep.push((here, end));
            lists.is_in_a_paragraph = false;
            at = end.max(next);
        }
    }
    (keep, examples)
}

fn paragraph_length(bytes: &[u8]) -> usize {
    let mut at = 0;
    let mut has_text = false;
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        let is_blank = line.trim_ascii().is_empty();
        if is_blank && has_text {
            break;
        }
        has_text |= !is_blank;
        at += line.len();
    }
    at
}

fn is_open(text: &str) -> bool {
    let depth = text.bytes().fold(0_i32, |depth, byte| match byte {
        b'(' | b'[' | b'{' => depth.saturating_add(1),
        b')' | b']' | b'}' => depth.saturating_sub(1),
        _ => depth,
    });
    depth > 0
        || text.trim_end().ends_with('=')
        || text.rfind("/*") > text.rfind("*/")
        || memchr::memchr_iter(b'`', text.as_bytes()).count() % 2 == 1
}

fn is_code(text: &str) -> bool {
    static CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(
            r#"(?x)
            ^\s*import\s*(?:type\s+)?(?:[\w$]+\s*,\s*)?(?:\{|\*\s*as\s+[\w$]+\s+from\b)
            |^\s*import\s*(?:(?:type\s+)?[\w$]+\s+from\s*)?["'][^"'\n]*["'][\ \t]*(?:$|[;\r\n]|\w*[^\w\s.,:!?])
            |^\s*export\s*(?:\{[^}]*(?:$|\}\s*(?:$|;|from\b|[/\w]*[^\w\s.,:!?]))|\*\s*(?:from|as)\b)
            |^\s*export\s+(?:default\s+)?(?:async\s+)?(?:(?:const|let|var)\s+[\w$]+\s*[=:]|function\s*\*?\s*[\w$]*\s*[(<]|class\s+[\w$]+\s*(?:[<{]|extends\b)|class\s*\{|type\s+[\w$]+\s*[=<]|(?:interface|enum)\s+[\w$]+\s*(?:[<{]|extends\b))
            |^\s*export\s+default\s*[({]
            |^\s*export\s[^\n]*\bimport\s*\(\s*["'`]
            "#,
        )
        .ok()
    });
    CODE.as_ref().is_none_or(|code| code.is_match(text))
}

#[derive(Debug)]
pub(super) struct Code {
    pub(super) text: String,
    pub(super) kinds: [SourceType; 2],
    pub(super) named: Vec<(u32, String)>,
}

fn named_outside(source: &str, keep: &[Range], examples: &[Range]) -> Vec<(u32, String)> {
    static NAMED: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"\b(?:from|import|require|URL)\s*\(?\s*(?:/\*[^*]*\*/\s*)*["'`]([^"'`\n]+)["'`]|\bsrc\s*=\s*\{?\s*["'`]?([^"'`\s<>{}()]+)["'`\s>}]"#)
            .ok()
    });
    let is_within = |ranges: &[Range], at: usize| {
        let later = ranges.partition_point(|(_, end)| *end <= at);
        ranges.get(later).is_some_and(|(start, _)| *start <= at)
    };
    NAMED.as_ref().map_or_default(|named| {
        named
            .captures_iter(source)
            .filter_map(|found| found.get(1).or_else(|| found.get(2)))
            .filter(|name| !name.as_str().contains("${"))
            .filter(|name| !is_within(keep, name.start()) && !is_within(examples, name.start()))
            .filter_map(|name| Some((u32::try_from(name.start()).ok()?, name.as_str().to_owned())))
            .collect()
    })
}

pub(super) fn code(path: &Path, source: &str) -> Option<Code> {
    let (is_astro, syntax) = match path.extension().and_then(|e| e.to_str()) {
        Some("vue") => (false, Syntax::Vue),
        Some("svelte") => (false, Syntax::Component),
        Some("astro") => (true, Syntax::Component),
        Some("mdx") => {
            let (keep, examples) = mdx(source);
            return Some(Code {
                text: apart(source, &keep),
                kinds: [SourceType::tsx(), SourceType::ts()],
                named: named_outside(source, &keep, &examples),
            });
        }
        _ => return None,
    };
    let front = is_astro.then(|| frontmatter(source)).flatten();
    let found = component(source, front.map_or(0, |(_, end)| end), syntax);
    let is_typescript = found
        .iter()
        .any(|script| is_plain_typescript(within(source, script.tag)));
    let kinds = if is_typescript {
        [SourceType::ts(), SourceType::tsx()]
    } else {
        [SourceType::tsx(), SourceType::ts()]
    };
    let keep: Vec<Range> = front
        .into_iter()
        .chain(found.iter().map(|script| script.body))
        .collect();
    Some(Code {
        text: apart(source, &keep),
        kinds,
        named: named_outside(source, &keep, &[]),
    })
}

#[cfg(test)]
mod tests;
