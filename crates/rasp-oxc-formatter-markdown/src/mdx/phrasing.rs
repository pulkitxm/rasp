use std::borrow::Cow;

use cow_utils::CowUtils;

use crate::options::{MarkdownFormatOptions, ProseWrap};

use super::{
    ast::{Kind, Node, ReferenceKind, WordKind},
    blocks::ignores_next,
    chars::at,
    entity::decode_escaped,
    path::Path,
    preprocess::slice,
    words::{self, is_punctuation},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Line,
    SoftLine,
    HardLine,
    Break,
    Verbatim,
    Literal,
}

pub struct Phrasing<'s> {
    pub source: &'s str,
    pub options: MarkdownFormatOptions,
    pub pieces: Vec<Piece>,
    pub keeps_lines: bool,
    pub failure: Option<&'static str>,
}

const fn is_unicode_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\n' | '\u{c}' | '\r' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

fn word_kind(node: Option<&Node>) -> Option<WordKind> {
    match node?.kind {
        Kind::Word { kind, .. } => Some(kind),
        _ => None,
    }
}

fn word_value(node: Option<&Node>) -> &str {
    match node.map(|node| &node.kind) {
        Some(Kind::Word { value, .. }) => value,
        _ => "",
    }
}

const fn is_cj(kind: Option<WordKind>) -> bool {
    matches!(kind, Some(WordKind::CjLetter | WordKind::CjkPunctuation))
}

const fn korean_beside_cj(previous: Option<WordKind>, next: Option<WordKind>) -> bool {
    matches!(
        (previous, next),
        (Some(WordKind::KLetter), Some(WordKind::CjLetter))
            | (Some(WordKind::CjLetter), Some(WordKind::KLetter))
    )
}

fn newline_is_space(path: &Path<'_>) -> bool {
    let (previous, next) = (path.previous(), path.next());
    let (Some(before), Some(after)) = (word_kind(previous), word_kind(next)) else { return true };
    let spaced = |kind| matches!(kind, WordKind::NonCjk | WordKind::KLetter);
    if (spaced(before) && spaced(after)) || korean_beside_cj(Some(before), Some(after)) {
        return true;
    }
    if before == WordKind::CjkPunctuation
        || after == WordKind::CjkPunctuation
        || (before == WordKind::CjLetter && after == WordKind::CjLetter)
    {
        return false;
    }
    let edge = |c: Option<char>| c.is_some_and(|c| c.is_ascii_punctuation());
    if edge(word_value(next).chars().next()) || edge(word_value(previous).chars().next_back()) {
        return true;
    }
    let trailing = matches!(
        previous.map(|node| &node.kind),
        Some(Kind::Word { trailing_punctuation: true, .. })
    );
    let leading =
        matches!(next.map(|node| &node.kind), Some(Kind::Word { leading_punctuation: true, .. }));
    if trailing || leading {
        return false;
    }
    path.parent
        .is_some_and(|parent| matches!(parent.node.kind, Kind::Sentence { spaced_cjk: true }))
}

fn never_wraps(path: &Path<'_>) -> bool {
    path.ancestors().any(|ancestor| {
        matches!(ancestor.node.kind, Kind::TableCell | Kind::Link { .. } | Kind::Heading(_))
    })
}

fn opens_block(word: &str) -> bool {
    if word.starts_with('>') || word.starts_with(":::") || matches!(word, "*" | "+" | "-") {
        return true;
    }
    let hashes = word.bytes().take_while(|b| *b == b'#').count();
    if hashes == word.len() {
        return (1..=6).contains(&hashes);
    }
    word.strip_suffix(['.', ')'])
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

fn is_fake_autolink(node: &Node) -> bool {
    matches!(node.kind, Kind::Link { .. })
        && node.children.len() == 1
        && node.children[0].position.start.offset == node.position.start.offset
        && node.children[0].position.end.offset == node.position.end.offset
}

fn touches_word(path: &Path<'_>) -> bool {
    let before = path.previous().is_some_and(|previous| {
        matches!(previous.kind, Kind::Sentence { .. })
            && matches!(
                previous.children.last().map(|node| &node.kind),
                Some(Kind::Word { value, trailing_punctuation: false, .. })
                    if !value.ends_with(is_unicode_space)
            )
    });
    let after = path.next().is_some_and(|next| {
        matches!(next.kind, Kind::Sentence { .. })
            && matches!(
                next.children.first().map(|node| &node.kind),
                Some(Kind::Word { value, leading_punctuation: false, .. })
                    if !value.starts_with(is_unicode_space)
            )
    });
    before || after
}

fn beside_wide_symbol(source: &str, node: &Node) -> bool {
    let (start, end) = (node.position.start.offset, node.position.end.offset);
    let marks = |outside: Option<char>, inside: Option<char>| {
        let is_wide = |c: Option<char>| c.is_some_and(|c| c.len_utf16() > 1);
        let is_letter = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
        (is_wide(outside) || is_wide(inside)) && is_letter(outside)
    };
    let before = source.get(..start).and_then(|text| text.chars().next_back());
    let after = source.get(end..).and_then(|text| text.chars().next());
    let inside = source.get(start + 1..end.saturating_sub(1)).unwrap_or_default();
    marks(before, inside.chars().next()) || marks(after, inside.chars().next_back())
}

fn escape_word(value: &str) -> String {
    let chars: Vec<char> = value.cow_replace('*', "\\*").chars().collect();
    let run = |from: usize| chars[from..].iter().take_while(|c| **c == '_').count();
    let mut out = String::with_capacity(value.len() + 2);
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        let after = if index == 0 { run(0) } else { 0 };
        let len = if after > 0 {
            after
        } else if is_punctuation(c) && run(index + 1) > 0 {
            1 + run(index + 1)
        } else {
            usize::from(c == '_' && chars.get(index + 1).is_none_or(|next| is_punctuation(*next)))
        };
        for c in &chars[index..index + len.max(1)] {
            if len > 0 && *c == '_' {
                out.push('\\');
            }
            out.push(*c);
        }
        index += len.max(1);
    }
    out
}

fn unescape_after_autolink(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut index = 0;
    loop {
        let marker = if at(value, index) == b'\\' { index + 1 } else { index };
        if !matches!(bytes.get(marker), Some(b'*' | b'_')) {
            break;
        }
        index = marker + 1;
    }
    format!("{}{}", value[..index].cow_replace('\\', ""), &value[index..])
}

fn is_entity(value: &str) -> bool {
    let Some((name, _)) = value.split_once(';') else { return false };
    if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
        return (1..=6).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    if let Some(digits) = name.strip_prefix('#') {
        return (1..=7).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    }
    (1..=31).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn escape_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for (index, c) in value.char_indices() {
        if c == '&' && is_entity(&value[index + 1..]) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn balances(value: &str, depth: usize) -> bool {
    let mut open = 0usize;
    for byte in value.bytes() {
        match byte {
            b'(' if open == depth => return false,
            b'(' => open += 1,
            b')' if open == 0 => return false,
            b')' => open -= 1,
            _ => {}
        }
    }
    open == 0
}

pub fn print_url(url: &str, definition: bool) -> String {
    let mut escaped = String::with_capacity(url.len());
    let mut chars = url.chars().peekable();
    while let Some(c) = chars.next() {
        escaped.push(c);
        if c == '\\' && !chars.peek().is_some_and(char::is_ascii_punctuation) {
            escaped.push('\\');
        }
    }
    let escaped = escape_entities(&escaped);
    let enclosed = escaped.starts_with('<')
        || escaped.bytes().any(|b| b <= b' ' || b == 0x7f)
        || if definition { !balances(&escaped, 3) } else { escaped.contains(['(', ')']) };
    if enclosed {
        format!("<{}>", escaped.cow_replace('<', "\\<").cow_replace('>', "\\>"))
    } else {
        escaped
    }
}

pub fn print_title(title: &str, options: MarkdownFormatOptions) -> String {
    let mut value = String::with_capacity(title.len());
    let mut chars = title.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && matches!(chars.peek(), Some('"' | '\'' | ')')) {
            continue;
        }
        value.push(c);
    }
    let parens = value.contains('"') && value.contains('\'') && !value.contains(['(', ')']);
    let quote = (!parens).then(|| char::from(options.preferred_quote(&value)));
    let mut escaped = value.cow_replace('\\', "\\\\").into_owned();
    if let Some(quote) = quote {
        escaped = escaped.cow_replace(quote, &format!("\\{quote}")).into_owned();
    }
    let escaped = escape_entities(&escaped);
    quote.map_or_else(|| format!("({escaped})"), |quote| format!("{quote}{escaped}{quote}"))
}

pub fn print_label(label: &str) -> String {
    let mut out = String::with_capacity(label.len() + 2);
    out.push('[');
    let mut space = false;
    for c in label.chars() {
        if oxc_markdown_parser::unicode::is_whitespace(c) {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out.push(']');
    out
}

fn backticks(code: &str) -> usize {
    let mut runs = Vec::new();
    let mut run = 0usize;
    for byte in code.bytes().chain(std::iter::once(0)) {
        if byte == b'`' {
            run += 1;
        } else if run > 0 {
            runs.push(run);
            run = 0;
        }
    }
    (1..=runs.len() + 1).find(|size| !runs.contains(size)).unwrap_or(1)
}

fn image_alt<'n>(alt: &'n str, raw: &'n str) -> &'n str {
    let safe = !alt.contains(['[', ']', '\\', '<', '{']) && decode_escaped(alt, true) == alt;
    if safe { alt } else { raw }
}

impl Phrasing<'_> {
    fn text(&mut self, value: &str) {
        if let Some(Piece::Text(last)) = self.pieces.last_mut() {
            last.push_str(value);
        } else {
            self.pieces.push(Piece::Text(value.to_string()));
        }
    }

    fn lines(&mut self, value: &str, separator: &Piece) {
        for (index, line) in value.split('\n').enumerate() {
            if index > 0 {
                self.push_break(separator.clone());
            }
            self.text(line);
        }
    }

    fn push_break(&mut self, separator: Piece) {
        if separator == Piece::Break
            && let Some(Piece::Text(last)) = self.pieces.last_mut()
        {
            last.truncate(last.trim_end_matches([' ', '\t']).len());
        }
        self.pieces.push(separator);
    }

    fn raw(&mut self, path: &Path<'_>) -> &str {
        match slice(self.source, path.node.position) {
            Ok(raw) => raw,
            Err(reason) => {
                self.failure.get_or_insert(reason);
                ""
            }
        }
    }

    pub fn children(&mut self, path: &Path<'_>) {
        for child in path.children() {
            if child.previous().is_some_and(ignores_next) {
                let raw = self.raw(&child).to_string();
                self.lines(&raw, &Piece::Literal);
            } else {
                self.node(&child);
            }
        }
    }

    fn whitespace(&mut self, path: &Path<'_>, value: &str, wrap: ProseWrap, link: bool) {
        let (before, after) = (word_kind(path.previous()), word_kind(path.next()));
        let between_cj = (is_cj(before) || is_cj(after)) && !korean_beside_cj(before, after);
        if value == "\n" && (wrap == ProseWrap::Preserve || between_cj) {
            self.pieces.push(Piece::HardLine);
            return;
        }
        let space = value == " " || (value == "\n" && (link || newline_is_space(path)));
        let wraps = wrap == ProseWrap::Always
            && !never_wraps(path)
            && if link {
                !value.is_empty()
            } else if path.previous().is_none() || path.next().is_none() {
                true
            } else if value.is_empty() {
                false
            } else {
                korean_beside_cj(before, after) || !(is_cj(before) || is_cj(after))
            };
        match (wraps, space) {
            (true, true) => self.pieces.push(Piece::Line),
            (true, false) => self.pieces.push(Piece::SoftLine),
            (false, true) => self.text(" "),
            (false, false) => {}
        }
    }

    fn prevents_break(&self, path: &Path<'_>, value: &str) -> bool {
        if self.options.prose_wrap == ProseWrap::Never {
            return true;
        }
        let Some(next) = path.next() else { return false };
        let word = word_value(Some(next));
        if !opens_block(word) || (self.keeps_lines && value == "\n") {
            return false;
        }
        let after = path.sibling(2).map(|node| &node.kind);
        if matches!(after, Some(Kind::Whitespace(""))) {
            return false;
        }
        !(self.options.prose_wrap == ProseWrap::Preserve
            && value == "\n"
            && word == "-"
            && matches!(after, None | Some(Kind::Whitespace("\n"))))
    }

    fn word(&mut self, path: &Path<'_>, value: &str) {
        let escaped = escape_word(value);
        let after_autolink = || {
            let sentence = path.parent.filter(|_| path.index == 0)?;
            let previous = sentence.previous().filter(|node| is_fake_autolink(node));
            previous.or_else(|| {
                let emphasis = sentence
                    .parent
                    .filter(|parent| sentence.index == 0 && parent.node.kind == Kind::Emphasis)?;
                emphasis.previous().filter(|node| is_fake_autolink(node))
            })
        };
        if escaped != value && after_autolink().is_some() {
            self.text(&unescape_after_autolink(&escaped));
        } else {
            self.text(&escaped);
        }
    }

    fn reference_text(&mut self, path: &Path<'_>, label: &str) {
        for word in words::split(label) {
            match word.kind {
                Kind::Word { value, .. } => self.text(&value),
                Kind::Whitespace(value) => {
                    self.whitespace(path, value, self.options.prose_wrap, true);
                }
                _ => {}
            }
        }
    }

    pub fn node(&mut self, path: &Path<'_>) {
        let wrap = self.options.prose_wrap;
        match &path.node.kind {
            Kind::Sentence { .. } => self.children(path),
            Kind::Word { value, .. } => self.word(path, value),
            Kind::Whitespace(value) => {
                let wrap = if self.prevents_break(path, value) { ProseWrap::Never } else { wrap };
                self.whitespace(path, value, wrap, false);
            }
            Kind::Emphasis => {
                let marker = if path.node.children.first().is_some_and(is_fake_autolink)
                    || beside_wide_symbol(self.source, path.node)
                {
                    self.raw(path).get(..1).unwrap_or("_").to_string()
                } else {
                    let star = touches_word(path)
                        || path.parent.is_some_and(|parent| {
                            parent.node.kind == Kind::Strong && touches_word(parent)
                        })
                        || path.ancestors().any(|ancestor| ancestor.node.kind == Kind::Emphasis);
                    if star { "*" } else { "_" }.to_string()
                };
                self.text(&marker);
                self.children(path);
                self.text(&marker);
            }
            Kind::Strong => {
                self.text("**");
                self.children(path);
                self.text("**");
            }
            Kind::Delete => {
                self.text("~~");
                self.children(path);
                self.text("~~");
            }
            Kind::InlineCode(value) => {
                let code: Cow<'_, str> = if wrap == ProseWrap::Preserve {
                    Cow::Borrowed(value)
                } else {
                    value.cow_replace('\n', " ")
                };
                let fence = "`".repeat(backticks(&code));
                let blank = |c: char| matches!(c, '\n' | ' ');
                let padded = code.starts_with('`')
                    || code.ends_with('`')
                    || (code.starts_with(blank)
                        && code.ends_with(blank)
                        && !code.chars().all(blank));
                let padding = if padded { " " } else { "" };
                self.text(&format!("{fence}{padding}"));
                self.lines(&code, &Piece::Verbatim);
                self.text(&format!("{padding}{fence}"));
            }
            Kind::WikiLink(value) => {
                self.text("[[");
                if wrap == ProseWrap::Preserve {
                    self.lines(value, &Piece::Verbatim);
                } else {
                    let words: Vec<&str> =
                        value.split(['\t', '\n']).filter(|part| !part.is_empty()).collect();
                    self.text(&words.join(" "));
                }
                self.text("]]");
            }
            Kind::Link { url, title } => self.link(path, url, title.as_deref()),
            Kind::Image { alt, raw_alt, url, title } => {
                self.text("![");
                self.lines(image_alt(alt, raw_alt), &Piece::Verbatim);
                self.text("](");
                self.destination(url, title.as_deref());
            }
            Kind::LinkReference { label, kind } => {
                self.text("[");
                if *kind == ReferenceKind::Full {
                    self.children(path);
                } else {
                    self.reference_text(path, label);
                }
                self.text("]");
                self.reference_label(label, *kind);
            }
            Kind::ImageReference { label, alt, raw_alt, kind } => {
                self.text("![");
                let alt =
                    if *kind == ReferenceKind::Full { image_alt(alt, raw_alt) } else { raw_alt };
                self.lines(alt, &Piece::Verbatim);
                self.text("]");
                self.reference_label(label, *kind);
            }
            Kind::FootnoteReference(label) => self.text(&format!("[^{label}]")),
            Kind::Html(value) => {
                let comment = value.starts_with("<!--") && value.ends_with("-->");
                self.lines(value, if comment { &Piece::Break } else { &Piece::Literal });
            }
            Kind::Break => {
                if at(self.raw(path), 0) == b'\\' {
                    self.text("\\");
                    self.pieces.push(Piece::Break);
                } else {
                    self.text("  ");
                    self.pieces.push(Piece::Literal);
                }
            }
            Kind::Liquid(value) => self.lines(value, &Piece::Break),
            Kind::EsComment(value) => {
                self.text(&format!("{{/* {value} */}}"));
            }
            Kind::Expression(value) => self.lines(value, &Piece::Literal),
            Kind::InlineMath(_) => {
                let raw = self.raw(path).to_string();
                self.text(&raw);
            }
            _ => {
                self.failure.get_or_insert("a block stands inside a line of text");
            }
        }
    }

    fn reference_label(&mut self, label: &str, kind: ReferenceKind) {
        match kind {
            ReferenceKind::Full => self.text(&print_label(label)),
            ReferenceKind::Collapsed => self.text("[]"),
            ReferenceKind::Shortcut => {}
        }
    }

    fn destination(&mut self, url: &str, title: Option<&str>) {
        self.text(&print_url(url, false));
        if let Some(title) = title.filter(|title| !title.is_empty()) {
            let title = print_title(title, self.options);
            self.text(" ");
            self.lines(&title, &Piece::Verbatim);
        }
        self.text(")");
    }

    fn link(&mut self, path: &Path<'_>, url: &str, title: Option<&str>) {
        let raw = self.raw(path).to_string();
        match at(&raw, 0) {
            b'<' => {
                let address = url
                    .strip_prefix("mailto:")
                    .filter(|_| !raw[1..].starts_with("mailto:"))
                    .unwrap_or(url);
                self.text(&format!("<{address}>"));
            }
            b'[' => {
                self.text("[");
                self.children(path);
                self.text("](");
                self.destination(url, title);
            }
            _ => self.text(&raw),
        }
    }
}
