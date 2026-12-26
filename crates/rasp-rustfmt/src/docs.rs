/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::borrow::Cow;

use rustc_literal_escaper::unescape_str;

use crate::syntax::lexer::{DocStyle, LiteralKind, TokenKind};
use crate::verify::tokens;

pub(crate) fn doc_style(kind: TokenKind) -> Option<DocStyle> {
    match kind {
        TokenKind::LineComment { doc_style } | TokenKind::BlockComment { doc_style, .. } => {
            doc_style
        }
        _ => None,
    }
}

const SPACES: &str = "                                                                ";

pub(crate) fn without_blank_edges<'t, 'a>(lines: &'t [&'a str]) -> (bool, &'t [&'a str], bool) {
    let is_text = |line: &&str| !line.is_empty();
    let first = lines.iter().position(is_text);
    let last = lines.iter().rposition(is_text);
    match first.zip(last) {
        Some((first, last)) => (
            first > 0,
            lines.get(first..=last).unwrap_or_default(),
            last.plus(1) < lines.len(),
        ),
        None => (false, lines.get(..1).unwrap_or_default(), false),
    }
}

pub(crate) fn spaces(count: usize) -> &'static str {
    SPACES.get(..count).unwrap_or(SPACES)
}

pub(crate) fn doc_line_parts<'a>(
    lines: &[&'a str],
    shared: usize,
) -> impl Iterator<Item = &'a str> {
    let lines: Vec<&str> = lines
        .iter()
        .map(|line| line.get(shared..).unwrap_or_default())
        .collect();
    let kept = lines_that_keep_tabs(&lines);
    lines.into_iter().zip(kept).flat_map(|(line, is_kept)| {
        let (indent, text) = line.split_at_checked(indent_of(line)).unwrap_or((line, ""));
        let keeps_tabs = is_kept && indent.contains('\t');
        let width = if keeps_tabs { 0 } else { columns(line) };
        std::iter::repeat_n(SPACES, width >> 6).chain([
            if keeps_tabs {
                indent
            } else {
                SPACES.get(..width & 63).unwrap_or_default()
            },
            text,
        ])
    })
}

fn lines_that_keep_tabs(lines: &[&str]) -> Vec<bool> {
    let mut kept = vec![false; lines.len()];
    if !lines.iter().any(|line| line.contains('\t')) {
        return kept;
    }
    let mut fence: Option<(&str, bool)> = None;
    let mut is_text_above = false;
    let mut code: Vec<usize> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let found = fence_of(line);
        if let Some((open, _)) = fence {
            if found.is_some_and(|(mark, info)| mark.starts_with(open) && info.is_empty()) {
                keep_tabs_in_strings(lines, &std::mem::take(&mut code), &mut kept);
                fence = None;
            } else if fence.is_some_and(|(_, is_rust)| is_rust) {
                code.push(index);
            } else if let Some(kept) = kept.get_mut(index) {
                *kept = true;
            }
            continue;
        }
        let is_blank = line.trim().is_empty();
        if !is_text_above && (is_blank || columns(line) >= 4) {
            code.push(index);
            continue;
        }
        keep_tabs_in_strings(lines, &std::mem::take(&mut code), &mut kept);
        fence = found.map(|(mark, info)| (mark, may_be_rust(info)));
        is_text_above = !is_blank && fence.is_none();
    }
    keep_tabs_in_strings(lines, &code, &mut kept);
    kept
}

fn keep_tabs_in_strings(lines: &[&str], code: &[usize], kept: &mut [bool]) {
    let text: Vec<&str> = code
        .iter()
        .filter_map(|index| lines.get(*index).copied())
        .collect();
    let mut line = 0_usize;
    for (kind, token) in tokens(&text.join("\n")) {
        let end = line.plus(token.matches('\n').count());
        if matches!(kind, TokenKind::Literal { .. }) {
            for index in code.get(line.plus(1)..=end).unwrap_or_default() {
                if let Some(kept) = kept.get_mut(*index) {
                    *kept = true;
                }
            }
        }
        line = end;
    }
}

fn after_columns(line: &str, width: usize) -> Cow<'_, str> {
    if width == 0 {
        return Cow::Borrowed(line);
    }
    let mut column = 0;
    for (index, byte) in line.bytes().enumerate() {
        let next = match byte {
            b' ' => column.plus(1),
            b'\t' => (column | 3).plus(1),
            _ => return Cow::Borrowed(line.get(index..).unwrap_or_default()),
        };
        if next >= width {
            let rest = line.get(index.plus(1)..).unwrap_or_default();
            return if next == width {
                Cow::Borrowed(rest)
            } else {
                Cow::Owned(" ".repeat(next.minus(width)) + rest)
            };
        }
        column = next;
    }
    Cow::Borrowed("")
}

pub(crate) fn doc_lines(comment: &str) -> (Vec<&str>, usize) {
    let text = comment.get(3..).unwrap_or_default();
    let text = text
        .strip_suffix("*/")
        .filter(|_| comment.starts_with("/*"))
        .unwrap_or(text);
    if !text.contains('\n') {
        return (vec![trim_line(text)], 0);
    }
    let mut lines: Vec<&str> = text.lines().collect();
    let written = lines.len();
    if written > 1 {
        let is_stars = |line: &&str| line.bytes().all(|byte| byte == b'*');
        if lines.first().is_some_and(is_stars) {
            _ = lines.remove(0);
        }
        if lines
            .last()
            .is_some_and(|line| !line.is_empty() && is_stars(line))
        {
            _ = lines.pop();
        }
    }
    let is_text = |line: &&str| !line.trim_start().starts_with('*');
    let skipped = usize::from(lines.first().is_some_and(is_text));
    let below = lines.get(skipped..).unwrap_or_default();
    let indent = indent_of_stars(below);
    for line in &mut lines {
        if let Some(rest) = indent.and_then(|indent| line.strip_prefix(indent)) {
            *line = rest
                .strip_prefix('*')
                .filter(|text| text.is_empty() || text.starts_with([' ', '*']))
                .unwrap_or(rest);
        }
    }
    let is_changed = lines.len() < written || indent.is_some();
    if is_changed && lines.len() > 1 && lines.last().is_some_and(|line| line.is_empty()) {
        _ = lines.pop();
    }
    let shared = shared_indent(lines.iter().copied());
    if let Some((first, below)) = lines.split_first_mut()
        && indent.is_some()
        && indent_of(first) == shared
        && !first.is_empty()
        && is_one_space_deeper(below, shared)
    {
        for line in below {
            *line = line.get(1..).unwrap_or_default();
        }
    }
    for line in &mut lines {
        *line = trim_line(line);
    }
    (lines, shared)
}

fn indent_of_stars<'a>(lines: &[&'a str]) -> Option<&'a str> {
    let is_blank = |line: &&str| line.trim().is_empty();
    let first = lines.iter().position(|line| !is_blank(line))?;
    let last = lines.iter().rposition(|line| !is_blank(line))?;
    let lines = lines.get(first..=last)?;
    let indent = lines
        .first()
        .map(|line| line.split_at_checked(indent_of(line)))??
        .0;
    lines
        .iter()
        .all(|line| {
            let rest = line.get(indent.len()..).unwrap_or_default();
            indent_of(line) == indent.len() && rest.starts_with('*')
                || rest.len() == 1 && is_blank(line)
        })
        .then_some(indent)
}

fn is_one_space_deeper(lines: &[&str], shared: usize) -> bool {
    let mut in_code = false;
    lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .all(|line| {
            let line = line.get(shared..).unwrap_or_default();
            let is_fence = fence_of(line).is_some();
            let is_shifted = line.starts_with(' ') && (in_code || indent_of(line) == 1);
            in_code ^= is_fence;
            is_shifted
        })
}

fn expanded(line: &str) -> String {
    let indent = columns(line);
    " ".repeat(indent) + line.trim_start_matches([' ', '\t'])
}

fn trim_line(line: &str) -> &str {
    let line = line.trim_end_matches('\r');
    if line.ends_with("  ") && !line.trim().is_empty() {
        line
    } else {
        line.trim_end()
    }
}

fn shared_indent<'a>(lines: impl Iterator<Item = &'a str>) -> usize {
    lines
        .filter(|line| !line.trim().is_empty())
        .map(indent_of)
        .min()
        .unwrap_or_default()
}

fn indent_of(line: &str) -> usize {
    line.bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count()
}

struct Run {
    style: DocStyle,
    parts: Vec<(bool, String)>,
    trivia: String,
}

impl Run {
    fn new(style: DocStyle, is_attribute: bool, text: String) -> Self {
        Self {
            style,
            parts: vec![(is_attribute, text)],
            trivia: String::new(),
        }
    }

    fn text(&self) -> String {
        let is_mixed = self
            .parts
            .iter()
            .any(|(is_attribute, _)| Some(is_attribute) != self.parts.first().map(|part| &part.0));
        let lines = self.parts.iter().flat_map(|(is_attribute, text)| {
            text.split('\n').map(move |line| {
                let is_shifted = is_mixed && *is_attribute && !line.is_empty();
                format!("{}{line}", if is_shifted { " " } else { "" })
            })
        });
        lines.collect::<Vec<_>>().join("\n")
    }

    fn finish(self, reads_code: bool, out: &mut String) {
        let written = self.text();
        let text = canonical_markdown(&written, reads_code);
        let text = text.trim_matches('\n');
        let is_blank = text.is_empty();
        let above = if !is_blank && written.starts_with('\n') {
            "\n"
        } else {
            ""
        };
        let below = if !is_blank && written.ends_with('\n') {
            "\n\n"
        } else {
            ""
        };
        let longest = text
            .split('"')
            .skip(1)
            .map(|rest| {
                rest.len()
                    .saturating_sub(rest.trim_start_matches('#').len())
            })
            .max()
            .unwrap_or_default();
        let hashes = "#".repeat(longest.plus(1));
        let bang = if self.style == DocStyle::Inner {
            "!"
        } else {
            ""
        };
        out.extend([
            "#",
            bang,
            "[doc = r",
            &hashes,
            "\"",
            above,
            text,
            below,
            "\"",
            &hashes,
            "]",
            &self.trivia,
        ]);
    }
}

pub(crate) fn canonical_docs(text: &str, reads_code: bool) -> String {
    let tokens: Vec<(TokenKind, &str)> = tokens(text).collect();
    let mut out = String::with_capacity(text.len());
    let mut run: Option<Run> = None;
    let mut rest = tokens.as_slice();
    while let [(kind, token), tail @ ..] = rest {
        let found = doc_style(*kind).map_or_else(
            || doc_attribute(rest).map(|(style, value, after)| (style, value, after, true)),
            |style| Some((style, doc_lines(token).0.join("\n"), tail, false)),
        );
        if let Some((style, value, after, is_attribute)) = found {
            match &mut run {
                Some(run) if run.style == style => {
                    run.parts.push((is_attribute, value));
                }
                _ => {
                    if let Some(run) = run.replace(Run::new(style, is_attribute, value)) {
                        run.finish(reads_code, &mut out);
                    }
                }
            }
            rest = after;
            continue;
        }
        rest = tail;
        if let Some(run) = &mut run
            && matches!(
                kind,
                TokenKind::Whitespace
                    | TokenKind::LineComment { .. }
                    | TokenKind::BlockComment { .. }
            )
        {
            run.trivia.push_str(token);
            continue;
        }
        if let Some(run) = run.take() {
            run.finish(reads_code, &mut out);
        }
        out.push_str(token);
    }
    if let Some(run) = run {
        run.finish(reads_code, &mut out);
    }
    out
}

type Tokens<'t, 'a> = &'t [(TokenKind, &'a str)];

fn doc_attribute<'t, 'a>(tokens: Tokens<'t, 'a>) -> Option<(DocStyle, String, Tokens<'t, 'a>)> {
    fn next<'a>(rest: &mut Tokens<'_, 'a>) -> Option<(TokenKind, &'a str)> {
        while let [first, tail @ ..] = *rest {
            *rest = tail;
            if first.0 != TokenKind::Whitespace {
                return Some(*first);
            }
        }
        None
    }
    let mut rest = tokens;
    if next(&mut rest)?.1 != "#" {
        return None;
    }
    let mut token = next(&mut rest)?.1;
    let style = if token == "!" {
        token = next(&mut rest)?.1;
        DocStyle::Inner
    } else {
        DocStyle::Outer
    };
    if token != "[" || next(&mut rest)?.1 != "doc" || next(&mut rest)?.1 != "=" {
        return None;
    }
    let (kind, literal) = next(&mut rest)?;
    let value = match kind {
        TokenKind::Literal {
            kind: LiteralKind::Str { .. },
            ..
        } => unescaped(literal.strip_prefix('"')?.strip_suffix('"')?)?,
        TokenKind::Literal {
            kind: LiteralKind::RawStr { .. },
            ..
        } => {
            let inner = literal.strip_prefix('r')?.trim_matches('#');
            inner.strip_prefix('"')?.strip_suffix('"')?.to_owned()
        }
        _ => return None,
    };
    let lines: Vec<&str> = value.lines().map(trim_line).collect();
    (next(&mut rest)?.1 == "]").then(|| (style, lines.join("\n"), rest))
}

fn unescaped(text: &str) -> Option<String> {
    let mut value = String::with_capacity(text.len());
    let mut is_valid = true;
    unescape_str(text, |_, found| match found {
        Ok(found) => value.push(found),
        Err(error) => is_valid &= !error.is_fatal(),
    });
    is_valid.then_some(value)
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the blocks of Markdown nest in every combination"
)]
struct Markdown {
    lines: Vec<String>,
    in_paragraph: bool,
    quotes: usize,
    outer_quotes: usize,
    list: Option<usize>,
    content: usize,
    is_empty_item: bool,
    in_table: bool,
    in_html: bool,
    in_nested_html: bool,
    is_html_above: bool,
    raw_tag: Option<&'static str>,
    raw_text: Option<&'static str>,
}

impl Markdown {
    fn drop_last_break(&mut self) {
        _ = self.lines.pop_if(|line| line.trim_end() == "\\");
    }

    fn ends_list(&self, indent: usize) -> bool {
        !self.in_paragraph && self.list.is_some_and(|base| indent <= base)
    }

    fn drop_blank_before_fence(&mut self) {
        if self.list.is_none()
            && let [.., above, blank] = self.lines.as_slice()
            && blank.is_empty()
            && !above.starts_with('<')
            && !self.is_html_above
        {
            _ = self.lines.pop();
        }
    }

    fn html(&mut self, line: &str) -> bool {
        let text = line.trim();
        let is_left = self.list.is_some_and(|base| columns(line) <= base);
        if is_left && (!self.in_paragraph && text.starts_with('<') || starts_html(text, true)) {
            self.list = None;
            self.content = 0;
            self.in_nested_html = false;
        }
        let starts = self.list.is_none()
            && !self.in_table
            && columns(line) < 4
            && text
                .trim_start_matches('<')
                .trim_start_matches('/')
                .starts_with(|c: char| c.is_ascii_alphabetic())
            && (starts_html(text, true) || !self.in_paragraph && is_lone_tag(text));
        if text.is_empty() || !(self.in_html || starts) || opens_raw(text, 0).is_some() {
            self.in_html = false;
            self.raw_tag = None;
            return false;
        }
        let raw = self
            .raw_tag
            .map(|end| (0, end))
            .or_else(|| last_raw_tag(text));
        if let Some((at, end)) = raw {
            let close = text.get(at..).unwrap_or_default().find('>');
            let (tag, rest) = close
                .and_then(|close| text.split_at_checked(at.plus(close).plus(1)))
                .unwrap_or((text, ""));
            if self.in_html {
                self.append(tag);
            } else {
                self.start(0, tag);
            }
            self.is_html_above = true;
            if !rest.is_empty() {
                self.lines.push(rest.to_owned());
            }
            self.raw_tag = close.is_none().then_some(end);
            self.raw_text = close
                .is_some()
                .then_some(end)
                .filter(|end| !rest.to_ascii_lowercase().contains(end));
            self.in_html = self.raw_text.is_none();
            self.in_paragraph = false;
            return true;
        }
        if self.in_html {
            self.append(text);
        } else {
            self.start(0, text);
        }
        self.in_html = true;
        self.is_html_above = true;
        self.in_paragraph = false;
        true
    }

    fn start(&mut self, indent: usize, text: &str) {
        self.drop_last_break();
        let words: Vec<&str> = text.split_whitespace().collect();
        self.lines.push(" ".repeat(indent) + &words.join(" "));
    }

    fn append(&mut self, text: &str) {
        if let Some(last) = self.lines.last_mut() {
            for word in text.split_whitespace() {
                last.push(' ');
                last.push_str(word);
            }
        }
    }

    fn line(&mut self, line: &str) {
        let text = line.trim();
        let indent = columns(line);
        if text.is_empty() {
            self.drop_last_break();
            if self
                .lines
                .last()
                .is_none_or(|line| !line.is_empty() && !starts_heading(line))
            {
                self.lines.push(String::new());
            }
            self.in_paragraph = false;
            self.quotes = 0;
            self.outer_quotes = 0;
            self.in_nested_html = false;
            if std::mem::take(&mut self.is_empty_item) {
                self.content = 0;
            }
            self.in_table = false;
            return;
        }
        self.is_html_above = false;
        self.in_nested_html &= self.list.is_none() || indent >= self.content;
        if self.ends_list(indent) && !starts_item(text, false) {
            self.list = None;
            self.content = 0;
        }
        if !self.in_paragraph {
            self.content = self.content.min(indent);
            if indent >= self.content.plus(4) {
                let base = self.list.unwrap_or_default();
                self.lines
                    .push(" ".repeat(indent.saturating_sub(base)) + text);
                return;
            }
        }
        let Contents {
            text: content,
            quotes,
            outer_quotes,
            width,
        } = contents(text);
        let quoted = text
            .starts_with('>')
            .then(|| text.trim_start_matches([' ', '\t', '>']))
            .filter(|_| quotes <= self.outer_quotes);
        let is_in_item = self.list.is_none() || indent >= self.content;
        let is_inside = is_in_item && outer_quotes >= self.quotes;
        if self.in_nested_html && is_inside && !content.is_empty() {
            self.lines.push(" ".repeat(indent) + text);
            return;
        }
        self.in_nested_html = false;
        let is_fresh = !self.in_paragraph || width > 0 || quotes > self.quotes;
        let is_html = starts_html(content, true) || is_fresh && is_lone_tag(content);
        let ends_paragraph =
            content.is_empty() || starts_heading(content) || is_html || is_rule(content);
        if self.in_paragraph && !self.in_table && indent >= self.content.plus(4) {
            self.append(text);
        } else if let Some(quoted) = quoted.filter(|quoted| {
            self.in_paragraph
                && is_in_item
                && !self.in_table
                && !quoted.is_empty()
                && !starts_item(quoted, false)
                && !starts_block(quoted, true)
        }) {
            self.append(quoted);
        } else if !is_rule(text) && starts_item(text, self.in_paragraph && is_inside) {
            let base = *self.list.get_or_insert(indent);
            self.start(indent.saturating_sub(base), text);
            self.in_paragraph = !ends_paragraph;
            self.in_nested_html = is_html;
            self.is_empty_item = content.is_empty();
            self.quotes = quotes;
            self.outer_quotes = outer_quotes;
            self.content = indent.plus(width);
        } else if self.in_paragraph
            && !self.in_table
            && (!starts_block(text, true) || !is_inside && underlines(text) && !is_rule(text))
        {
            self.append(text);
        } else {
            if !is_in_item && self.list.is_some_and(|base| indent <= base) {
                self.list = None;
                self.content = 0;
            }
            self.in_nested_html = is_html;
            let base = self.list.unwrap_or(indent);
            self.start(indent.saturating_sub(base), text);
            self.is_empty_item = false;
            self.in_paragraph = !(ends_paragraph || self.in_paragraph && underlines(text));
            self.quotes = quotes;
            self.outer_quotes = outer_quotes;
        }
        if line.ends_with("  ") || text.ends_with('\\') {
            let is_literal = text.ends_with('\\') && line.ends_with(' ');
            let mark = if is_literal { "\\ " } else { "\\" };
            self.lines.push(mark.to_owned());
        }
    }
}

fn columns(line: &str) -> usize {
    line.bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .fold(0, |column, byte| {
            if byte == b'\t' {
                (column | 3).plus(1)
            } else {
                column.plus(1)
            }
        })
}

fn starts_item(text: &str, interrupts: bool) -> bool {
    let after = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let mark = if after.len() < text.len() {
        after
            .strip_prefix(['.', ')'])
            .filter(|_| !interrupts || text.starts_with("1.") || text.starts_with("1)"))
    } else {
        text.strip_prefix(['-', '*', '+'])
    };
    mark.is_some_and(|rest| rest.is_empty() && !interrupts || rest.starts_with([' ', '\t']))
}

fn item_width(text: &str) -> usize {
    let after = text.trim_start_matches(|c: char| !c.is_whitespace());
    let spaces = indent_of(after);
    let mark = text.len().saturating_sub(after.len());
    mark.plus(if spaces > 4 { 1 } else { spaces.max(1) })
}

fn underlines(text: &str) -> bool {
    ["=", "-"]
        .iter()
        .any(|mark| text.trim_start_matches(mark).is_empty())
}

fn is_rule(text: &str) -> bool {
    ['-', '*', '_'].iter().any(|mark| {
        text.matches(*mark).count() >= 3
            && text.chars().all(|c| c == *mark || matches!(c, ' ' | '\t'))
    })
}

fn starts_block(text: &str, interrupts: bool) -> bool {
    text.starts_with('>')
        || interrupts && underlines(text)
        || starts_heading(text)
        || starts_html(text, interrupts)
        || text.starts_with(if interrupts { "[^" } else { "[" })
            && text
                .split_once(']')
                .is_some_and(|(_, rest)| rest.starts_with(':'))
        || is_rule(text)
}

fn starts_heading(text: &str) -> bool {
    let after = text.trim_start_matches('#');
    after.len() < text.len() && (after.is_empty() || after.starts_with([' ', '\t']))
}

const HTML_BLOCKS: [&str; 66] = [
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "pre",
    "script",
    "search",
    "section",
    "style",
    "summary",
    "table",
    "tbody",
    "td",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

fn starts_html(text: &str, interrupts: bool) -> bool {
    let Some(tag) = text.strip_prefix('<') else {
        return false;
    };
    let name = tag
        .trim_start_matches('/')
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is_raw_end =
        tag.starts_with('/') && ["pre", "script", "style", "textarea"].contains(&name.as_str());
    !interrupts
        || tag.starts_with(['!', '?'])
        || !is_raw_end && HTML_BLOCKS.contains(&name.as_str())
}

fn is_lone_tag(text: &str) -> bool {
    text.strip_prefix('<')
        .and_then(|tag| tag.strip_suffix('>'))
        .is_some_and(|tag| {
            let is_name = |c: char| c.is_ascii_alphanumeric() || c == '-';
            let tag = tag.trim_end_matches('/');
            let (name, attributes) = tag.split_once([' ', '\t']).unwrap_or((tag, ""));
            let name = name.strip_prefix('/').unwrap_or(name);
            name.starts_with(|c: char| c.is_ascii_alphabetic())
                && name.chars().all(is_name)
                && !tag.contains(['<', '>'])
                && are_attributes(attributes)
        })
}

fn are_attributes(text: &str) -> bool {
    let is_first = |c: char| c.is_ascii_alphabetic() || matches!(c, '_' | ':');
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        if !rest.starts_with(is_first) {
            return false;
        }
        rest = rest
            .trim_start_matches(|c| is_first(c) || c.is_ascii_digit() || matches!(c, '.' | '-'))
            .trim_start();
        let Some(value) = rest.strip_prefix('=').map(str::trim_start) else {
            continue;
        };
        rest = if let Some(mark) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            let Some((_, after)) = value.get(1..).and_then(|value| value.split_once(mark)) else {
                return false;
            };
            after
        } else {
            value.trim_start_matches(|c: char| {
                !c.is_whitespace() && !matches!(c, '"' | '\'' | '=' | '`')
            })
        }
        .trim_start();
    }
    true
}

fn cells(row: &str) -> Vec<&str> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let row = row.strip_suffix('|').unwrap_or(row);
    let mut is_escaped = false;
    row.split(|c| {
        let is_bar = c == '|' && !is_escaped;
        is_escaped = c == '\\' && !is_escaped;
        is_bar
    })
    .collect()
}

fn separates_table(head: &str, line: &str) -> bool {
    let row = line.trim_start_matches([' ', '\t', '>']);
    if !row.contains('|') || starts_item(row, false) {
        return false;
    }
    let cells_below = cells(row);
    let is_line = |cell: &&str| {
        let cell = cell.trim();
        let dashes = cell.strip_prefix(':').unwrap_or(cell);
        let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
        !dashes.is_empty() && dashes.bytes().all(|byte| byte == b'-')
    };
    let head = head.trim_end();
    let found = contents(head);
    cells_below.iter().all(is_line)
        && cells(found.text).len() == cells_below.len()
        && (found.width == 0 || columns(line) >= columns(head).plus(found.width))
}

fn inner(line: &str) -> &str {
    contents(line).text
}

struct Contents<'a> {
    text: &'a str,
    quotes: usize,
    outer_quotes: usize,
    width: usize,
}

fn contents(line: &str) -> Contents<'_> {
    let line = line.trim_start();
    let mut text = line;
    let mut quotes = 0_usize;
    let mut outer_quotes = None;
    let mut width = 0;
    loop {
        if starts_item(text, false) && !is_rule(text) {
            let item = text;
            _ = outer_quotes.get_or_insert(quotes);
            text = text.get(item_width(text)..).unwrap_or_default();
            if quotes == 0 {
                width = if text.is_empty() {
                    width.plus(item_width(item))
                } else {
                    line.len().minus(text.len())
                };
            }
            text = text.trim_start();
        } else if let Some(rest) = text.strip_prefix('>') {
            text = rest.trim_start();
            quotes = quotes.plus(1);
        } else {
            return Contents {
                text,
                quotes,
                outer_quotes: outer_quotes.unwrap_or(quotes),
                width,
            };
        }
    }
}

const RAW_BLOCKS: [(&str, &str); 7] = [
    ("<![cdata[", "]]>"),
    ("<!--", "-->"),
    ("<?", "?>"),
    ("<pre", "</pre>"),
    ("<script", "</script>"),
    ("<style", "</style>"),
    ("<textarea", "</textarea>"),
];

fn starts_raw(line: &str, start: &str) -> bool {
    line.strip_prefix(start).is_some_and(|rest| {
        !start.ends_with(|c: char| c.is_ascii_alphabetic())
            || rest.is_empty()
            || rest.starts_with([' ', '\t', '>'])
    })
}

fn opens_raw(text: &str, at: usize) -> Option<&'static str> {
    let text = text.get(at..)?.to_ascii_lowercase();
    RAW_BLOCKS
        .iter()
        .filter(|(start, _)| start.ends_with(|c: char| c.is_ascii_alphabetic()))
        .find(|(start, _)| starts_raw(&text, start))
        .map(|(_, end)| *end)
}

fn last_raw_tag(text: &str) -> Option<(usize, &'static str)> {
    text.rmatch_indices('<')
        .find_map(|(at, _)| opens_raw(text, at).map(|end| (at, end)))
}

fn is_raw_line(line: &str) -> bool {
    let line = inner(line).to_ascii_lowercase();
    let is_declaration = line
        .strip_prefix("<!")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic()));
    is_declaration && line.contains('>')
        || RAW_BLOCKS
            .iter()
            .any(|(start, end)| starts_raw(&line, start) && line.contains(end))
}

struct Raw {
    end: &'static str,
    in_html: bool,
    is_nested: bool,
    in_quote: bool,
    list_width: usize,
}

impl Raw {
    fn starting(line: &str) -> Option<Self> {
        let content = inner(line);
        let text = content.to_ascii_lowercase();
        let (_, end) = RAW_BLOCKS
            .iter()
            .find(|(start, end)| starts_raw(&text, start) && !text.contains(end))?;
        let in_quote = line.trim_start().starts_with('>');
        let item = line.trim_start();
        Some(Self {
            end,
            in_html: false,
            is_nested: false,
            in_quote,
            list_width: if starts_item(item, false) {
                indent_of(line).plus(item_width(item))
            } else {
                0
            },
        })
    }

    fn is_left_by(&self, line: &str) -> bool {
        if self.in_quote {
            !line.trim_start().starts_with('>')
        } else {
            !line.trim().is_empty() && indent_of(line) < self.list_width
        }
    }
}

fn fence_of(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = line.trim_start_matches(mark);
    let (fence, info) = line.split_at_checked(line.len().checked_sub(rest.len())?)?;
    (fence.len() >= 3 && !(mark == '`' && info.contains(mark))).then_some((fence, info.trim()))
}

struct Fence<'a> {
    mark: &'a str,
    indent: usize,
    in_quote: bool,
    is_rust: bool,
    code: Vec<Cow<'a, str>>,
}

fn canonical_markdown(text: &str, mut reads_code: bool) -> String {
    let shared = shared_indent(text.lines());
    let exact: Vec<&str> = text
        .lines()
        .map(|line| line.get(shared..).unwrap_or_default())
        .collect();
    let written: Vec<(String, Option<&str>)> = exact
        .iter()
        .zip(lines_that_keep_tabs(&exact))
        .map(|(line, is_kept)| (expanded(line), is_kept.then_some(*line)))
        .collect();
    let mut markdown = Markdown::default();
    let mut open: Option<Fence<'_>> = None;
    let mut raw: Option<Raw> = None;
    let mut lines = written
        .iter()
        .map(|(line, exact)| (line.as_str(), *exact))
        .peekable();
    while let Some((line, exact)) = lines.next() {
        raw = raw.filter(|raw| !raw.is_left_by(line));
        if let Some(found) = &mut raw {
            found.in_html &= !line.trim().is_empty();
            let is_kept = found.is_nested && line.ends_with("  ");
            markdown
                .lines
                .push(line.trim_end().to_owned() + if is_kept { "  " } else { "" });
            if line.to_ascii_lowercase().contains(found.end) {
                markdown.in_html = found.in_html;
                raw = None;
            }
            continue;
        }
        if open.is_none() && markdown.html(line) {
            raw = markdown.raw_text.take().map(|end| Raw {
                end,
                in_html: true,
                is_nested: true,
                in_quote: false,
                list_width: 0,
            });
            continue;
        }
        if let Some(block) = open.take_if(|block| block.in_quote && inner(line).len() == line.len())
        {
            push_code(&mut markdown.lines, &block.code, false);
        }
        let continues = markdown.in_paragraph && markdown.list.is_none() && markdown.quotes == 0;
        let is_nested =
            line.trim_start().starts_with('>') || starts_item(line.trim_start(), continues);
        let fence = fence_of(if is_nested { inner(line) } else { line })
            .filter(|_| open.is_some() || columns(line) < markdown.content.plus(4));
        if let Some(block) = &mut open {
            if fence.is_some_and(|(mark, info)| mark.starts_with(block.mark) && info.is_empty()) {
                push_code(
                    &mut markdown.lines,
                    &block.code,
                    block.is_rust && reads_code,
                );
                markdown.lines.push(line.trim().to_owned());
                open = None;
            } else {
                let code = match after_columns(exact.unwrap_or(line), block.indent) {
                    Cow::Borrowed(code) => Cow::Borrowed(code.trim_end()),
                    Cow::Owned(code) => Cow::Owned(code.trim_end().to_owned()),
                };
                block.code.push(code);
            }
        } else if let Some((mark, info)) = fence {
            markdown.drop_last_break();
            markdown.drop_blank_before_fence();
            markdown.lines.push(line.trim().to_owned());
            markdown.in_paragraph = false;
            open = Some(Fence {
                mark,
                indent: indent_of(line),
                in_quote: line.trim_start().starts_with('>'),
                is_rust: is_rust(info) && !is_nested,
                code: Vec::new(),
            });
        } else if let Some(found) = Raw::starting(line) {
            markdown.lines.push(line.trim_end().to_owned());
            markdown.in_paragraph = false;
            reads_code &= line.starts_with('<');
            raw = Some(found);
        } else if is_raw_line(line) {
            markdown.lines.push(line.trim_end().to_owned());
            markdown.in_paragraph = false;
        } else {
            let row = contents(line);
            markdown.in_table &= row.width == 0
                && row.quotes == markdown.quotes
                && !starts_block(row.text, true)
                && !starts_item(row.text, false);
            markdown.in_table |= lines.peek().is_some_and(|(next, _)| {
                let is_lazy = markdown.in_paragraph
                    && markdown.list.is_some()
                    && row.width == 0
                    && columns(next) < markdown.content;
                !is_lazy && separates_table(line, next)
            });
            markdown.line(line);
        }
    }
    if let Some(block) = open {
        push_code(&mut markdown.lines, &block.code, false);
    }
    markdown.drop_last_break();
    markdown.lines.join("\n")
}

fn may_be_rust(info: &str) -> bool {
    info.split([',', ' ']).all(|part| {
        matches!(
            part,
            "" | "rust" | "should_panic" | "no_run" | "test_harness" | "standalone_crate"
        ) || ["ignore", "compile_fail", "edition", "E0"]
            .iter()
            .any(|start| part.starts_with(start))
    })
}

fn is_rust(info: &str) -> bool {
    info.split(',').all(|part| {
        matches!(
            part.trim(),
            "" | "rust" | "should_panic" | "no_run" | "edition2015" | "edition2018" | "edition2021"
        )
    })
}

fn push_code(lines: &mut Vec<String>, code: &[Cow<'_, str>], reads_code: bool) {
    let digest = reads_code
        .then(|| {
            let visible: Vec<Cow<'_, str>> = code
                .iter()
                .map(|line| match line.trim() {
                    hidden if hidden == "#" || hidden.starts_with("# ") => {
                        Cow::Owned(format!("//{hidden}"))
                    }
                    _ => Cow::Borrowed(line.as_ref()),
                })
                .collect();
            crate::verify::digest(&visible.join("\n"))
        })
        .flatten();
    match digest {
        Some(digest) => lines.push(digest),
        None => lines.extend(code.iter().map(ToString::to_string)),
    }
}
