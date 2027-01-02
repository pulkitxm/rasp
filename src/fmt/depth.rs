use std::sync::LazyLock;

#[cfg(feature = "js")]
use oxc_formatter_core::spec::{parse_front_matter, split_bom};

pub(crate) const MAX_NESTING: usize = 1000;
#[cfg(feature = "js")]
const LONGEST_CHAIN: usize = 12_000;
#[cfg(feature = "js")]
const SHORT_CHAIN: usize = 3000;
#[cfg(feature = "js")]
pub(crate) const MOST_NESTED: usize = 20_000;
#[cfg(feature = "js")]
const WEIGHT_OF_A_CALL: usize = 2;
#[cfg(feature = "js")]
const LONG_STRETCH: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Syntax {
    Script { jsx: bool },
    Css,
    Yaml,
    Toml,
    Graphql,
    Markdown,
    Mdx,
    Markup { expressions: bool },
    Vue,
    Astro,
    Python,
}

pub(crate) fn is_too_deep(text: &str, syntax: Syntax, most: usize) -> bool {
    let may_be =
        || !matches!(syntax, Syntax::Script { .. }) || may_be_deeper_than(most, text.as_bytes());
    text.len() > most && may_be() && nesting(text, syntax) > most
}

#[cfg(feature = "js")]
pub(crate) fn is_script_deeper_than(most: usize, text: &str, jsx: bool) -> bool {
    may_be_deeper_than(most, text.as_bytes()) && levels(most, text, jsx) > most
}

#[cfg(feature = "js")]
fn levels(limit: usize, text: &str, jsx: bool) -> usize {
    let script = Script {
        most: limit,
        ..Script::new(text.as_bytes(), 0, jsx)
    };
    script.run(Stop::End).0
}

#[derive(Clone, Copy, Default)]
struct Weight {
    levels: u8,
    begins: u16,
    ends: u16,
}

fn weights() -> [Weight; 256] {
    const TWO_LEVELS: [u8; 2] = *b"([";
    const ONE_LEVEL: [u8; 18] = *b"{`?=.<+-!~:*/%^&|>";
    const STARTS_OF_KEYWORDS: [[u8; 2]; 13] = [
        *b"ty", *b"vo", *b"de", *b"aw", *b"ne", *b"yi", *b"do", *b"in", *b"as", *b"sa", *b"ex",
        *b"of", *b"cl",
    ];
    let mut weights = [Weight::default(); 256];
    let two = TWO_LEVELS.iter().map(|byte| (byte, 2));
    let one = ONE_LEVEL.iter().map(|byte| (byte, 1));
    for (byte, levels) in two.chain(one) {
        if let Some(weight) = weights.get_mut(usize::from(*byte)) {
            weight.levels = levels;
        }
    }
    for (number, [first, second]) in STARTS_OF_KEYWORDS.iter().enumerate() {
        if let Some(weight) = weights.get_mut(usize::from(*first)) {
            weight.begins |= 1 << number;
        }
        if let Some(weight) = weights.get_mut(usize::from(*second)) {
            weight.ends |= 1 << number;
        }
    }
    weights
}

fn weigh(found: (usize, u16), bytes: &[u8]) -> (usize, u16) {
    static WEIGHTS: LazyLock<[Weight; 256]> = LazyLock::new(weights);
    let weights = &*WEIGHTS;
    bytes.iter().fold(found, |(all, begun), byte| {
        let weight = weights.get(usize::from(*byte)).copied().unwrap_or_default();
        let is_keyword = weight.ends & begun != 0;
        let levels = usize::from(weight.levels) + usize::from(is_keyword);
        (all + levels, weight.begins)
    })
}

pub(crate) fn most_levels(bytes: &[u8]) -> usize {
    weigh((0, 0), bytes).0
}

fn may_be_deeper_than(most: usize, bytes: &[u8]) -> bool {
    const PIECE: usize = 1024;
    let mut found = (0, 0);
    let mut left = bytes.len();
    for piece in bytes.chunks(PIECE) {
        if found.0 > most || found.0 + 2 * left <= most {
            break;
        }
        found = weigh(found, piece);
        left -= piece.len();
    }
    found.0 > most
}

#[cfg(feature = "js")]
pub(crate) fn is_chain_longer_than(most: usize, text: &str) -> bool {
    let is_deeper = |jsx| levels(most, text, jsx) > most;
    may_be_deeper_than(most, text.as_bytes()) && [true, false].into_iter().all(is_deeper)
}

#[cfg(feature = "js")]
pub(crate) fn is_too_deep_to_lint(text: &str, jsx: bool) -> bool {
    is_script_deeper_than(MOST_NESTED + WEIGHT_OF_A_CALL, text, jsx)
}

#[cfg(feature = "js")]
pub(crate) fn is_page_too_deep(path: &std::path::Path, text: &str) -> bool {
    let extension = super::extension(&path.to_string_lossy());
    oxc_linter::loader::is_partial(&extension) && is_too_deep_to_lint(text, false)
}

#[cfg(feature = "js")]
pub(crate) fn needs_room(text: &str) -> bool {
    let bytes = text.as_bytes();
    nests_deeply(bytes)
        || links_many(bytes)
        || has_stretch(bytes, |_| true)
        || may_be_deeper_than(SHORT_CHAIN, bytes)
}

#[cfg(feature = "js")]
pub(crate) fn count(bytes: &[u8], is: impl Fn(u8) -> bool) -> usize {
    let part = |part: &[u8]| part.iter().map(|byte| u8::from(is(*byte))).sum::<u8>();
    bytes
        .chunks(240)
        .map(|bytes| usize::from(part(bytes)))
        .sum()
}

#[cfg(feature = "js")]
fn nests_deeply(bytes: &[u8]) -> bool {
    let opens = |byte| byte == b'(' || byte | 0x20 == b'{';
    let closes = |byte| byte == b')' || byte | 0x20 == b'}';
    let mut open = 0_usize;
    bytes.len() > MAX_NESTING
        && count(bytes, opens) > MAX_NESTING
        && bytes.chunks(240).any(|part| {
            open += count(part, opens);
            let is_deep = open > MAX_NESTING;
            open = open.saturating_sub(count(part, closes));
            is_deep
        })
}

#[cfg(feature = "js")]
fn links_many(bytes: &[u8]) -> bool {
    let repeats =
        |word: &str, times: usize| memchr::memmem::find_iter(bytes, word).nth(times).is_some();
    bytes.len() > 8 * SHORT_CHAIN
        && count(bytes, |byte| matches!(byte, b'+' | b'&' | b'|' | b'?')) > SHORT_CHAIN
        || bytes.len() > 10 * MAX_NESTING && repeats("else", MAX_NESTING)
        || bytes.len() > LONG_STRETCH && repeats(").", LONGEST_CHAIN)
}

#[cfg(feature = "js")]
fn has_stretch(bytes: &[u8], is_long: impl Fn(&[u8]) -> bool) -> bool {
    let mut rest = bytes;
    while let Some(start) = rest.get(..2 * MAX_NESTING) {
        let end = if let Some(end) = memchr::memrchr2(b';', b',', start) {
            end
        } else {
            let end = memchr::memchr2(b';', b',', rest).unwrap_or(rest.len());
            if rest.get(..end).is_some_and(&is_long) {
                return true;
            }
            end
        };
        rest = rest.get(end + 1..).unwrap_or(&[]);
    }
    false
}

pub(crate) fn nesting(text: &str, syntax: Syntax) -> usize {
    let bytes = text.as_bytes();
    match syntax {
        Syntax::Script { jsx } => Script::new(bytes, 0, jsx).run(Stop::End).0,
        Syntax::Css => plain(bytes, Comments::Css),
        Syntax::Toml | Syntax::Graphql => plain(bytes, Comments::Hash),
        Syntax::Yaml => yaml(text),
        Syntax::Markdown => split_front_matter(text).0.max(markdown(text)),
        Syntax::Mdx => {
            let (deepest, body) = split_front_matter(text);
            deepest.max(markdown(text)).max(mdx(body))
        }
        Syntax::Markup { expressions } => Markup::new(expressions).scan(bytes, 0),
        Syntax::Vue => vue(bytes),
        Syntax::Astro => Markup::new(true).scan(bytes, after_front_matter(bytes)),
        Syntax::Python => python(bytes),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Patterns {
    None,
    Literals,
    LiteralsAndStrings,
}

pub(crate) fn script(bytes: &[u8], jsx: bool, patterns: Patterns, limit: usize) -> (usize, usize) {
    let mut script = Script::new(bytes, 0, jsx);
    script.patterns = patterns;
    script.scan(Stop::End, limit);
    let saved: usize = script
        .frames
        .iter()
        .map(|frame| match frame {
            Frame::Code {
                saved_statement, ..
            } => *saved_statement,
            _ => 0,
        })
        .sum();
    (script.deepest, script.total + saved)
}

fn for_language(info: &str) -> Option<Syntax> {
    let name = info
        .split(|c: char| c.is_whitespace() || c == '{')
        .next()?
        .to_ascii_lowercase();
    Some(match name.as_str() {
        "js" | "javascript" | "node" | "jsx" | "mjs" | "cjs" | "tsx" | "es" | "es6" | "jsm"
        | "wxs" | "typescriptreact" => Syntax::Script { jsx: true },
        "ts" | "typescript" | "mts" | "cts" | "json" | "jsonc" | "json5" | "geojson"
        | "importmap" | "topojson" | "webmanifest" => Syntax::Script { jsx: false },
        "css" | "scss" | "less" => Syntax::Css,
        "yaml" | "yml" => Syntax::Yaml,
        "toml" => Syntax::Toml,
        "graphql" | "gql" => Syntax::Graphql,
        "md" | "markdown" => Syntax::Markdown,
        "mdx" => Syntax::Mdx,
        "py" | "python" | "py3" | "python3" | "pyi" | "pycon" => Syntax::Python,
        "astro" => Syntax::Astro,
        "vue" => Syntax::Vue,
        "html" | "htm" | "svelte" => Syntax::Markup {
            expressions: name == "svelte",
        },
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comments {
    Css,
    Hash,
}

fn skip_quoted(bytes: &[u8], start: usize) -> usize {
    let Some(&quote) = bytes.get(start) else {
        return start;
    };
    let triple = [quote; 3];
    if bytes.get(start..start + 3) == Some(&triple[..]) {
        return find(bytes, start + 3, &triple).map_or(bytes.len(), |at| at + 3);
    }
    let mut index = start + 1;
    while let Some(rest) = bytes.get(index..) {
        let Some(at) = memchr::memchr3(quote, b'\\', b'\n', rest) else {
            return bytes.len();
        };
        index += at;
        match rest.get(at) {
            Some(b'\\') if rest.get(at + 1..at + 3) == Some(b"\r\n") => index += 3,
            Some(b'\\') => index += 2,
            Some(b'\n') => return index,
            _ => return index + 1,
        }
    }
    index
}

fn groups(pattern: impl Iterator<Item = u8>) -> usize {
    let mut open: usize = 0;
    let mut deepest = 0;
    let mut class = false;
    let mut escaped = false;
    for byte in pattern {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'[' => class = true,
            b']' => class = false,
            b'(' if !class => {
                open += 1;
                deepest = deepest.max(open);
            }
            b')' if !class => open = open.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

fn unescaped(mut text: &[u8]) -> impl Iterator<Item = u8> {
    std::iter::from_fn(move || {
        let (&first, rest) = text.split_first()?;
        text = rest;
        if first != b'\\' {
            return Some(first);
        }
        let digits = |from: usize, most: usize, radix: u32| {
            let digits = rest
                .iter()
                .skip(from)
                .take(most)
                .take_while(|byte| char::from(**byte).is_digit(radix))
                .count();
            let digits = std::str::from_utf8(rest.get(from..from + digits)?).ok()?;
            let code = u32::from_str_radix(digits, radix).ok()?;
            Some((from + digits.len(), u8::try_from(code).unwrap_or(b'a')))
        };
        let (length, byte) = match rest {
            [b'x', ..] => digits(1, 2, 16),
            [b'u', b'{', ..] => digits(2, usize::MAX, 16).map(|(end, byte)| (end + 1, byte)),
            [b'u', ..] => digits(1, 4, 16),
            [b'0'..=b'3', ..] => digits(0, 3, 8),
            [b'4'..=b'7', ..] => digits(0, 2, 8),
            _ => None,
        }
        .or_else(|| Some((1, *rest.first()?)))?;
        text = rest.get(length..).unwrap_or_default();
        Some(byte)
    })
}

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let rest = bytes.get(from..)?;
    let at = match needle {
        [byte] => memchr::memchr(*byte, rest),
        _ => memchr::memmem::find(rest, needle),
    };
    at.map(|at| from + at)
}

fn line_end(bytes: &[u8], from: usize) -> usize {
    bytes
        .get(from..)
        .and_then(|rest| memchr::memchr(b'\n', rest))
        .map_or(bytes.len(), |at| from + at)
}

fn plain(bytes: &[u8], comments: Comments) -> usize {
    let mut depth = 0_usize;
    let mut deepest = 0_usize;
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let next = bytes.get(index + 1).copied();
        let after_space = index == 0 || bytes.get(index - 1).is_some_and(u8::is_ascii_whitespace);
        index = match byte {
            b'"' | b'\'' => skip_quoted(bytes, index),
            b'/' if comments == Comments::Css && next == Some(b'*') => {
                find(bytes, index + 2, b"*/").map_or(bytes.len(), |at| at + 2)
            }
            b'/' if comments == Comments::Css && next == Some(b'/') && after_space => {
                line_end(bytes, index)
            }
            b'#' if comments == Comments::Hash => line_end(bytes, index),
            b'(' | b'[' | b'{' => {
                depth += 1;
                deepest = deepest.max(depth);
                index + 1
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                index + 1
            }
            _ => index + 1,
        };
    }
    deepest
}

struct Indents(Vec<usize>);

impl Indents {
    fn level(&mut self, width: usize) -> usize {
        while self.0.last().is_some_and(|&last| last > width) {
            _ = self.0.pop();
        }
        if self.0.last().is_none_or(|&last| last < width) {
            self.0.push(width);
        }
        self.0.len() - 1
    }
}

fn indentation(line: &str) -> (usize, &str) {
    let rest = line.trim_start_matches([' ', '\t']);
    (line.len() - rest.len(), rest)
}

fn block_scalar_header(body: &str) -> bool {
    let value = body
        .find(" #")
        .and_then(|at| body.get(..at))
        .unwrap_or(body)
        .trim_end();
    let token = value.rsplit(' ').next().unwrap_or(value).as_bytes();
    matches!(token.first(), Some(b'|' | b'>'))
        && token.len() <= 3
        && token
            .iter()
            .skip(1)
            .all(|c| matches!(c, b'+' | b'-' | b'1'..=b'9'))
}

fn yaml_quote_end(bytes: &[u8], mut index: usize, quote: u8) -> Option<usize> {
    while let Some(&byte) = bytes.get(index) {
        let escape = if quote == b'"' {
            byte == b'\\'
        } else {
            byte == quote && bytes.get(index + 1) == Some(&quote)
        };
        if escape {
            index += 2;
        } else if byte == quote {
            return Some(index + 1);
        } else {
            index += 1;
        }
    }
    None
}

fn yaml(text: &str) -> usize {
    let mut indents = Indents(vec![0]);
    let mut flow = 0_usize;
    let mut deepest = 0_usize;
    let mut block_scalar: Option<usize> = None;
    let mut open_quote: Option<u8> = None;
    let mut open_plain: Option<usize> = None;
    for line in text.lines() {
        let mut line = line;
        if let Some(quote) = open_quote
            && !line.starts_with("---")
            && !line.starts_with("...")
        {
            let Some(end) = yaml_quote_end(line.as_bytes(), 0, quote) else {
                continue;
            };
            line = line.get(end..).unwrap_or_default();
        }
        open_quote = None;
        let (width, rest) = indentation(line);
        if rest.is_empty() || rest.starts_with('#') {
            continue;
        }
        if let Some(parent) = block_scalar {
            if width > parent {
                continue;
            }
            block_scalar = None;
        }
        let level = indents.level(width);
        let mut markers = 0;
        let mut body = rest;
        while let Some(after) = body
            .strip_prefix("- ")
            .or_else(|| body.strip_prefix("? "))
            .or_else(|| (body == "-").then_some(""))
        {
            markers += 1;
            body = after.trim_start_matches(' ');
        }
        let column = width + rest.len() - body.len();
        let continues_plain = open_plain.is_some_and(|parent| column > parent);
        let mut plain = false;
        let bytes = body.as_bytes();
        let mut index = 0;
        let mut value_start = true;
        let mut line_flow = 0_usize;
        while let Some(&byte) = bytes.get(index) {
            match byte {
                b'#' if index == 0 || bytes.get(index - 1) == Some(&b' ') => break,
                b'"' | b'\'' if value_start || flow > 0 => {
                    let end = yaml_quote_end(bytes, index + 1, byte);
                    if end.is_none() && value_start && !continues_plain {
                        open_quote = Some(byte);
                    }
                    index = end.unwrap_or(bytes.len());
                    value_start = false;
                    continue;
                }
                b'[' | b'{' if value_start || flow > 0 => {
                    flow += 1;
                    line_flow = line_flow.max(flow);
                    value_start = true;
                }
                b']' | b'}' if flow > 0 => {
                    flow -= 1;
                    value_start = false;
                }
                b',' if flow > 0 => value_start = true,
                b':' if bytes.get(index + 1).is_none_or(|next| *next == b' ') => {
                    value_start = true;
                    plain = false;
                }
                b' ' => {}
                b'!' | b'&' if value_start && !continues_plain => {
                    index += bytes
                        .iter()
                        .skip(index)
                        .take_while(|c| !matches!(c, b' ' | b',' | b'[' | b']' | b'{' | b'}'))
                        .count();
                    continue;
                }
                _ => {
                    value_start = false;
                    plain = true;
                }
            }
            index += 1;
        }
        if !continues_plain {
            open_plain = plain.then_some(column);
        }
        if flow == 0 && block_scalar_header(body) {
            block_scalar = Some(width);
        }
        deepest = deepest.max(level + markers + line_flow.max(flow));
    }
    deepest
}

const fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

const PYTHON_OPERATOR_WORDS: &[&[u8]] = &[
    b"and", b"or", b"in", b"is", b"if", b"else", b"elif", b"return", b"yield", b"await", b"assert",
    b"del", b"for", b"while", b"with", b"as", b"from", b"import", b"raise", b"except", b"case",
    b"match",
];

fn python(bytes: &[u8]) -> usize {
    let mut indents = Indents(vec![0]);
    let mut level = 0;
    let mut brackets = 0_usize;
    let mut prefix = 0_usize;
    let mut postfix = 0_usize;
    let mut operand = false;
    let mut lambda_header = false;
    let mut deepest = 0_usize;
    let mut index = 0;
    let mut line_start = true;
    while let Some(&byte) = bytes.get(index) {
        if std::mem::take(&mut line_start) && brackets == 0 {
            let width = bytes
                .iter()
                .skip(index)
                .take_while(|c| matches!(c, b' ' | b'\t'))
                .count();
            if !matches!(bytes.get(index + width), None | Some(b'\n' | b'\r' | b'#')) {
                level = indents.level(width);
                prefix = 0;
                postfix = 0;
                operand = false;
            }
        }
        let before = index.checked_sub(1).and_then(|at| bytes.get(at)).copied();
        let next = bytes.get(index + 1).copied();
        index = match byte {
            b'\n' => {
                line_start = true;
                index + 1
            }
            b' ' | b'\t' | b'\r' => index + 1,
            b'\\' => index + 2,
            b'#' => line_end(bytes, index),
            b'"' | b'\'' => {
                prefix = 0;
                operand = true;
                skip_quoted(bytes, index)
            }
            b'(' | b'[' | b'{' => {
                if matches!(before, Some(b')' | b']')) {
                    postfix += 1;
                }
                brackets += 1;
                operand = false;
                index + 1
            }
            b')' | b']' | b'}' => {
                brackets = brackets.saturating_sub(1);
                operand = true;
                index + 1
            }
            b',' | b';' => {
                prefix = 0;
                postfix = 0;
                operand = false;
                index + 1
            }
            b'.' if next.is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
                && !before.is_some_and(|c| c.is_ascii_digit()) =>
            {
                postfix += 1;
                index + 1
            }
            b'-' | b'+' | b'~' if !operand => {
                prefix += 1;
                index + 1
            }
            b':' if lambda_header => {
                lambda_header = false;
                index + 1
            }
            _ if is_word_byte(byte) => {
                let length = bytes
                    .iter()
                    .skip(index)
                    .take_while(|c| is_word_byte(**c))
                    .count();
                let word = bytes.get(index..index + length).unwrap_or_default();
                if word == b"lambda" {
                    prefix += 1;
                    lambda_header = true;
                    operand = false;
                } else if word == b"not" {
                    prefix += 1;
                    postfix = 0;
                    operand = false;
                } else if PYTHON_OPERATOR_WORDS.contains(&word) {
                    postfix = 0;
                    operand = false;
                } else if !lambda_header {
                    prefix = 0;
                    operand = true;
                }
                index + length
            }
            _ => {
                postfix = 0;
                operand = false;
                index + 1
            }
        };
        deepest = deepest.max(level + brackets + prefix + postfix);
    }
    deepest
}

fn markdown_markers(mut rest: &str) -> (usize, &str) {
    let mut markers = 0;
    loop {
        let trimmed = rest.trim_start_matches([' ', '\t']);
        if let Some(after) = trimmed.strip_prefix('>') {
            markers += 1;
            rest = after;
            continue;
        }
        let bullet = ["- ", "* ", "+ "]
            .iter()
            .find_map(|bullet| trimmed.strip_prefix(bullet));
        let ordered = || {
            let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
            let after = trimmed.get(digits..)?;
            (digits > 0 && digits < 10)
                .then(|| {
                    after
                        .strip_prefix(". ")
                        .or_else(|| after.strip_prefix(") "))
                })
                .flatten()
        };
        let footnote = || {
            let (label, after) = trimmed.strip_prefix("[^")?.split_once(']')?;
            (!label.contains(['[', ' '])).then(|| after.strip_prefix(": "))?
        };
        match bullet.or_else(ordered).or_else(footnote) {
            Some(after) => {
                markers += 1;
                rest = after;
            }
            None => return (markers, trimmed),
        }
    }
}

#[derive(Default)]
struct Emphasis {
    offset: usize,
    stars: Vec<(usize, usize)>,
    underscores: Vec<(usize, usize)>,
    pairs: Vec<(usize, usize, usize)>,
}

impl Emphasis {
    fn scan(&mut self, line: &[u8]) {
        let mut index = 0;
        while let Some(&byte) = line.get(index) {
            if !matches!(byte, b'*' | b'_') {
                index += 1;
                continue;
            }
            let run = line.iter().skip(index).take_while(|c| **c == byte).count();
            let before = index.checked_sub(1).and_then(|at| line.get(at)).copied();
            let after = line.get(index + run).copied();
            let space = |c: Option<u8>| c.is_none_or(|c| c.is_ascii_whitespace());
            let punct = |c: Option<u8>| c.is_some_and(|c| c.is_ascii_punctuation());
            let left = !space(after) && (!punct(after) || space(before) || punct(before));
            let right = !space(before) && (!punct(before) || space(after) || punct(after));
            let (opens, closes) = if byte == b'_' {
                (
                    left && (!right || punct(before)),
                    right && (!left || punct(after)),
                )
            } else {
                (left, right)
            };
            let stack = if byte == b'_' {
                &mut self.underscores
            } else {
                &mut self.stars
            };
            let position = self.offset + index;
            match stack.pop() {
                Some((start, opened)) if closes => {
                    let levels = opened.min(run).div_ceil(2);
                    self.pairs.push((start, position, levels));
                }
                popped => {
                    stack.extend(popped);
                    if opens {
                        stack.push((position, run));
                    }
                }
            }
            index += run;
        }
        self.offset += line.len() + 1;
    }

    fn finish(&mut self) -> usize {
        let mut pairs = std::mem::take(&mut self.pairs);
        *self = Self::default();
        pairs.sort_unstable();
        let mut ends: Vec<(usize, usize)> = Vec::new();
        let mut deepest = 0;
        for (start, end, levels) in pairs {
            while ends.last().is_some_and(|&(last, _)| last < start) {
                ends.truncate(ends.len() - 1);
            }
            let depth = levels + ends.last().map_or(0, |&(_, depth)| depth);
            ends.push((end, depth));
            deepest = deepest.max(depth);
        }
        deepest
    }
}

#[derive(Default)]
struct Images {
    open: Vec<(bool, usize)>,
    deepest: usize,
}

impl Images {
    fn open(&mut self, is_image: bool) {
        self.open.push((is_image, 0));
    }

    fn close(&mut self) {
        let Some((is_image, inside)) = self.open.pop() else {
            return;
        };
        let depth = inside + usize::from(is_image);
        self.deepest = self.deepest.max(depth);
        if let Some((_, around)) = self.open.last_mut() {
            *around = depth.max(*around);
        }
    }

    fn scan(&mut self, line: &[u8]) {
        let mut index = 0;
        while let Some(&byte) = line.get(index) {
            match byte {
                b'\\' => index += 1,
                b'[' => self.open(index.checked_sub(1).and_then(|at| line.get(at)) == Some(&b'!')),
                b']' => self.close(),
                _ => {}
            }
            index += 1;
        }
    }
}

fn markdown(text: &str) -> usize {
    let mut indents = Indents(vec![0]);
    let mut tags = Markup::new(false);
    let mut html_block = false;
    let mut emphasis = Emphasis::default();
    let mut images = Images::default();
    let mut paragraph = 0_usize;
    let mut deepest = 0_usize;
    let mut fence: Option<(String, Option<Syntax>, usize, String)> = None;
    for line in text.lines() {
        let (width, rest) = indentation(line);
        let (markers, body) = markdown_markers(rest);
        if let Some((marker, syntax, container, mut code)) = fence.take() {
            if body.starts_with(&marker) && body.trim_end().trim_start_matches(&*marker).is_empty()
            {
                if let Some(syntax) = syntax {
                    deepest = deepest.max(container + nesting(&code, syntax));
                }
            } else {
                code.push_str(line);
                code.push('\n');
                fence = Some((marker, syntax, container, code));
            }
            continue;
        }
        if body.is_empty() {
            tags.open.clear();
            images.open.clear();
            html_block = false;
            if markers > 0 {
                deepest = deepest.max(indents.level(width) + markers);
            }
            deepest = deepest.max(paragraph + emphasis.finish());
            paragraph = 0;
            continue;
        }
        let container = indents.level(width) + markers;
        let fence_char = body.as_bytes().first().copied();
        if matches!(fence_char, Some(b'`' | b'~')) {
            let run = body
                .bytes()
                .take_while(|byte| Some(*byte) == fence_char)
                .count();
            if run >= 3 {
                let (marker, info) = body.split_at(run);
                fence = Some((
                    marker.to_owned(),
                    for_language(info.trim()),
                    container,
                    String::new(),
                ));
                deepest = deepest.max(container).max(paragraph + emphasis.finish());
                paragraph = 0;
                continue;
            }
        }
        let html = without_code_spans(body);
        let bytes = html.as_bytes();
        html_block = html_block
            || bytes.first() == Some(&b'<')
                && bytes
                    .get(1)
                    .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, b'/' | b'!' | b'?'));
        let tag_depth = if html_block {
            tags.scan(bytes, 0).max(tags.open.len())
        } else {
            Markup::new(false).scan(bytes, 0)
        };
        emphasis.scan(bytes);
        images.scan(bytes);
        paragraph = paragraph.max(container);
        deepest = deepest.max(container + tag_depth);
    }
    deepest = deepest
        .max(paragraph + emphasis.finish())
        .max(images.deepest);
    if let Some((_, Some(syntax), container, code)) = fence {
        deepest = deepest.max(container + nesting(&code, syntax));
    }
    deepest
}

const UNCLOSED_RUNS: usize = 64;

#[cfg(not(feature = "js"))]
const fn split_front_matter(text: &str) -> (usize, &str) {
    (0, text)
}

#[cfg(feature = "js")]
fn split_front_matter(text: &str) -> (usize, &str) {
    let text = split_bom(text).1;
    let Some(front_matter) = parse_front_matter(text) else {
        return (0, text);
    };
    let syntax = if front_matter.start_delimiter == "+++" {
        Syntax::Toml
    } else {
        Syntax::Yaml
    };
    let body = text.get(front_matter.raw.len()..).unwrap_or_default();
    (nesting(front_matter.value, syntax), body)
}

fn is_module_line(line: &str) -> bool {
    line.strip_prefix("import")
        .or_else(|| line.strip_prefix("export"))
        .is_some_and(|rest| rest.starts_with([' ', '\t']))
}

fn mdx(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut tags = Markup {
        jsx: true,
        ..Markup::new(true)
    };
    let last_comment_end = memchr::memmem::rfind(bytes, b"-->").unwrap_or(0);
    let mut images = Images::default();
    let mut deepest = 0;
    let mut index = 0;
    let mut unclosed = 0;
    let mut line_start = true;
    while let Some(&byte) = bytes.get(index) {
        if std::mem::take(&mut line_start) {
            let line = text.get(index..line_end(bytes, index)).unwrap_or_default();
            if let Some(end) = fence_end(text, index, line) {
                index = end;
                line_start = true;
                continue;
            }
            if is_module_line(line) {
                let (inner, end) = Script::new(bytes, index, true).run(Stop::BlankLine);
                deepest = deepest.max(inner);
                if end < bytes.len() || inner > MAX_NESTING {
                    index = end;
                    continue;
                }
                unclosed += 1;
            }
        }
        index = match byte {
            b'\n' => {
                line_start = true;
                index + 1
            }
            b'\\' if bytes.get(index + 1).is_some_and(u8::is_ascii_punctuation) => index + 2,
            b'`' => code_span_end(bytes, index),
            b'!' if bytes.get(index + 1) == Some(&b'[') => {
                images.open(true);
                index + 2
            }
            b'[' => {
                images.open(false);
                index + 1
            }
            b']' => {
                images.close();
                index + 1
            }
            b'<' if bytes.get(index + 1..index + 4) == Some(b"!--") => {
                if index + 4 <= last_comment_end {
                    find(bytes, index + 4, b"-->").map_or(index + 4, |at| at + 3)
                } else {
                    index + 4
                }
            }
            b'<' if bytes.get(index + 1) == Some(&b'/') => tags.close_tag(bytes, index + 2),
            b'<' if bytes.get(index + 1) == Some(&b'>') => {
                tags.open.push(String::new());
                index + 2
            }
            b'<' if bytes.get(index + 1).is_some_and(|c| is_name_byte(*c)) => {
                let (end, inner) = tags.open_tag(bytes, index + 1);
                deepest = deepest.max(inner);
                end
            }
            b'{' => {
                let (inner, end) = Script::new(bytes, index, true).run(Stop::Root);
                deepest = deepest.max(tags.open.len() + inner);
                if end < bytes.len() {
                    end
                } else {
                    unclosed += 1;
                    index + 1
                }
            }
            _ => index + 1,
        };
        deepest = deepest.max(tags.open.len()).max(images.deepest);
        if deepest > MAX_NESTING {
            break;
        }
        if unclosed > UNCLOSED_RUNS {
            return deepest.max(brackets(bytes));
        }
    }
    deepest
}

fn brackets(bytes: &[u8]) -> usize {
    let mut open = 0_usize;
    let mut deepest = 0;
    for byte in bytes {
        match byte {
            b'(' | b'[' | b'{' => open += 1,
            b')' | b']' | b'}' => open = open.saturating_sub(1),
            _ => {}
        }
        deepest = deepest.max(open);
    }
    deepest
}

fn fence_end(text: &str, start: usize, line: &str) -> Option<usize> {
    let (_, body) = markdown_markers(line);
    let marker = body.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let info = body.trim_start_matches(marker);
    let run = body.len() - info.len();
    if run < 3 || marker == '`' && info.contains('`') {
        return None;
    }
    let mut index = start;
    for (number, line) in text.get(start..)?.split_inclusive('\n').enumerate() {
        index += line.len();
        let body = line.trim_start_matches([' ', '\t', '>']).trim_end();
        let closes = body.len() >= run && body.trim_start_matches(marker).is_empty();
        if number > 0 && closes {
            break;
        }
    }
    Some(index)
}

fn code_span_end(bytes: &[u8], start: usize) -> usize {
    let run = |from: usize| {
        bytes
            .iter()
            .skip(from)
            .take_while(|byte| **byte == b'`')
            .count()
    };
    let ticks = run(start);
    let mut index = start + ticks;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'`' {
            let next = run(index);
            index += next;
            if next == ticks {
                return index;
            }
            continue;
        }
        let blank = byte == b'\n'
            && bytes
                .iter()
                .skip(index + 1)
                .find(|byte| !matches!(byte, b' ' | b'\t' | b'\r'))
                .is_none_or(|byte| *byte == b'\n');
        if blank {
            break;
        }
        index += 1;
    }
    start + ticks
}

fn without_code_spans(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut kept = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'`' {
            let run = bytes
                .iter()
                .skip(index)
                .take_while(|next| **next == b'`')
                .count();
            let ticks = vec![b'`'; run];
            let mut search = index + run;
            let close = loop {
                match find(bytes, search, &ticks) {
                    Some(at) if bytes.get(at + run) == Some(&b'`') => {
                        search = at
                            + bytes
                                .iter()
                                .skip(at)
                                .take_while(|next| **next == b'`')
                                .count();
                    }
                    other => break other,
                }
            };
            if let Some(at) = close {
                index = at + run;
                continue;
            }
            kept.extend(std::iter::repeat_n(b'`', run));
            index += run;
            continue;
        }
        kept.push(byte);
        index += 1;
    }
    String::from_utf8_lossy(&kept).into_owned()
}

const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

const CLOSES_P: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "div",
    "dl",
    "fieldset",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "ul",
];

fn implied_closes(opening: &str) -> &'static [&'static str] {
    match opening {
        "li" => &["li"],
        "dt" | "dd" => &["dt", "dd"],
        "td" | "th" => &["td", "th"],
        "tr" => &["tr", "td", "th"],
        "thead" | "tbody" | "tfoot" => &["thead", "tbody", "tfoot", "tr", "td", "th"],
        "option" => &["option"],
        "optgroup" => &["optgroup", "option"],
        "rt" | "rp" => &["rt", "rp"],
        _ if CLOSES_P.contains(&opening) => &["p"],
        _ => &[],
    }
}

const fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':' | b'.' | b'_')
}

struct Markup {
    expressions: bool,
    jsx: bool,
    closes_implicitly: bool,
    page_start: Option<usize>,
    open: Vec<String>,
}

fn vue(bytes: &[u8]) -> usize {
    let mut blocks = Markup {
        closes_implicitly: false,
        ..Markup::new(true)
    };
    let deepest = blocks.scan(bytes, 0);
    if blocks.page_start.is_some() {
        Markup::new(true).scan(bytes, 0)
    } else {
        deepest
    }
}

impl Markup {
    const fn new(expressions: bool) -> Self {
        Self {
            expressions,
            jsx: false,
            closes_implicitly: true,
            page_start: None,
            open: Vec::new(),
        }
    }

    fn scan(&mut self, bytes: &[u8], mut index: usize) -> usize {
        let mut deepest = self.open.len();
        while let Some(&byte) = bytes.get(index) {
            let next = bytes.get(index + 1).copied();
            if byte == b'<'
                && self.page_start.is_none()
                && self.open.is_empty()
                && is_start_of_page(bytes, index + 1)
            {
                self.page_start = Some(index);
            }
            index = match byte {
                b'<' if bytes.get(index + 1..index + 4) == Some(b"!--") => {
                    find(bytes, index + 4, b"-->").map_or(bytes.len(), |at| at + 3)
                }
                b'<' if next == Some(b'/') => self.close_tag(bytes, index + 2),
                b'<' if next.is_some_and(|c| c.is_ascii_alphabetic()) => {
                    let (end, inner) = self.open_tag(bytes, index + 1);
                    deepest = deepest.max(inner);
                    end
                }
                b'{' if self.expressions && ends_svelte_block(bytes, index) => {
                    if let Some(at) = self.open.iter().rposition(|name| name == "{#") {
                        self.open.truncate(at);
                    }
                    find(bytes, index, b"}").map_or(bytes.len(), |at| at + 1)
                }
                b'{' if self.expressions => {
                    let block = next;
                    let (inner, end) = Script::new(bytes, index, true).run(Stop::Root);
                    deepest = deepest.max(self.open.len() + inner);
                    if block == Some(b'#') {
                        self.open.push("{#".to_owned());
                    }
                    end
                }
                b'<' => index + 1,
                _ => {
                    let rest = bytes.get(index..).unwrap_or_default();
                    let at = if self.expressions {
                        memchr::memchr2(b'<', b'{', rest)
                    } else {
                        memchr::memchr(b'<', rest)
                    };
                    at.map_or(bytes.len(), |at| index + at)
                }
            };
            deepest = deepest.max(self.open.len());
            if deepest > MAX_NESTING {
                return deepest;
            }
        }
        deepest
    }

    fn close_tag(&mut self, bytes: &[u8], start: usize) -> usize {
        let length = bytes
            .iter()
            .skip(start)
            .take_while(|byte| is_name_byte(**byte))
            .count();
        let name = String::from_utf8_lossy(bytes.get(start..start + length).unwrap_or_default())
            .to_ascii_lowercase();
        if let Some(at) = self.open.iter().rposition(|open| *open == name) {
            self.open.truncate(at);
        }
        find(bytes, start, b">").map_or(bytes.len(), |at| at + 1)
    }

    fn open_tag(&mut self, bytes: &[u8], start: usize) -> (usize, usize) {
        let length = bytes
            .iter()
            .skip(start)
            .take_while(|byte| is_name_byte(**byte))
            .count();
        let raw = bytes.get(start..start + length).unwrap_or_default();
        let name = String::from_utf8_lossy(raw).to_ascii_lowercase();
        let after = bytes.get(start + length).copied();
        if name.ends_with(':') && !self.jsx
            || !after.is_some_and(|c| c.is_ascii_whitespace() || c == b'>' || c == b'/')
        {
            return (start, self.open.len());
        }
        let mut index = start + length;
        let mut deepest = self.open.len();
        let mut name_start = index;
        let mut is_code = false;
        let self_closing = loop {
            let Some(&byte) = bytes.get(index) else {
                return (start, self.open.len());
            };
            match byte {
                b'<' => return (start, self.open.len()),
                b'>' => {
                    let closing = bytes.get(index - 1) == Some(&b'/');
                    index += 1;
                    break closing;
                }
                b'"' | b'\'' => {
                    let end = find(bytes, index + 1, &[byte]).unwrap_or(bytes.len());
                    let value = bytes.get(index + 1..end).unwrap_or_default();
                    if is_code {
                        deepest = deepest.max(
                            self.open.len() + 1 + Script::new(value, 0, true).run(Stop::End).0,
                        );
                    }
                    index = end + 1;
                    (name_start, is_code) = (index, false);
                }
                b'{' if self.expressions => {
                    let (inner, end) = Script::new(bytes, index, true).run(Stop::Root);
                    deepest = deepest.max(self.open.len() + 1 + inner);
                    index = end;
                    name_start = index;
                }
                b'=' if self.expressions => {
                    is_code = bytes.get(name_start..index).is_some_and(names_code);
                    index += 1;
                }
                _ => {
                    index += 1;
                    if byte.is_ascii_whitespace() {
                        name_start = index;
                    }
                }
            }
        };
        if self.jsx {
            let inner = deepest.max(self.open.len() + 1);
            if !self_closing {
                self.open.push(name);
            }
            return (index, inner);
        }
        let implied = if self.closes_implicitly {
            implied_closes(&name)
        } else {
            &[]
        };
        while self
            .open
            .last()
            .is_some_and(|last| implied.contains(&last.as_str()))
        {
            self.open.truncate(self.open.len() - 1);
        }
        if self_closing || VOID_ELEMENTS.contains(&name.as_str()) {
            return (index, deepest.max(self.open.len() + 1));
        }
        let is_text = !self.expressions && matches!(name.as_str(), "textarea" | "title");
        if is_text || matches!(name.as_str(), "script" | "style") {
            let close = format!("</{name}");
            let end = find_closing_tag(bytes, index, close.as_bytes()).unwrap_or(bytes.len());
            let body = bytes.get(index..end).unwrap_or_default();
            let syntax = if name == "style" {
                Some(Syntax::Css)
            } else if name == "script" {
                Some(Syntax::Script { jsx: true })
            } else {
                None
            };
            let inner = syntax.map_or(0, |syntax| nesting(&String::from_utf8_lossy(body), syntax));
            let end = find(bytes, end, b">").map_or(bytes.len(), |at| at + 1);
            return (end, deepest.max(self.open.len() + 1 + inner));
        }
        self.open.push(name);
        (index, deepest.max(self.open.len()))
    }
}

fn names_code(attribute: &[u8]) -> bool {
    attribute.starts_with(b"v-") || matches!(attribute.first(), Some(b':' | b'@' | b'#'))
}

fn is_start_of_page(bytes: &[u8], start: usize) -> bool {
    let word = |from: usize| {
        let word = bytes.get(from..).unwrap_or_default();
        let length = word.iter().take_while(|byte| is_name_byte(**byte)).count();
        (word.get(..length).unwrap_or_default(), from + length)
    };
    if bytes.get(start) != Some(&b'!') {
        return word(start).0.eq_ignore_ascii_case(b"html");
    }
    let (name, end) = word(start + 1);
    let value = bytes.get(end..).unwrap_or_default();
    name.eq_ignore_ascii_case(b"doctype")
        && value
            .trim_ascii_start()
            .strip_prefix(b"html")
            .is_some_and(|rest| rest.trim_ascii_start().starts_with(b">"))
}

fn ends_svelte_block(bytes: &[u8], index: usize) -> bool {
    let rest = bytes.get(index..).unwrap_or_default();
    [&b"{/if"[..], b"{/each", b"{/await", b"{/key", b"{/snippet"]
        .iter()
        .filter_map(|start| rest.strip_prefix(*start))
        .any(|rest| rest.trim_ascii_start().starts_with(b"}"))
}

fn after_front_matter(bytes: &[u8]) -> usize {
    let start = bytes.len() - bytes.trim_ascii_start().len();
    if bytes.get(start..start + 3) != Some(b"---") {
        return 0;
    }
    find(bytes, start + 3, b"---").map_or(0, |at| at + 3)
}

fn find_closing_tag(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let first = *needle.first()?;
    memchr::memchr_iter(first, bytes.get(from..)?)
        .map(|at| from + at)
        .find(|&at| {
            bytes
                .get(at..at + needle.len())
                .is_some_and(|window| window.eq_ignore_ascii_case(needle))
        })
}

const NEAR_A_TAG: usize = 1000;
const STATEMENT: usize = 0;
const UNARY: usize = 1;
const MEMBER: usize = 2;
const TERNARY: usize = 3;
const ARROW: usize = 4;
const ASSIGN: usize = 5;
const ANGLE: usize = 6;
const LABEL: usize = 7;
const BINARY: usize = 8;
const CHAINS: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    End,
    Root,
    BlankLine,
}

enum Frame {
    Code {
        close: u8,
        head: bool,
        chains: [usize; CHAINS],
        saved_statement: usize,
        assigned: bool,
    },
    Template,
    JsxTag,
    TypeArguments,
    JsxChildren,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is independent lexer state"
)]
struct Script<'b> {
    bytes: &'b [u8],
    index: usize,
    jsx: bool,
    frames: Vec<Frame>,
    total: usize,
    deepest: usize,
    expect_operand: bool,
    ended_operand: bool,
    newline: bool,
    pending_head: bool,
    most: usize,
    patterns: Patterns,
    no_regex_before: usize,
    before: u8,
}

#[derive(Clone, Copy)]
enum Word {
    Else,
    Do,
    Head,
    Unary,
    Label,
    Class,
    Statement,
    Operator,
    Relation,
    Operand,
}

const fn word_kind(word: &[u8]) -> Word {
    match word {
        b"else" => Word::Else,
        b"do" => Word::Do,
        b"for" | b"while" | b"if" | b"with" => Word::Head,
        b"typeof" | b"void" | b"delete" | b"await" | b"new" | b"yield" => Word::Unary,
        b"case" | b"default" => Word::Label,
        b"class" => Word::Class,
        b"return" | b"throw" | b"export" => Word::Statement,
        b"in" | b"instanceof" | b"extends" => Word::Operator,
        b"of" | b"as" | b"satisfies" => Word::Relation,
        _ => Word::Operand,
    }
}

static IN_WORDS: LazyLock<[bool; 256]> = LazyLock::new(|| {
    std::array::from_fn(|byte| {
        u8::try_from(byte).is_ok_and(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'#') || !byte.is_ascii()
        })
    })
});

impl<'b> Script<'b> {
    fn new(bytes: &'b [u8], index: usize, jsx: bool) -> Self {
        Self {
            bytes,
            index,
            jsx,
            frames: vec![Self::code(0, false)],
            total: 0,
            deepest: 0,
            expect_operand: true,
            ended_operand: false,
            newline: false,
            pending_head: false,
            most: MAX_NESTING,
            patterns: Patterns::None,
            no_regex_before: 0,
            before: 0,
        }
    }

    fn string_until(&mut self, end: usize) {
        if self.patterns == Patterns::LiteralsAndStrings {
            let text = self.bytes.get(self.index..end).unwrap_or_default();
            self.deepest = self.deepest.max(groups(unescaped(text)));
        }
    }

    const fn code(close: u8, head: bool) -> Frame {
        Frame::Code {
            close,
            head,
            chains: [0; CHAINS],
            saved_statement: 0,
            assigned: false,
        }
    }

    fn peek(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.index + offset).copied()
    }

    fn bump(&mut self, chain: usize) {
        if let Some(Frame::Code { chains, .. }) = self.frames.last_mut()
            && let Some(count) = chains.get_mut(chain)
        {
            *count += 1;
            self.total += 1;
        }
    }

    fn clear<const N: usize>(&mut self, which: [usize; N]) {
        let has_chains = self.total >= self.frames.len();
        if let Some(Frame::Code {
            chains,
            saved_statement,
            assigned,
            ..
        }) = self.frames.last_mut()
        {
            if which.contains(&ASSIGN) {
                *assigned = false;
            }
            if !has_chains {
                return;
            }
            for chain in which {
                if let Some(count) = chains.get_mut(chain) {
                    if chain == STATEMENT && *count > 0 {
                        *saved_statement = *count;
                    }
                    self.total -= *count;
                    *count = 0;
                }
            }
        }
    }

    fn assigned_before(&mut self) -> bool {
        match self.frames.last_mut() {
            Some(Frame::Code { assigned, .. }) => std::mem::replace(assigned, true),
            _ => false,
        }
    }

    fn end_statement(&mut self) {
        self.clear([
            STATEMENT, UNARY, MEMBER, TERNARY, ARROW, ASSIGN, ANGLE, LABEL, BINARY,
        ]);
    }

    fn end_operand_chain(&mut self) {
        self.clear([UNARY, MEMBER, ANGLE]);
    }

    fn chain(&self, which: usize) -> usize {
        match self.frames.last() {
            Some(Frame::Code { chains, .. }) => chains.get(which).copied().unwrap_or(0),
            _ => 0,
        }
    }

    fn push(&mut self, frame: Frame) {
        self.frames.push(frame);
        self.total += 1;
    }

    fn pop(&mut self) -> Option<Frame> {
        if self.frames.len() < 2 {
            return None;
        }
        let frame = self.frames.pop()?;
        let chains = match &frame {
            Frame::Code { chains, .. } => chains.iter().sum(),
            _ => 0,
        };
        self.total -= 1 + chains;
        Some(frame)
    }

    const fn operand(&mut self) {
        self.expect_operand = false;
        self.ended_operand = true;
    }

    const fn operator(&mut self) {
        self.expect_operand = true;
        self.ended_operand = false;
    }

    fn at_blank_line(&self) -> bool {
        self.peek(0) == Some(b'\n')
            && self
                .bytes
                .iter()
                .skip(self.index + 1)
                .find(|byte| !matches!(byte, b' ' | b'\t' | b'\r'))
                .is_none_or(|byte| *byte == b'\n')
    }

    fn run(mut self, stop: Stop) -> (usize, usize) {
        self.scan(stop, self.most);
        (self.deepest, self.index)
    }

    fn scan(&mut self, stop: Stop, limit: usize) {
        let mut started = false;
        while self.index < self.bytes.len() && self.deepest <= limit {
            if self.frames.len() == 1
                && match stop {
                    Stop::End => false,
                    Stop::Root => started,
                    Stop::BlankLine => self.at_blank_line(),
                }
            {
                break;
            }
            match self.frames.last() {
                Some(Frame::Template) => self.template(),
                Some(Frame::JsxTag) => self.jsx_tag(),
                Some(Frame::TypeArguments) => self.type_arguments(),
                Some(Frame::JsxChildren) => self.jsx_children(),
                _ => self.token(),
            }
            started = true;
            self.deepest = self.deepest.max(self.total);
        }
    }

    fn skip_to(&mut self, find: impl Fn(&[u8]) -> Option<usize>) {
        #[cfg(test)]
        if stepwise::is_on() {
            self.index += 1;
            return;
        }
        self.index = self
            .bytes
            .get(self.index..)
            .and_then(find)
            .map_or(self.bytes.len(), |at| self.index + at);
    }

    fn template(&mut self) {
        match self.peek(0) {
            Some(b'\\') => self.index += 2,
            Some(b'`') => {
                self.index += 1;
                _ = self.pop();
                self.operand();
            }
            Some(b'$') if self.peek(1) == Some(b'{') => {
                self.index += 2;
                self.push(Self::code(b'}', false));
                self.operator();
            }
            Some(b'$') => self.index += 1,
            _ => self.skip_to(|rest| memchr::memchr3(b'\\', b'`', b'$', rest)),
        }
    }

    fn jsx_tag(&mut self) {
        match self.peek(0) {
            Some(b'/') if self.peek(1) == Some(b'>') => {
                self.index += 2;
                _ = self.pop();
                self.after_jsx_element();
            }
            Some(b'>') => {
                self.index += 1;
                if let Some(last) = self.frames.last_mut() {
                    *last = Frame::JsxChildren;
                }
            }
            Some(quote @ (b'"' | b'\'')) => {
                self.index = find(self.bytes, self.index + 1, &[quote])
                    .map_or(self.bytes.len(), |at| at + 1);
            }
            Some(b'/') if self.peek(1) == Some(b'/') => {
                self.index = line_end(self.bytes, self.index);
            }
            Some(b'/') if self.peek(1) == Some(b'*') => {
                self.index =
                    find(self.bytes, self.index + 2, b"*/").map_or(self.bytes.len(), |at| at + 2);
            }
            Some(b'<') if self.index_before(self.index) == Some(b'=') => {
                self.index += 1;
                self.push(Frame::JsxTag);
            }
            Some(b'<') => {
                self.index += 1;
                self.push(Frame::TypeArguments);
            }
            Some(b'{') => {
                self.index += 1;
                self.push(Self::code(b'}', false));
                self.operator();
            }
            Some(b'/') => self.index += 1,
            _ => self.skip_to(|rest| {
                rest.iter()
                    .position(|c| matches!(c, b'/' | b'>' | b'<' | b'"' | b'\'' | b'{'))
            }),
        }
    }

    fn type_arguments(&mut self) {
        match self.peek(0) {
            Some(b'"' | b'\'') => self.index = skip_quoted(self.bytes, self.index),
            Some(b'=') if self.peek(1) == Some(b'>') => self.index += 2,
            Some(b'<') => {
                self.index += 1;
                self.push(Frame::TypeArguments);
            }
            Some(b'>') => {
                self.index += 1;
                _ = self.pop();
            }
            _ => self.index += 1,
        }
    }

    fn jsx_children(&mut self) {
        match self.peek(0) {
            Some(b'<') if self.peek(1) == Some(b'/') => {
                self.index =
                    find(self.bytes, self.index, b">").map_or(self.bytes.len(), |at| at + 1);
                _ = self.pop();
                self.after_jsx_element();
            }
            Some(b'<')
                if self
                    .peek(1)
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == b'>') =>
            {
                self.index += 1;
                self.push(Frame::JsxTag);
            }
            Some(b'>') => {
                self.index += 1;
                while matches!(self.frames.last(), Some(Frame::JsxChildren)) {
                    _ = self.pop();
                }
                self.operator();
            }
            Some(b'{') => {
                self.index += 1;
                self.push(Self::code(b'}', false));
                self.operator();
            }
            Some(b'<') => self.index += 1,
            _ => self.skip_to(|rest| memchr::memchr3(b'<', b'>', b'{', rest)),
        }
    }

    fn after_jsx_element(&mut self) {
        if matches!(self.frames.last(), Some(Frame::Code { .. })) {
            self.operand();
        }
    }

    fn word(&mut self) {
        let start = self.index;
        let number = self.bytes.get(start).is_some_and(u8::is_ascii_digit)
            || self.bytes.get(start) == Some(&b'.');
        let rest = self.bytes.get(start..).unwrap_or_default();
        let in_words = &*IN_WORDS;
        let length = rest
            .iter()
            .position(|&byte| {
                !(in_words.get(usize::from(byte)) == Some(&true) || number && byte == b'.')
            })
            .unwrap_or(rest.len());
        self.index += length.max(1);
        let word = self.bytes.get(start..start + length).unwrap_or_default();
        let member = self.before == b'.';
        if self.newline && self.ended_operand && !member {
            self.end_statement();
        }
        if member {
            self.operand();
            return;
        }
        match word_kind(word) {
            Word::Else => {
                if let Some(Frame::Code {
                    chains,
                    saved_statement,
                    ..
                }) = self.frames.last_mut()
                    && let Some(statement) = chains.get_mut(STATEMENT)
                {
                    self.total = self.total - *statement + *saved_statement;
                    *statement = *saved_statement;
                }
                self.operator();
            }
            Word::Do => {
                self.bump(STATEMENT);
                self.operator();
            }
            Word::Head => {
                self.pending_head = true;
                self.operator();
            }
            Word::Unary if self.expect_operand => {
                self.bump(UNARY);
                self.operator();
            }
            Word::Class if self.expect_operand => {
                self.bump(ARROW);
                self.operand();
            }
            Word::Label => {
                self.clear([LABEL]);
                self.end_operand_chain();
                self.operator();
            }
            Word::Statement => {
                self.end_operand_chain();
                self.operator();
            }
            Word::Relation if self.expect_operand => self.operand(),
            Word::Operator | Word::Relation => self.binary(),
            Word::Unary | Word::Class | Word::Operand => self.operand(),
        }
    }

    fn index_before(&self, start: usize) -> Option<u8> {
        self.bytes
            .get(..start)?
            .iter()
            .rev()
            .find(|c| !c.is_ascii_whitespace())
            .copied()
    }

    fn skip_regex(&mut self) {
        let mut index = self.index + 1;
        let mut class = false;
        while let Some(&byte) = self.bytes.get(index) {
            match byte {
                b'\\' => index += 1,
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => break,
                b'\n' => break,
                _ => {}
            }
            index += 1;
        }
        if self.bytes.get(index) != Some(&b'/') {
            self.no_regex_before = index;
            self.index += 1;
            self.operator();
            return;
        }
        if self.patterns != Patterns::None {
            let pattern = self.bytes.get(self.index..index).unwrap_or_default();
            self.deepest = self.deepest.max(groups(pattern.iter().copied()));
        }
        self.index = index + 1;
        while self.peek(0).is_some_and(|c| c.is_ascii_alphabetic()) {
            self.index += 1;
        }
        self.operand();
    }

    fn close(&mut self, byte: u8) {
        self.index += 1;
        let matches =
            matches!(self.frames.last(), Some(Frame::Code { close, .. }) if *close == byte);
        if !matches {
            return;
        }
        let Some(Frame::Code { head, .. }) = self.pop() else {
            return;
        };
        if matches!(
            self.frames.last(),
            Some(Frame::Template | Frame::JsxTag | Frame::JsxChildren)
        ) {
            return;
        }
        if head {
            self.bump(STATEMENT);
            self.operator();
        } else if byte == b'}' {
            self.end_statement();
            self.expect_operand = true;
            self.ended_operand = true;
        } else {
            self.operand();
        }
    }

    fn open(&mut self, byte: u8) {
        self.index += 1;
        let close = match byte {
            b'(' => b')',
            b'[' => b']',
            _ => b'}',
        };
        let head = byte == b'(' && std::mem::take(&mut self.pending_head);
        if byte != b'{' && !head && !self.expect_operand {
            self.bump(MEMBER);
        }
        self.push(Self::code(close, head));
        self.operator();
    }

    fn token(&mut self) {
        let first = self.peek(0);
        let blank = first.is_some_and(|byte| byte.is_ascii_whitespace())
            || first == Some(b'/') && matches!(self.peek(1), Some(b'/' | b'*'));
        self.code_token();
        if !blank {
            self.before = self.bytes.get(self.index - 1).copied().unwrap_or(0);
        }
    }

    fn code_token(&mut self) {
        let Some(byte) = self.peek(0) else {
            return;
        };
        let next = self.peek(1);
        if byte.is_ascii_whitespace() {
            let rest = self.bytes.get(self.index..).unwrap_or_default();
            let blank = rest
                .iter()
                .position(|next| !next.is_ascii_whitespace() || byte != b'\n' && *next == b'\n')
                .unwrap_or(rest.len());
            self.newline |= rest
                .get(..blank)
                .is_some_and(|blank| blank.contains(&b'\n'));
            self.index += blank;
            return;
        }
        let newline = std::mem::take(&mut self.newline);
        match byte {
            b'/' if next == Some(b'/') => {
                self.index = line_end(self.bytes, self.index);
                self.newline = newline;
            }
            b'/' if next == Some(b'*') => {
                self.index =
                    find(self.bytes, self.index + 2, b"*/").map_or(self.bytes.len(), |at| at + 2);
                self.newline = newline;
            }
            b'/' if self.expect_operand && self.index >= self.no_regex_before => self.skip_regex(),
            b'"' | b'\'' => {
                if newline && self.ended_operand {
                    self.end_statement();
                }
                let end = skip_quoted(self.bytes, self.index);
                self.string_until(end);
                self.index = end;
                self.operand();
            }
            b'`' => {
                self.index += 1;
                self.string_until(find(self.bytes, self.index, b"`").unwrap_or(self.bytes.len()));
                self.push(Frame::Template);
            }
            b'(' | b'[' | b'{' => {
                if newline && self.ended_operand && byte == b'{' {
                    self.end_statement();
                }
                self.open(byte);
            }
            b')' | b']' | b'}' => self.close(byte),
            b';' => {
                self.index += 1;
                self.end_statement();
                self.operator();
            }
            b',' => {
                self.index += 1;
                self.clear([UNARY, MEMBER, TERNARY, ARROW, ASSIGN, ANGLE, LABEL, BINARY]);
                self.operator();
            }
            b'?' => self.question(next),
            b'=' if next == Some(b'>') => {
                self.index += 2;
                self.clear([UNARY, MEMBER]);
                self.bump(ARROW);
                self.operator();
            }
            b'=' if next == Some(b'=') => {
                self.index += 2;
                self.binary();
            }
            b'=' => {
                self.index += 1;
                self.clear([UNARY, MEMBER, ANGLE]);
                if self.assigned_before() {
                    self.bump(ASSIGN);
                }
                self.operator();
            }
            b'.' if next == Some(b'.') => {
                self.index += 3;
                self.operator();
            }
            b'.' if next.is_some_and(|c| c.is_ascii_digit()) && self.expect_operand => self.word(),
            b'.' => {
                self.index += 1;
                self.bump(MEMBER);
                self.expect_operand = true;
                self.ended_operand = false;
            }
            b'<' => self.angle(newline),
            b'>' => self.close_angle(),
            b'+' | b'-' if next == Some(byte) => {
                self.index += 2;
                if self.expect_operand {
                    self.bump(UNARY);
                } else {
                    self.operand();
                }
            }
            b'!' | b'~' | b'+' | b'-' if self.expect_operand => {
                self.index += 1;
                self.bump(UNARY);
            }
            b':' => self.colon(),
            _ if byte.is_ascii_alphanumeric()
                || matches!(byte, b'_' | b'$' | b'#' | b'@')
                || byte >= 0x80 =>
            {
                self.newline = newline;
                self.word();
            }
            _ => self.binary_sign(byte),
        }
    }

    fn binary_sign(&mut self, byte: u8) {
        self.index += 1;
        if byte == b'*' && self.bytes.get(self.index) == Some(&b'*') {
            self.index += 1;
            self.binary();
            self.expect_operand = false;
        }
        if byte == b'\\' {
            self.end_operand_chain();
            self.operator();
        } else {
            self.binary();
        }
    }

    fn binary(&mut self) {
        self.end_operand_chain();
        if self.most > MAX_NESTING && !self.expect_operand {
            self.bump(BINARY);
        }
        self.operator();
    }

    fn colon(&mut self) {
        let label = self.chain(TERNARY) == 0
            && self.ended_operand
            && IN_WORDS.get(usize::from(self.before)) == Some(&true);
        self.index += 1;
        self.clear([UNARY, MEMBER, ANGLE]);
        if label {
            self.bump(LABEL);
        }
        self.operator();
    }

    fn question(&mut self, next: Option<u8>) {
        if next == Some(b'.') && !self.peek(2).is_some_and(|c| c.is_ascii_digit()) {
            self.index += 2;
            self.bump(MEMBER);
            self.expect_operand = true;
            self.ended_operand = false;
        } else if next == Some(b'?') {
            self.index += 2;
            self.binary();
        } else if matches!(next, Some(b':' | b')' | b',' | b'=' | b';')) {
            self.index += 1;
        } else {
            self.index += 1;
            self.clear([UNARY, MEMBER, ANGLE]);
            self.bump(TERNARY);
            self.operator();
        }
    }

    fn angle(&mut self, newline: bool) {
        let next = self.peek(1);
        if self.jsx
            && self.expect_operand
            && next.is_some_and(|c| c.is_ascii_alphabetic() || c == b'>')
            && !self.type_parameters()
        {
            if newline && self.ended_operand {
                self.end_statement();
            }
            self.index += 1;
            self.push(Frame::JsxTag);
            return;
        }
        if matches!(next, Some(b'<' | b'=')) || self.expect_operand {
            self.index += if next == Some(b'<') { 2 } else { 1 };
            self.binary();
            return;
        }
        self.index += 1;
        self.bump(ANGLE);
        self.operator();
    }

    fn type_parameters(&self) -> bool {
        let rest = self.bytes.get(self.index + 1..).unwrap_or_default();
        let word = |text: &'b [u8]| {
            let text = text.trim_ascii_start();
            let end = text
                .iter()
                .position(|byte| IN_WORDS.get(usize::from(*byte)) != Some(&true))
                .unwrap_or(text.len());
            text.split_at(end)
        };
        let (name, rest) = word(rest);
        let (second, rest) = word(rest);
        match rest.trim_ascii_start().first() {
            Some(b',' | b'=') if second.is_empty() => true,
            Some(b'>') if second.is_empty() => {
                let after = rest.trim_ascii_start().get(1..).unwrap_or_default();
                let near = after.get(..NEAR_A_TAG).unwrap_or(after);
                name.first().is_some_and(u8::is_ascii_uppercase)
                    && after.first() == Some(&b'(')
                    && find(near, 0, &[b"</", name].concat()).is_none()
            }
            Some(b'=' | b'/' | b'>') => name == b"const" && !second.is_empty(),
            _ => second == b"extends" || name == b"const" && !second.is_empty(),
        }
    }

    fn close_angle(&mut self) {
        let run = self
            .bytes
            .iter()
            .skip(self.index)
            .take_while(|c| **c == b'>')
            .count();
        self.index += run;
        if self.peek(0) == Some(b'=') {
            self.index += 1;
            self.binary();
            return;
        }
        let open = match self.frames.last() {
            Some(Frame::Code { chains, .. }) => chains.get(ANGLE).copied().unwrap_or(0),
            _ => 0,
        };
        if open == 0 {
            self.end_operand_chain();
            self.operator();
            return;
        }
        let closing = run.min(open);
        if let Some(Frame::Code { chains, .. }) = self.frames.last_mut()
            && let Some(count) = chains.get_mut(ANGLE)
        {
            *count -= closing;
            self.total -= closing;
        }
        self.operand();
    }
}

#[cfg(test)]
mod stepwise;
#[cfg(test)]
mod tests;
