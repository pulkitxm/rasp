use crate::count::Count;
use std::borrow::Cow;

use rustc_literal_escaper::unescape_str;

use crate::syntax::lexer::{DocStyle, LiteralKind, TokenKind};
use crate::verify::tokens;

#[derive(Clone, Copy)]
pub(crate) struct Reading {
    pub(crate) attributes: bool,
    pub(crate) prose: bool,
    pub(crate) code: bool,
}

pub(crate) fn doc_style(kind: TokenKind) -> Option<DocStyle> {
    match kind {
        TokenKind::LineComment { doc_style } | TokenKind::BlockComment { doc_style, .. } => {
            doc_style
        }
        _ => None,
    }
}

const SPACES: &str = "                                                                ";

pub(crate) fn doc_line_parts(comment: &str) -> impl Iterator<Item = &str> {
    doc_lines(comment).into_iter().flat_map(|line| {
        let indent = columns(line);
        std::iter::repeat_n(SPACES, indent >> 6).chain([
            SPACES.get(..indent & 63).unwrap_or_default(),
            line.trim_start_matches([' ', '\t']),
        ])
    })
}

fn doc_lines(comment: &str) -> Vec<&str> {
    let text = comment.get(3..).unwrap_or_default();
    if comment.starts_with("//") {
        return vec![trim_line(text)];
    }
    let mut lines: Vec<&str> = text.strip_suffix("*/").unwrap_or(text).lines().collect();
    let below = lines.get_mut(1..).unwrap_or_default();
    if below
        .iter()
        .all(|line| line.trim().is_empty() || line.trim_start().starts_with('*'))
    {
        for line in below {
            let text = line.trim_start();
            *line = text.strip_prefix('*').unwrap_or(text);
        }
    } else {
        let shared = shared_indent(below.iter().copied());
        for line in below {
            *line = line.get(shared..).unwrap_or_default();
        }
    }
    for line in &mut lines {
        *line = trim_line(line);
    }
    if lines.len() > 1 && lines.last().is_some_and(|line| line.is_empty()) {
        _ = lines.pop();
    }
    if lines.len() > 1 && lines.first().is_some_and(|line| line.is_empty()) {
        _ = lines.remove(0);
    }
    lines
}

fn expanded(line: &str) -> String {
    let indent = columns(line);
    format!("{:indent$}{}", "", line.trim_start_matches([' ', '\t']))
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
    text: String,
    trivia: String,
}

impl Run {
    fn finish(self, reading: Reading, out: &mut String) {
        let text = if reading.prose {
            canonical_markdown(&self.text, reading.code)
        } else {
            self.text
        };
        let mut hashes = "#".to_owned();
        while text.contains(&format!("\"{hashes}")) {
            hashes.push('#');
        }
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
            &text,
            "\"",
            &hashes,
            "]",
            &self.trivia,
        ]);
    }
}

pub(crate) fn canonical_docs(text: &str, reading: Reading) -> String {
    let tokens: Vec<(TokenKind, &str)> = tokens(text).collect();
    let mut out = String::with_capacity(text.len());
    let mut run: Option<Run> = None;
    let mut rest = tokens.as_slice();
    while let [(kind, token), tail @ ..] = rest {
        let found = doc_style(*kind).map_or_else(
            || {
                reading
                    .attributes
                    .then(|| doc_attribute(rest))
                    .flatten()
                    .map(|(style, value, after)| (style, Cow::Owned(value), after))
            },
            |style| {
                Some((
                    style,
                    Cow::Owned(
                        doc_lines(token)
                            .into_iter()
                            .map(expanded)
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                    tail,
                ))
            },
        );
        if let Some((style, value, after)) = found {
            match &mut run {
                Some(run) if run.style == style => {
                    run.text.push('\n');
                    run.text.push_str(&value);
                }
                _ => {
                    if let Some(run) = run.replace(Run {
                        style,
                        text: value.into_owned(),
                        trivia: String::new(),
                    }) {
                        run.finish(reading, &mut out);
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
            run.finish(reading, &mut out);
        }
        out.push_str(token);
    }
    if let Some(run) = run {
        run.finish(reading, &mut out);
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
struct Markdown {
    lines: Vec<String>,
    in_paragraph: bool,
    in_quote: bool,
    list: Option<usize>,
    content: usize,
}

impl Markdown {
    fn start(&mut self, indent: usize, text: &str) {
        let words: Vec<&str> = text.split_whitespace().collect();
        self.lines
            .push(format!("{:indent$}{}", "", words.join(" ")));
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
            if self
                .lines
                .last()
                .is_none_or(|line| !line.is_empty() && !starts_heading(line))
            {
                self.lines.push(String::new());
            }
            self.in_paragraph = false;
            self.in_quote = false;
            return;
        }
        if indent == 0 && !self.in_paragraph && !starts_item(text, false) {
            self.list = None;
        }
        if !self.in_paragraph {
            self.content = self.content.min(indent);
            if indent >= self.content.plus(4) {
                let base = self.list.unwrap_or_default();
                self.lines
                    .push(format!("{:1$}{text}", "", indent.saturating_sub(base)));
                return;
            }
        }
        let quoted = text.strip_prefix('>').map(str::trim);
        if let Some(quoted) = quoted.filter(|quoted| {
            self.in_paragraph && self.in_quote && !quoted.is_empty() && !starts_block(quoted, true)
        }) {
            self.append(quoted);
        } else if starts_item(text, self.in_paragraph && self.list.is_none()) {
            let base = *self.list.get_or_insert(indent);
            self.start(indent.saturating_sub(base), text);
            self.in_paragraph = true;
            self.content = indent.plus(item_width(text));
        } else if self.in_paragraph && !starts_block(text, true) {
            self.append(text);
        } else {
            let base = self.list.unwrap_or(indent);
            self.start(indent.saturating_sub(base), text);
            self.in_paragraph = !starts_heading(text) && quoted != Some("");
            self.in_quote = quoted.is_some();
        }
        if line.ends_with("  ") {
            self.lines.push("\\".to_owned());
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

fn starts_block(text: &str, interrupts: bool) -> bool {
    text.starts_with(['>', '|'])
        || interrupts && underlines(text)
        || starts_heading(text)
        || starts_html(text, interrupts)
        || !interrupts && text.starts_with('[') && text.contains("]:")
        || ["---", "***", "===", "___"]
            .iter()
            .any(|rule| text.starts_with(rule))
}

fn starts_heading(text: &str) -> bool {
    let after = text.trim_start_matches('#');
    after.len() < text.len() && (after.is_empty() || after.starts_with([' ', '\t']))
}

fn starts_html(text: &str, interrupts: bool) -> bool {
    let Some(tag) = text.strip_prefix('<') else {
        return false;
    };
    let name = tag
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or_default();
    !interrupts && !tag.starts_with('/')
        || tag.starts_with("!--")
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "blockquote"
                | "center"
                | "details"
                | "div"
                | "dl"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "hr"
                | "ol"
                | "p"
                | "pre"
                | "script"
                | "section"
                | "style"
                | "summary"
                | "table"
                | "ul"
        )
}

fn raw_end(line: &str) -> Option<&'static str> {
    let line = line.trim_start().to_ascii_lowercase();
    [
        ("<pre", "</pre>"),
        ("<script", "</script>"),
        ("<style", "</style>"),
        ("<textarea", "</textarea>"),
    ]
    .iter()
    .find(|(start, end)| line.starts_with(start) && !line.contains(end))
    .map(|(_, end)| *end)
}

fn fence_of(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = line.trim_start_matches(mark);
    let (fence, info) = line.split_at_checked(line.len().checked_sub(rest.len())?)?;
    (fence.len() >= 3).then_some((fence, info.trim()))
}

struct Fence<'a> {
    mark: &'a str,
    indent: usize,
    is_rust: bool,
    code: Vec<&'a str>,
}

fn canonical_markdown(text: &str, reads_code: bool) -> String {
    let shared = shared_indent(text.lines());
    let mut markdown = Markdown::default();
    let mut open: Option<Fence<'_>> = None;
    let mut raw: Option<&str> = None;
    for line in text.lines() {
        let line = line.get(shared..).unwrap_or_default();
        if let Some(end) = raw {
            markdown.lines.push(line.trim_end().to_owned());
            if line.to_ascii_lowercase().contains(end) {
                raw = None;
            }
            continue;
        }
        let fence = fence_of(line);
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
                let inside = indent_of(line).min(block.indent);
                block
                    .code
                    .push(line.get(inside..).unwrap_or_default().trim_end());
            }
        } else if let Some((mark, info)) = fence {
            markdown.lines.push(line.trim().to_owned());
            markdown.in_paragraph = false;
            open = Some(Fence {
                mark,
                indent: indent_of(line),
                is_rust: is_rust(info),
                code: Vec::new(),
            });
        } else if let Some(end) = raw_end(line) {
            markdown.lines.push(line.trim_end().to_owned());
            markdown.in_paragraph = false;
            raw = Some(end);
        } else {
            markdown.line(line);
        }
    }
    if let Some(block) = open {
        push_code(&mut markdown.lines, &block.code, false);
    }
    markdown.lines.join("\n")
}

fn is_rust(info: &str) -> bool {
    info.split(',').all(|part| {
        matches!(
            part.trim(),
            "" | "rust" | "should_panic" | "no_run" | "edition2015" | "edition2018" | "edition2021"
        )
    })
}

fn push_code(lines: &mut Vec<String>, code: &[&str], reads_code: bool) {
    let digest = reads_code
        .then(|| {
            let visible: Vec<Cow<'_, str>> = code
                .iter()
                .map(|line| match line.trim() {
                    hidden if hidden == "#" || hidden.starts_with("# ") => {
                        Cow::Owned(format!("//{hidden}"))
                    }
                    _ => Cow::Borrowed(*line),
                })
                .collect();
            crate::verify::digest(&visible.join("\n"))
        })
        .flatten();
    match digest {
        Some(digest) => lines.push(digest),
        None => lines.extend(code.iter().map(|line| (*line).to_owned())),
    }
}
