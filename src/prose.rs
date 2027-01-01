use std::cell::LazyCell;
use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::rules::is_invisible;

type Span = (usize, usize);

const LONGEST_LINE: usize = 10_000;
const RAW: &[&str] = &[
    "code", "kbd", "math", "pre", "samp", "script", "style", "svg", "textarea", "tt",
];

static INLINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\]\((?:[^()\n]|\([^()\n]*\))*\)|</?[a-zA-Z][^<>]*>|https?://\S+").ok()
});

static BRACKETS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\[\[[^\]\n]*\]\]|\[[^\[\]\n]*\]").ok());

fn only_with<'r>(
    regex: &'r LazyLock<Option<Regex>>,
    marks: &[&str],
    text: &str,
) -> Option<&'r Regex> {
    marks
        .iter()
        .any(|mark| text.contains(mark))
        .then(|| regex.as_ref())
        .flatten()
}

fn inline_values(text: &str, from: usize) -> impl Iterator<Item = Span> {
    let labels = only_with(&BRACKETS, &["["], text)
        .into_iter()
        .flat_map(move |regex| regex.find_iter(text))
        .filter(move |found| {
            !text
                .get(found.end()..)
                .is_some_and(|rest| rest.starts_with('('))
        });
    only_with(&INLINE, &["](", "<", "://"], text)
        .into_iter()
        .flat_map(move |regex| regex.find_iter(text))
        .chain(labels)
        .map(move |found| (from + found.start(), from + found.end()))
}

fn code_spans(text: &str, from: usize) -> Vec<Span> {
    let mut found = Vec::new();
    if memchr::memchr(b'`', text.as_bytes()).is_none() {
        return found;
    }
    let mut unsure = false;
    for (start, line) in lines(text) {
        if line.trim().is_empty() {
            unsure = false;
            continue;
        }
        let mut open: Option<(usize, usize)> = None;
        let bytes = line.as_bytes();
        let mut i = 0;
        while let Some(tick) = bytes.get(i..).and_then(|rest| memchr::memchr(b'`', rest)) {
            let at = i + tick;
            let rest = bytes.get(at..).unwrap_or(&[]);
            let length = rest.iter().take_while(|byte| **byte == b'`').count();
            i = at + length;
            let before = bytes.get(..at).unwrap_or(&[]);
            let escapes = before.iter().rev().take_while(|byte| **byte == b'\\');
            if open.is_none() && escapes.count() % 2 == 1 {
                unsure |= length > 1;
                continue;
            }
            match open {
                None => open = Some((at, length)),
                Some((from_tick, opened)) if opened == length => {
                    found.push((from + start + from_tick, from + start + i));
                    open = None;
                }
                Some(_) => {}
            }
        }
        unsure |= open.is_some();
        if unsure {
            found.push((from + start, from + start + line.len()));
        }
    }
    found
}

fn with_inline_values(text: &str, mut found: Vec<Span>) -> Vec<Span> {
    crate::quoting::join(&mut found);
    let mut inline = Vec::new();
    let mut from = 0;
    for &(start, end) in found.iter().chain([&(text.len(), text.len())]) {
        let part = text.get(from..start).unwrap_or("");
        inline.extend(code_spans(part, from));
        inline.extend(inline_values(part, from));
        from = end;
    }
    found.extend(inline);
    crate::quoting::join(&mut found);
    found
}

struct Fence<'a> {
    mark: &'a str,
    start: usize,
    indent: usize,
}

fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut ends = memchr::memchr_iter(b'\n', text.as_bytes());
    let mut from = 0;
    std::iter::from_fn(move || {
        let end = ends.next().map_or(text.len(), |at| at + 1);
        let start = std::mem::replace(&mut from, end);
        text.get(start..end)
            .filter(|line| !line.is_empty())
            .map(|line| (start, line))
    })
}

fn indent_of(line: &str) -> usize {
    line.chars()
        .map_while(|c| match c {
            ' ' => Some(1),
            '\t' => Some(4),
            _ => None,
        })
        .sum()
}

fn fence_mark(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches([' ', '\t', '>']);
    let first = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = rest.len() - rest.trim_start_matches(first).len();
    (length >= 3)
        .then(|| rest.get(..length))
        .flatten()
        .filter(|_| first == '~' || !rest.get(length..).unwrap_or("").contains('`'))
}

fn after_bullets(line: &str) -> &str {
    let mut rest = line;
    loop {
        let inner = rest.trim_start_matches([' ', '\t', '>']);
        let digits = inner.len() - inner.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let marks: &[char] = if digits > 0 {
            &['.', ')']
        } else {
            &['-', '*', '+']
        };
        let after = inner.get(digits..).unwrap_or("").strip_prefix(marks);
        let Some(after) = after.filter(|after| after.starts_with([' ', '\t'])) else {
            return rest;
        };
        rest = after;
    }
}

fn closes(line: &str, mark: &str) -> bool {
    fence_mark(line).is_some_and(|close| {
        close.starts_with(mark)
            && line
                .trim_start_matches([' ', '\t', '>'])
                .trim_start_matches(close.chars().next().unwrap_or('`'))
                .trim()
                .is_empty()
    })
}

pub(crate) struct Fenced<'a> {
    pub(crate) language: &'a str,
    pub(crate) whole: Span,
    pub(crate) body: Span,
}

pub(crate) fn fences(text: &str) -> Vec<Fenced<'_>> {
    let mut found = Vec::new();
    if !text.contains("```") && !text.contains("~~~") {
        return found;
    }
    let from = front_matter(text).map_or(0, |(_, end)| end);
    let last_comment = text.rfind("-->").unwrap_or(0);
    let mut in_comment = false;
    let mut open: Option<(Fence<'_>, Fenced<'_>)> = None;
    for (start, line) in lines(text).filter(|&(start, _)| start >= from) {
        let end = start + line.len();
        if let Some((fence, mut fenced)) = open.take() {
            if closes(line, fence.mark) && indent_of(quoted(line)) <= fence.indent + 3 {
                fenced.whole.1 = end;
                fenced.body.1 = start;
                found.push(fenced);
            } else {
                open = Some((fence, fenced));
            }
            continue;
        }
        let opens = line.rfind("<!--").is_some_and(|at| {
            line.rfind("-->").is_none_or(|close| close < at) && start + at < last_comment
        });
        if in_comment || opens {
            in_comment = opens || !line.contains("-->");
            continue;
        }
        let inside = after_bullets(line);
        if let Some(mark) = fence_mark(inside) {
            let info = inside.split_once(mark).map_or("", |(_, info)| info);
            open = Some((
                Fence {
                    mark,
                    start,
                    indent: line.len() - inside.len() + indent_of(quoted(inside)),
                },
                Fenced {
                    language: info.trim(),
                    whole: (start, text.len()),
                    body: (end, text.len()),
                },
            ));
        }
    }
    found.extend(open.map(|(_, fenced)| fenced));
    found
}

fn front_matter(text: &str) -> Option<Span> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    if body.starts_with("{\n") || body.starts_with("{\r\n") {
        let mut found = lines(text).skip(1);
        return found
            .find(|(_, line)| line.starts_with('}'))
            .map(|(start, line)| (0, start + line.len()));
    }
    let mark = ["---", "+++"].into_iter().find(|mark| {
        body.strip_prefix(mark)
            .is_some_and(|rest| rest.starts_with(['\n', '\r']))
    })?;
    let mut found = lines(text).skip(1);
    found
        .find(|(_, line)| {
            let line = line.trim_end();
            line == mark || (mark == "---" && line == "...")
        })
        .map(|(start, line)| (0, start + line.len()))
}

fn quoted(line: &str) -> &str {
    let mut rest = line;
    while let Some(inner) = rest
        .trim_start_matches(' ')
        .strip_prefix('>')
        .filter(|_| indent_of(rest) < 4)
    {
        rest = inner.strip_prefix(' ').unwrap_or(inner);
    }
    rest
}

fn opened_element(line: &str) -> Option<(&'static str, bool)> {
    if !line.contains('<') {
        return None;
    }
    let line = line.to_ascii_lowercase();
    let ends = |name: &&'static str| {
        let open = format!("<{name}");
        let at = line.match_indices(&open).map(|(at, _)| at).find(|at| {
            !line.get(..*at).unwrap_or("").ends_with('`')
                && !line
                    .get(at + open.len()..)
                    .unwrap_or("")
                    .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
        })?;
        let close = format!("</{name}");
        Some((*name, line.get(at..)?.contains(&close)))
    };
    let found = || RAW.iter().filter_map(ends);
    found()
        .find(|(_, is_closed)| !is_closed)
        .or_else(|| found().next())
}

fn is_underline(line: &str) -> bool {
    let line = line.trim();
    ['=', '-']
        .iter()
        .any(|mark| !line.is_empty() && line.trim_start_matches(*mark).is_empty())
}

fn is_rule(line: &str) -> bool {
    let line = line.trim();
    ['*', '-', '_'].iter().any(|mark| {
        line.matches(*mark).count() >= 3 && line.trim_matches([*mark, ' ', '\t']).is_empty()
    })
}

fn holds_code_after_a_bullet(line: &str) -> bool {
    let rest = line.trim_start();
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let marks: &[char] = if digits > 0 {
        &['.', ')']
    } else {
        &['-', '*', '+']
    };
    rest.get(digits..)
        .and_then(|rest| rest.strip_prefix(marks))
        .is_some_and(|rest| indent_of(rest) >= 5)
}

static TAG: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\{%-?\s*(end)?(\w+)|\{\{[<%]-?\s*(/)?\s*([\w-]+)").ok());

fn paired_tags(text: &str) -> Vec<Span> {
    let mut open: HashMap<&str, usize> = HashMap::new();
    let mut found = Vec::new();
    let regex = only_with(&TAG, &["{%", "{{"], text);
    for tag in regex.iter().flat_map(|regex| regex.captures_iter(text)) {
        let (Some(all), Some(name)) = (tag.get(0), tag.get(2).or_else(|| tag.get(4))) else {
            continue;
        };
        let closes = tag.get(1).is_some() || tag.get(3).is_some();
        if !closes {
            _ = open.entry(name.as_str()).or_insert_with(|| all.start());
        } else if let Some(start) = open.remove(name.as_str()) {
            found.push((start, all.end()));
        }
    }
    crate::quoting::join(&mut found);
    found
}

fn is_heading(line: &str) -> bool {
    let rest = line.trim_start();
    let marks = rest.len() - rest.trim_start_matches('#').len();
    (1..=6).contains(&marks)
        && rest
            .get(marks..)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\n', '\r']))
}

fn defines_a_link(line: &str) -> bool {
    let rest = line.trim_start();
    rest.starts_with('[') && !rest.starts_with("[^") && rest.contains("]:")
}

#[derive(Default)]
struct Script {
    open: usize,
    is_statement: bool,
}

impl Script {
    fn holds(&mut self, line: &str) -> bool {
        let was_open = self.open > 0;
        if ["import ", "export "]
            .iter()
            .any(|word| line.starts_with(word))
        {
            self.is_statement = true;
        }
        if line.trim().is_empty() && !was_open {
            self.is_statement = false;
        }
        for byte in line.bytes() {
            match byte {
                b'{' => self.open += 1,
                b'}' => self.open = self.open.saturating_sub(1),
                _ => {}
            }
        }
        was_open || self.is_statement || line.contains(['{', '}'])
    }
}

pub(crate) fn markdown_values(text: &str, is_mdx: bool) -> Vec<Span> {
    with_inline_values(text, markdown_blocks(text, is_mdx))
}

fn markdown_blocks(text: &str, is_mdx: bool) -> Vec<Span> {
    let mut found: Vec<Span> = front_matter(text).into_iter().collect();
    let body = found.first().map_or(0, |&(_, end)| end);
    let mut fence: Option<Fence<'_>> = None;
    let mut raw: Option<String> = None;
    let mut script = Script::default();
    let (mut is_math, mut in_code, mut after_blank) = (false, false, true);
    let tags = paired_tags(text);
    let mut depth = 0;
    let mut in_comment = false;
    let last_comment = text.rfind("-->").unwrap_or(0);
    let mut paragraph = body;
    let mut rest = lines(text).filter(|&(start, _)| start >= body).peekable();
    while let Some((start, line)) = rest.next() {
        let end = start + line.len();
        if let Some(open) = &fence {
            if closes(line, open.mark) && indent_of(quoted(line)) <= open.indent + 3 {
                found.push((open.start, end));
                fence = None;
                after_blank = true;
            }
            continue;
        }
        if let Some(close) = &raw {
            found.push((start, end));
            if line.to_ascii_lowercase().contains(close) {
                raw = None;
            }
            continue;
        }
        let opens = line.rfind("<!--").is_some_and(|open| {
            line.rfind("-->").is_none_or(|close| close < open) && start + open < last_comment
        });
        if in_comment || opens {
            in_comment = opens || !line.contains("-->");
            found.push((start, end));
            after_blank = true;
            continue;
        }
        if line.contains("{{") || line.contains("{%") || crate::comments::is_within(&tags, start) {
            found.push((start, end));
        }
        let inside = after_bullets(line);
        if let Some(mark) = fence_mark(inside) {
            fence = Some(Fence {
                mark,
                start,
                indent: line.len() - inside.len() + indent_of(quoted(inside)),
            });
            continue;
        }
        let element = opened_element(line);
        if let Some((name, false)) = element {
            raw = Some(format!("</{name}"));
        }
        let marks = line.matches("$$").count();
        let opens = line.contains("\\[") && !line.contains("\\]");
        if is_math || opens || line.matches('$').count() > 1 || line.len() > LONGEST_LINE {
            found.push((start, end));
        }
        if line.contains("\\(") {
            found.push((start, end));
        }
        is_math = opens || (is_math ^ (marks % 2 == 1)) && !line.contains("\\]");
        if (is_mdx && script.holds(line)) || element.is_some() {
            found.push((start, end));
        }
        let quotes = line.len();
        let line = quoted(line);
        let is_as_deep = quotes - line.len() == depth;
        depth = quotes - line.len();
        after_blank |= !is_as_deep;
        if line.trim().is_empty() {
            after_blank = true;
            continue;
        }
        if after_blank {
            paragraph = start;
        }
        in_code = indent_of(line) >= 4 && (after_blank || in_code);
        after_blank = !in_code && (is_heading(line) || is_rule(line));
        if in_code || after_blank || defines_a_link(line) || holds_code_after_a_bullet(line) {
            found.push((start, end));
        } else if rest
            .peek()
            .is_some_and(|(_, next)| is_underline(quoted(next)))
        {
            found.push((paragraph, end));
        }
    }
    found.extend(fence.map(|open| (open.start, text.len())));
    found
}

const NO_PROSE: &[&str] = &[
    "`", "::", "|", "<<", ">>", "[[", "{", "$", "image:", "link:", "xref:", "\t", "\\",
];

pub(crate) fn holds_byte(text: &str, is_wanted: impl Fn(u8) -> u8) -> bool {
    const AT_ONCE: usize = 1024;
    text.as_bytes()
        .chunks(AT_ONCE)
        .any(|part| part.iter().fold(0, |found, &byte| found | is_wanted(byte)) != 0)
}

fn may_mark(byte: u8) -> u8 {
    u8::from(byte | 2 == b'>')
        | u8::from((byte | 32).wrapping_sub(b'{') < 3)
        | u8::from(byte == b'`')
        | u8::from(byte == b':')
        | u8::from(byte == b'$')
        | u8::from(byte == b'\t')
}

struct Marks {
    may_be_there: bool,
    no_prose: Vec<&'static str>,
    has_wide_gaps: bool,
}

impl Marks {
    fn of(text: &str) -> Self {
        let holds = |mark: &str| memchr::memmem::find(text.as_bytes(), mark.as_bytes()).is_some();
        let may_be_there = holds_byte(text, may_mark);
        Self {
            may_be_there,
            no_prose: NO_PROSE
                .iter()
                .copied()
                .filter(|mark| may_be_there && holds(mark))
                .collect(),
            has_wide_gaps: holds("  "),
        }
    }

    const fn is_plain(&self) -> bool {
        self.no_prose.is_empty() && !self.has_wide_gaps
    }
}

fn is_sentence(line: &str, marks: &Marks) -> bool {
    let line = line.trim();
    let is_spaced = |at: usize| {
        line.get(..at)
            .is_some_and(|before| !before.ends_with(['.', '?', '!', ':', ' ']))
    };
    line.len() <= LONGEST_LINE
        && line.contains(char::is_alphanumeric)
        && !line.starts_with(['.', ':', '[', '=', '#', '+', '/', '>', '%', ';'])
        && !marks.no_prose.iter().any(|mark| line.contains(mark))
        && !(marks.has_wide_gaps && line.match_indices("  ").any(|(at, _)| is_spaced(at)))
}

pub(crate) fn text_values(text: &str) -> Vec<Span> {
    let mut found = Vec::new();
    let mut delimiter: Option<&str> = None;
    let mut block: Option<(usize, bool)> = None;
    let mut is_literal = false;
    let mut depth = 0;
    let mut close = |block: &mut Option<(usize, bool)>, end: usize| {
        if let Some((start, false)) = block.take() {
            found.push((start, end));
        }
    };
    let last_of: LazyCell<HashMap<&str, usize>, _> = LazyCell::new(|| {
        lines(text)
            .map(|(start, line)| (line.trim_end(), start))
            .filter(|(line, _)| is_delimiter(line))
            .collect()
    });
    let marks = Marks::of(text);
    let is_plain = marks.is_plain();
    let goes_on = |line: &str| {
        is_plain
            && line.len() <= LONGEST_LINE
            && line.starts_with(|c: char| c.is_ascii_alphanumeric())
    };
    let has_partner = |content, end| last_of.get(content).is_some_and(|last| *last >= end);
    for (start, line) in lines(text) {
        if block.is_some() && delimiter.is_none() && goes_on(line) {
            is_literal = false;
            continue;
        }
        let end = start + line.len();
        let content = line.trim_end_matches(|c: char| c.is_whitespace() || is_invisible(c));
        if let Some(mark) = delimiter {
            if content == mark && !(is_border(mark) && has_partner(content, end)) {
                delimiter = None;
                close(&mut block, end);
            }
            continue;
        }
        if content.is_empty() {
            close(&mut block, start);
            continue;
        }
        if is_delimiter(content) && has_partner(content, end) {
            if let Some((_, is_free)) = &mut block {
                *is_free = false;
            }
            close(&mut block, start);
            delimiter = Some(content);
            block = Some((start, false));
            continue;
        }
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        if block.is_none() {
            depth = if line.starts_with(['-', '*']) { 2 } else { 0 };
        }
        let (_, is_free) =
            block.get_or_insert_with(|| (start, !is_literal && !line.starts_with([' ', '\t'])));
        *is_free &= is_sentence(line, &marks) && indent_of(line) <= depth;
        is_literal = content.ends_with("::");
    }
    close(&mut block, text.len());
    if marks.may_be_there {
        with_inline_values(text, found)
    } else {
        crate::quoting::join(&mut found);
        found
    }
}

fn is_delimiter(line: &str) -> bool {
    if line.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        return false;
    }
    let first = line.chars().next().unwrap_or(' ');
    let is_mark = matches!(first, '-' | '.' | '+' | '/' | '*' | '_');
    (line.len() >= 4 && is_mark && line.trim_start_matches(first).is_empty())
        || fence_mark(line).is_some()
        || is_border(line)
}

fn is_border(line: &str) -> bool {
    line.trim().contains(' ')
        && ['=', '-']
            .iter()
            .any(|mark| line.trim_matches([*mark, ' ']).is_empty())
}

#[cfg(test)]
mod tests {
    use super::{Marks, NO_PROSE, code_spans, inline_values, markdown_values, text_values};

    fn holds(spans: &[(usize, usize)], text: &str) -> bool {
        let at = text.find('@').unwrap();
        crate::comments::is_within(spans, at)
    }

    #[test]
    fn code_math_html_and_link_targets_are_values_in_markdown() {
        for text in [
            "---\na: @\n---\nc\n",
            "\u{feff}---\na: @\n...\nc\n",
            "````md\n```\na\n```\n@\n````\n",
            "~~~\n@",
            "```\nx\n```\nSee `a @ b` now.\n",
            "a\n\n    b\n    @\nd\n",
            "- a\n\n      @\n",
            "> a\n>\n>     @\n",
            "# T\n    @\n",
            "# a @\n",
            "a\nb @\n===\n",
            "$$\n@\n$$\n",
            "$$ a @ $$\n",
            "\\[\n@\n\\]\n",
            "<pre>\na\n\n    b\n\n@\n</pre>\n",
            "<SCRIPT>const a = '@'</SCRIPT>\n",
            "<style>\n@\n</style>\n",
            "[y]: a@b\n",
            "[a](b(c)@d)\n",
            "[a @][b]\n",
        ] {
            assert!(holds(&markdown_values(text, false), text), "{text}");
        }
        for text in ["export const a = {\n  b: '@'\n}\n", "a {b('@')} c\n"] {
            assert!(holds(&markdown_values(text, true), text), "{text}");
        }
    }

    #[test]
    fn sentences_in_markdown_are_prose() {
        for text in [
            "a @ b\n",
            "- a\n  @ b\n",
            "a\n    @\n",
            "> a @ b\n",
            "a `b` @ `c`\n",
            "[a @ b](c)\n",
            "- [ ] a @ b\n",
            "$$\na\n$$\n@\n",
            "<pre>a</pre>\n\nb @\n",
            "[^1]: a @ b\n",
            "# T\n@\n",
        ] {
            assert!(!holds(&markdown_values(text, false), text), "{text}");
        }
        let text = "import a from 'b'\n\nc @ d\n";
        assert!(!holds(&markdown_values(text, true), text), "{text}");
    }

    #[test]
    fn only_plain_paragraphs_are_prose_in_other_text() {
        for text in [
            "a::\n\n  b\n\n  @\nd\n",
            "a::\n\n> @\n",
            ".. code-block:: py\n\n   @\n",
            "----\na\n\n@\n----\n",
            "```\na\n\n@\n```\n",
            ">>> f(\"@\")\n5\n",
            ">>> f(1)\n@\n",
            "+---+\n| @ |\n+---+\n",
            "===  ===\n@    b\n===  ===\n",
            "a@b\n===\n",
            "See `a @ b`_.\n",
            " $ echo @\n",
            "[source,sh]\necho @\n",
            "Name    @\n",
            "https://a@b\n",
        ] {
            assert!(holds(&text_values(text), text), "{text}");
        }
        for text in ["a @ b.\n", "* a\n  b @\n", "a.  B @ c\n", "----\n\na @\n"] {
            assert!(!holds(&text_values(text), text), "{text}");
        }
    }

    #[test]
    fn a_text_without_the_bytes_of_a_mark_holds_no_mark_code_or_link() {
        for mark in NO_PROSE.iter().chain(&["](", "<", "://", "["]) {
            for before in ["", "a", &"a\n".repeat(1024)] {
                assert!(Marks::of(&format!("{before}{mark}")).may_be_there, "{mark}");
            }
        }
        let every: String = ('\0'..='\u{7f}')
            .filter(|c| !"\t$:<>[\\]`{|}".contains(*c))
            .collect();
        assert!(!Marks::of(&every).may_be_there);
        assert_eq!(code_spans(&every, 0), []);
        assert_eq!(inline_values(&every, 0).count(), 0);
    }
}
