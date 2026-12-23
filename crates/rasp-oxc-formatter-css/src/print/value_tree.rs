//! Ports Prettier's `parseValue`, `parseNestedValue`, `printCommaSeparatedValueGroup` and `printParenthesizedValueGroup`.
//! The parser follows postcss-values-parser, see `LICENSE-postcss-values-parser`.

use std::cell::OnceCell;

use cow_utils::CowUtils;

use oxc_formatter_core::{
    FormatElement, IndentWidth, LineMode, Tag, arena_cow_str,
    builders::{
        dedent, empty_line, group, hard_line_break, if_group_breaks, indent, line_suffix,
        soft_line_break, soft_line_break_or_space, space, text, token,
    },
    text_width, write,
};

use oxc_allocator::Allocator;
use oxc_span::Span;
use smallvec::{SmallVec, smallvec};

use crate::{
    CssVariant,
    comments::write_whole_text,
    format::byte_set,
    print::{
        CssFormatter, format_with, selector::SelectorListStyle, selector_text, statement, trim,
        value,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Space,
    Colon,
    Comma,
    Open,
    Close,
    Str,
    AtWord,
    Word,
    Operator,
    Comment,
    Other,
    UnicodeRange,
}

#[derive(Clone, Copy)]
struct Token {
    kind: TokenKind,
    start: u32,
    end: u32,
}

impl Token {
    fn text(self, source: &str) -> &str {
        &source[self.start as usize..self.end as usize]
    }
}

const WORD_END: [bool; 256] = byte_set(b" \n\t\r(){}*:;@!&'\"+|~>,[]\\");
const NUMBER_END: [bool; 256] = byte_set(b" \n\t\r(){}*:;@!&'\"-+|~>,[]\\/");
const AT_WORD_END: [bool; 256] = byte_set(b" \n\t\r{()'\"\\;,/");

const LINE_END: [bool; 256] = byte_set(b"\n");

fn offset(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

fn scan(bytes: &[u8], from: usize, set: &[bool; 256]) -> usize {
    bytes[from..]
        .iter()
        .position(|&byte| set[usize::from(byte)])
        .map_or(bytes.len(), |length| from + length)
}

fn scan_word(bytes: &[u8], from: usize, has_line_comments: bool) -> usize {
    let mut i = from;
    while i < bytes.len()
        && !WORD_END[bytes[i] as usize]
        && !(bytes[i] == b'/'
            && match bytes.get(i + 1) {
                Some(b'*') => true,
                Some(b'/') => has_line_comments,
                _ => false,
            })
    {
        i += 1;
    }
    i
}

fn scan_escape(source: &str, start: usize, has_line_comments: bool) -> Option<usize> {
    let bytes = source.as_bytes();
    let after = &bytes[start + 1..];
    let digits = after.iter().take(6).take_while(|byte| byte.is_ascii_hexdigit()).count();
    let mut end = start + 1 + digits;
    let Some(byte) = bytes.get(end) else { return Some(start + 1) };
    if digits == 0 {
        if !WORD_END[usize::from(*byte)] && !matches!(byte, b'/' | b'#') {
            return Some(start + 1);
        }
        end += 1;
        return (*byte != b'\n').then(|| scan_word(bytes, end, has_line_comments));
    }
    let continues = byte.is_ascii_whitespace()
        && bytes.get(end + 1).is_some_and(|next| continues_an_escape(*next));
    if !continues {
        return Some(start + 1);
    }
    (*byte == b' ').then(|| scan_word(bytes, end + 1, has_line_comments))
}

fn continues_an_escape(next: u8) -> bool {
    next == b'\\' || !WORD_END[usize::from(next)] && !b"#$/\x0c".contains(&next)
}

fn ends_with_an_escape(source: &[u8]) -> bool {
    let digits = source.iter().rev().take(6).take_while(|byte| byte.is_ascii_hexdigit()).count();
    let backslashes =
        source[..source.len() - digits].iter().rev().take_while(|&&byte| byte == b'\\').count();
    digits > 0 && backslashes % 2 == 1
}

/// How the `//` on one line read in CSS, measured once for all of them.
#[derive(Default)]
struct SlashesOnLine {
    end: usize,
    last_comment: Option<usize>,
    ends_the_value: bool,
}

impl SlashesOnLine {
    fn new(source: &str, start: usize) -> Self {
        let bytes = source.as_bytes();
        let end = scan(bytes, start, &LINE_END);
        let next = bytes[end..].iter().find(|byte| !byte.is_ascii_whitespace());
        Self {
            end,
            last_comment: memchr::memmem::rfind(&bytes[start..end], b"/*").map(|at| start + at),
            ends_the_value: next.is_none_or(|next| b",:{}]".contains(next)),
        }
    }

    fn are_divisions(&self, start: usize) -> bool {
        self.ends_the_value || self.last_comment.is_some_and(|comment| comment >= start)
    }
}

fn tokenize(source: &str, variant: CssVariant, tokens: &mut SmallVec<[Token; 24]>) -> Option<()> {
    let bytes = source.as_bytes();
    tokens.reserve(source.len() / 4);
    let mut comments = [false; 2];
    let mut depth = 0i32;
    let mut in_url = false;
    let mut in_string = false;
    let mut line = SlashesOnLine::default();
    let mut start = 0;
    while start < bytes.len() {
        let byte = bytes[start];
        let (kind, end) = match byte {
            b' ' | b'\n' | b'\t' | b'\r' | 0x0c => {
                let mut end = start + 1;
                while end < bytes.len() && matches!(bytes[end], b' ' | b'\n' | b'\t' | b'\r' | 0x0c)
                {
                    end += 1;
                }
                (TokenKind::Space, end)
            }
            b':' => (TokenKind::Colon, start + 1),
            b',' => (TokenKind::Comma, start + 1),
            b'{' | b'}' => (TokenKind::Other, start + 1),
            b'(' => {
                let holds_an_address = tokens.last().is_some_and(|last| {
                    hides_a_url(last.text(source), &source[..last.start as usize])
                }) || is_escaped_url(source, tokens, start);
                if holds_an_address && let Some(last) = tokens.last_mut() {
                    start = address_end(source, start)?;
                    last.end = offset(start);
                    continue;
                }
                depth += 1;
                in_url = !in_url
                    && depth == 1
                    && tokens.last().is_some_and(|last| {
                        last.kind == TokenKind::Word && last.text(source) == "url"
                    });
                (TokenKind::Open, start + 1)
            }
            b')' => {
                depth -= 1;
                in_url = in_url && depth > 0;
                (TokenKind::Close, start + 1)
            }
            b'"' | b'\'' => {
                let mut end = start + 1;
                loop {
                    match bytes.get(end) {
                        None => return None,
                        Some(b'\\') => end += 2,
                        Some(&b) if b == byte => break,
                        Some(_) => end += 1,
                    }
                }
                (TokenKind::Str, end + 1)
            }
            b'@' => (TokenKind::AtWord, scan(bytes, start + 1, &AT_WORD_END)),
            b'\\' => {
                let has_line_comments = variant != CssVariant::Css && !in_url;
                (TokenKind::Word, scan_escape(source, start, has_line_comments)?)
            }
            b'`' if variant == CssVariant::Less => {
                (TokenKind::Word, start + 2 + source[start + 1..].find('`')?)
            }
            b'`' => return None,
            b'-' if bytes.get(start + 1) == Some(&b'-') => (TokenKind::Word, start + 2),
            b'/' if in_url && bytes.get(start + 1) == Some(&b'*') => return None,
            b'/' if bytes.get(start + 1) == Some(&b'*') => {
                (TokenKind::Comment, start + 2 + source[start + 2..].find("*/")? + 2)
            }
            // The division `./` and a comment behind it
            b'/' if bytes[start..].starts_with(b"//*") && source[..start].ends_with('.') => {
                return None;
            }
            b'/' if !in_url && bytes.get(start + 1) == Some(&b'/') => {
                if line.end <= start {
                    line = SlashesOnLine::new(source, start);
                }
                if variant == CssVariant::Css && line.are_divisions(start) {
                    (TokenKind::Operator, start + 1)
                } else {
                    (TokenKind::Comment, line.end)
                }
            }
            b'#' if bytes.get(start + 1).is_some_and(u8::is_ascii_whitespace) => return None,
            b'#' if !bytes.get(start + 1).is_some_and(u8::is_ascii_alphanumeric) => {
                (TokenKind::Other, start + 1)
            }
            b'u' | b'U' if bytes.get(start + 1) == Some(&b'+') => {
                let mut end = start + 3;
                while end < bytes.len()
                    && (bytes[end].is_ascii_hexdigit() || matches!(bytes[end], b'?' | b'-'))
                {
                    end += 1;
                }
                (TokenKind::UnicodeRange, end.min(bytes.len()))
            }
            b'+' | b'-' | b'*' | b'/' => (TokenKind::Operator, start + 1),
            _ => {
                let is_number = byte.is_ascii_digit()
                    || byte == b'.' && bytes.get(start + 1).is_some_and(u8::is_ascii_digit);
                let mut end = if is_number {
                    scan(bytes, start + 1, &NUMBER_END)
                } else {
                    scan_word(bytes, start + 1, variant != CssVariant::Css && !in_url)
                };
                if is_number
                    && bytes[end - 1].eq_ignore_ascii_case(&b'e')
                    && matches!(bytes.get(end), Some(b'-' | b'+'))
                    && bytes.get(end + 1).is_some_and(u8::is_ascii_digit)
                {
                    end = scan(bytes, end + 1, &NUMBER_END);
                }
                (TokenKind::Word, end)
            }
        };
        if kind == TokenKind::Str {
            in_string = opens_interpolation(source.get(start..end)?).unwrap_or(in_string);
        }
        if !source.is_char_boundary(end)
            || in_string && matches!(kind, TokenKind::Space | TokenKind::Comment)
        {
            return None;
        }
        if kind == TokenKind::Comment {
            comments[usize::from(bytes[start + 1] == b'/')] = true;
        }
        tokens.push(Token { kind, start: offset(start), end: offset(end) });
        start = end;
    }
    if comments[1] && variant != CssVariant::Css {
        move_line_comments_after_commas(source, tokens);
    }
    if comments != [false; 2] && !has_only_known_comments(source, variant, tokens) {
        return None;
    }
    Some(())
}

fn hides_a_url(word: &str, before: &str) -> bool {
    let ends_in_url = word
        .len()
        .checked_sub("url".len())
        .is_some_and(|from| word.as_bytes()[from..].eq_ignore_ascii_case(b"url"));
    if !ends_in_url {
        return false;
    }
    let is_operator = |c: char| matches!(c, '/' | '%' | '=' | '<' | '>' | '&' | '*');
    let name = word.rsplit(is_operator).next().unwrap_or(word).trim_start_matches('-');
    name.eq_ignore_ascii_case("url") && (word != "url" || before.ends_with('-'))
}

fn is_escaped_url(source: &str, tokens: &[Token], open: usize) -> bool {
    let mut start = offset(open);
    for token in tokens.iter().rev() {
        if token.kind != TokenKind::Word || token.end != start {
            break;
        }
        start = token.start;
    }
    let mut rest = &source[start as usize..open];
    if !rest.contains('\\') {
        return false;
    }
    for letter in ['u', 'r', 'l'] {
        match split_letter(rest) {
            Some((first, after)) if first.eq_ignore_ascii_case(&letter) => rest = after,
            _ => return false,
        }
    }
    rest.is_empty()
}

fn split_letter(word: &str) -> Option<(char, &str)> {
    let escaped = word.strip_prefix('\\').unwrap_or(word);
    let digits = escaped.bytes().take(6).take_while(u8::is_ascii_hexdigit).count();
    if digits == 0 || escaped.len() == word.len() {
        let mut letters = escaped.chars();
        return Some((letters.next()?, letters.as_str()));
    }
    let (code, after) = escaped.split_at(digits);
    let letter = u32::from_str_radix(code, 16).ok().and_then(char::from_u32)?;
    Some((letter, after.strip_prefix(|c: char| c.is_ascii_whitespace()).unwrap_or(after)))
}

fn address_end(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut end = open + 1;
    loop {
        match bytes.get(end)? {
            b')' if end > open + 1 => return Some(end + 1),
            b'\\' => end += 2,
            byte if b" \n\t\r\x0c()\"'$@{".contains(byte) => return None,
            _ => end += 1,
        }
    }
}

fn move_line_comments_after_commas(source: &str, tokens: &mut [Token]) {
    let mut first = None;
    for i in 0..tokens.len() {
        match tokens[i].kind {
            TokenKind::Space => {}
            TokenKind::Comment => {
                if tokens[i].text(source).starts_with("//") {
                    first = first.or(Some(i));
                }
            }
            kind => {
                if let Some(first) = first.take()
                    && kind == TokenKind::Comma
                {
                    tokens[first..=i].rotate_right(1);
                }
            }
        }
    }
}

fn has_only_known_comments(source: &str, variant: CssVariant, tokens: &[Token]) -> bool {
    let is_blank = |kind: TokenKind| matches!(kind, TokenKind::Space | TokenKind::Comment);
    let mut depth = 0usize;
    let mut before = None;
    let mut follows_a_comment = false;
    let mut next = 0;
    let mut selector_depth = None;
    for (i, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::Open => {
                let is_selector = i
                    .checked_sub(1)
                    .is_some_and(|before| tokens[before].text(source) == "selector");
                if is_selector && selector_depth.is_none() {
                    selector_depth = Some(depth);
                }
                depth += 1;
            }
            TokenKind::Close => {
                depth = depth.saturating_sub(1);
                selector_depth = selector_depth.filter(|&selector| selector < depth);
            }
            TokenKind::Comment if selector_depth.is_none() => {
                while next <= i || tokens.get(next).is_some_and(|token| is_blank(token.kind)) {
                    next += 1;
                }
                let after = tokens.get(next).map(|token| token.kind);
                let precedes_a_comment = tokens[i + 1..]
                    .iter()
                    .find(|token| token.kind != TokenKind::Space)
                    .is_some_and(|token| token.kind == TokenKind::Comment);
                let place = Neighbours {
                    depth,
                    before,
                    after,
                    is_in_a_run: follows_a_comment || precedes_a_comment,
                    precedes_a_comment,
                    precedes_a_bracket: tokens.get(next).is_some_and(|token| {
                        let text = token.text(source);
                        text.starts_with(['{', '}', ']'])
                            || variant == CssVariant::Less && text.starts_with('[')
                    }),
                };
                let comment = token.text(source);
                let follows_a_slash = !follows_a_comment
                    && comment.starts_with("/*")
                    && source[..token.start as usize].trim_ascii_end().ends_with('/');
                if follows_a_slash || !place.allow(comment, variant) {
                    return false;
                }
            }
            _ => {}
        }
        if !is_blank(token.kind) {
            before = Some(token.kind);
        }
        if token.kind != TokenKind::Space {
            follows_a_comment = token.kind == TokenKind::Comment;
        }
    }
    true
}

struct Neighbours {
    depth: usize,
    before: Option<TokenKind>,
    after: Option<TokenKind>,
    is_in_a_run: bool,
    precedes_a_comment: bool,
    precedes_a_bracket: bool,
}

impl Neighbours {
    fn allow(&self, comment: &str, variant: CssVariant) -> bool {
        if comment.contains('\\') || comment.starts_with("/*//") {
            return false;
        }
        if comment.starts_with("/*") {
            return true;
        }
        let is_css = variant == CssVariant::Css;
        if is_css && comment.contains("*/") {
            return false;
        }
        if self.before == Some(TokenKind::Open) && self.after == Some(TokenKind::Close) {
            return false;
        }
        match self.after {
            None => self.depth == 0 && self.before.is_some() && self.precedes_a_comment,
            Some(TokenKind::Close) => !self.is_in_a_run,
            Some(TokenKind::Comma | TokenKind::Colon) => false,
            Some(_) => (is_css || self.before.is_some()) && !self.precedes_a_bracket,
        }
    }
}

fn opens_interpolation(string: &str) -> Option<bool> {
    if !string.bytes().any(|byte| matches!(byte, b'{' | b'}')) {
        return None;
    }
    let open = string.rfind("#{");
    let close = string.rfind('}');
    (open.is_some() || close.is_some()).then_some(open > close)
}

fn number_length(word: &str) -> usize {
    let bytes = word.as_bytes();
    if !matches!(bytes.first(), Some(b'0'..=b'9' | b'+' | b'-' | b'.')) {
        return 0;
    }
    let digits = |from: usize| {
        let mut i = from;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let start = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let mut end = digits(start);
    if bytes.get(end) == Some(&b'.') {
        let fraction = digits(end + 1);
        if end == start && fraction == end + 1 {
            return 0;
        }
        end = fraction;
    } else if end == start {
        return 0;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(sign);
        if exponent > sign {
            end = exponent;
        }
    }
    end
}

#[derive(Clone, Copy)]
struct Node<'a> {
    kind: Kind<'a>,
    text: &'a str,
    start: u32,
    end: u32,
    glued: bool,
}

#[derive(Clone, Copy)]
enum Kind<'a> {
    Word,
    AtWord,
    Number { split: u32 },
    Operator,
    Colon,
    Str,
    Comment { is_line: bool },
    Plain,
    Selector(selector_text::SelectorNodes<'a>),
    Verbatim { comments: usize },
    Function(&'a Node<'a>),
    Paren { is_open: bool, groups: &'a [Node<'a>] },
    Group(&'a [Node<'a>]),
}

impl<'a> Node<'a> {
    fn value(&self) -> &'a str {
        match self.kind {
            Kind::Number { split } => &self.text[..split as usize],
            Kind::Str => &self.text[1..self.text.len() - 1],
            Kind::Paren { .. } | Kind::Group(_) | Kind::Comment { .. } => "",
            _ => self.text,
        }
    }

    fn is_word(&self) -> bool {
        matches!(self.kind, Kind::Word)
    }

    fn is_name_before_a_wildcard(&self, after: Option<&Node<'_>>) -> bool {
        self.is_word()
            && self.text.starts_with("--")
            && self.text.ends_with('-')
            && after.is_none_or(|after| !after.glued)
    }

    fn is_mixin_call(&self) -> bool {
        self.is_function() && self.text.starts_with(['.', '#'])
    }

    fn is_word_of(&self, words: &[&str]) -> bool {
        self.is_word() && words.contains(&self.text)
    }

    /// `\5FAE x`: one word, and two for Prettier.
    fn has_a_space_behind_an_escape(&self) -> bool {
        matches!(self.kind, Kind::Word | Kind::Number { .. })
            && memchr::memchr_iter(b' ', self.text.as_bytes())
                .any(|space| ends_with_an_escape(&self.text.as_bytes()[..space]))
    }

    fn is_any_word(&self) -> bool {
        matches!(self.kind, Kind::Word | Kind::AtWord)
    }

    fn is_function(&self) -> bool {
        matches!(self.kind, Kind::Function(_))
    }

    fn is_operator(&self, operator: &str) -> bool {
        matches!(self.kind, Kind::Operator) && self.text == operator
    }

    fn is_math(&self) -> bool {
        matches!(self.kind, Kind::Operator)
    }

    fn is_paren(&self) -> bool {
        matches!(self.kind, Kind::Paren { .. })
    }

    fn is_wrapped(&self) -> bool {
        matches!(self.kind, Kind::Paren { is_open: true, .. })
    }

    fn is_colon(&self) -> bool {
        matches!(self.kind, Kind::Colon)
    }

    fn is_comment(&self) -> bool {
        matches!(self.kind, Kind::Comment { .. })
    }

    fn after_comments(&self) -> &'a [Node<'a>] {
        let children = self.children();
        let first = children.iter().position(|child| !child.is_comment()).unwrap_or(0);
        &children[first..]
    }

    fn is_pair(&self) -> bool {
        matches!(self.kind, Kind::Group(_))
            && self.after_comments().get(1).is_some_and(Node::is_colon)
    }

    fn holds_a_colon(&self) -> bool {
        let mut parts = self.children().iter().filter(|part| !part.is_comment());
        parts.nth(1).is_some_and(Node::is_colon)
    }

    fn is_map(&self) -> bool {
        matches!(&self.kind, Kind::Paren { groups, .. } if groups.first().is_some_and(Node::is_pair))
    }

    fn children(&self) -> &'a [Node<'a>] {
        match self.kind {
            Kind::Paren { groups, .. } | Kind::Group(groups) => groups,
            _ => &[],
        }
    }

    fn is_hash(&self) -> bool {
        self.is_word_of(&["#"])
    }
}

#[derive(Clone, Copy)]
struct Call<'a> {
    text: &'a str,
    start: u32,
    glued: bool,
}

struct Frame<'a> {
    open: u32,
    groups: usize,
    list: usize,
    call: Option<Call<'a>>,
}

struct Parser<'a, 't> {
    source: &'a str,
    allocator: &'a Allocator,
    tokens: &'t [Token],
    position: usize,
    nodes: SmallVec<[Node<'a>; 16]>,
    frames: SmallVec<[Frame<'a>; 4]>,
    follows_operator: bool,
    has_space: bool,
    variant: CssVariant,
    scope: AtRuleScope,
}

impl<'a> Parser<'a, '_> {
    fn kind_at(&self, position: usize) -> Option<TokenKind> {
        self.tokens.get(position).map(|token| token.kind)
    }

    fn push(&mut self, kind: Kind<'a>, text: &'a str, start: u32, end: u32) {
        let glued = !std::mem::take(&mut self.has_space);
        self.follows_operator = matches!(kind, Kind::Operator);
        self.nodes.push(Node { kind, text, start, end, glued });
    }

    fn push_token(&mut self, kind: Kind<'a>) {
        let token = self.tokens[self.position];
        self.push(kind, token.text(self.source), token.start, token.end);
        self.position += 1;
    }

    fn run(&mut self) -> Option<Node<'a>> {
        while let Some(kind) = self.kind_at(self.position) {
            match kind {
                TokenKind::Space => {
                    let next = self.kind_at(self.position + 1);
                    self.has_space |= !matches!(next, None | Some(TokenKind::Close));
                    self.position += 1;
                }
                TokenKind::Colon => self.push_token(Kind::Colon),
                TokenKind::Comma => {
                    if self.is_only_entry_missing() {
                        return None;
                    }
                    if !self.is_before_last_comment() {
                        self.flatten()?;
                    }
                    self.follows_operator = false;
                    self.has_space = false;
                    self.position += 1;
                }
                TokenKind::Str => self.push_token(Kind::Str),
                TokenKind::Comment => {
                    let start = self.tokens[self.position].start as usize;
                    let is_line = self.source.as_bytes().get(start + 1) == Some(&b'/');
                    self.push_token(Kind::Comment { is_line });
                }
                TokenKind::UnicodeRange => self.push_token(Kind::Plain),
                TokenKind::Open => self.open(None),
                TokenKind::Close => self.close()?,
                TokenKind::Operator => self.operator()?,
                TokenKind::AtWord | TokenKind::Word | TokenKind::Other => self.word()?,
            }
        }
        if self.frames.len() != 1 {
            return None;
        }
        if self.frames[0].list < self.nodes.len() {
            self.flatten()?;
        }
        if self.nodes.len() == 1 {
            return self.nodes.pop();
        }
        let groups = self.allocator.alloc_slice_copy(&self.nodes);
        let (start, end) = (groups.first()?.start, groups.last()?.end);
        Some(Node {
            kind: Kind::Paren { is_open: false, groups },
            text: "",
            start,
            end,
            glued: false,
        })
    }

    fn flatten(&mut self) -> Option<()> {
        let list = self.frames.last()?.list;
        if self.nodes.len() != list + 1 {
            let nodes: &'a [Node<'a>] = self.allocator.alloc_slice_copy(&self.nodes[list..]);
            self.nodes.truncate(list);
            let start = nodes.first().map_or(0, |node| node.start);
            let end = nodes.last().map_or(0, |node| node.end);
            self.nodes.push(Node { kind: Kind::Group(nodes), text: "", start, end, glued: false });
        }
        self.frames.last_mut()?.list = self.nodes.len();
        Some(())
    }

    fn is_only_entry_missing(&self) -> bool {
        self.frames.last().is_some_and(|frame| frame.groups == self.nodes.len())
            && self.tokens[self.position + 1..]
                .iter()
                .find(|token| token.kind != TokenKind::Space)
                .is_some_and(|token| token.kind == TokenKind::Close)
    }

    fn is_before_last_comment(&self) -> bool {
        let mut rest = (self.position + 1..self.tokens.len())
            .filter(|&at| self.tokens[at].kind != TokenKind::Space);
        let is_comment = rest.next().is_some_and(|at| self.tokens[at].kind == TokenKind::Comment);
        is_comment
            && rest.next().is_some_and(|at| self.tokens[at].kind == TokenKind::Close)
            && match self.frames.last() {
                Some(Frame { call: Some(_), .. }) => true,
                _ => {
                    self.frames.len() == 2
                        && rest.all(|at| self.tokens[at].kind == TokenKind::Comma)
                }
            }
    }

    fn operator(&mut self) -> Option<()> {
        let token = self.tokens[self.position];
        if self.is_sign_after_a_word(token) {
            if self.has_space {
                return self.word();
            }
            if self.variant == CssVariant::Css
                || self.nodes.last().is_some_and(|node| !node.is_function())
            {
                return None;
            }
        }
        if self.follows_operator
            && token.text(self.source) != "*"
            && token.text(self.source) != "/"
            && self.kind_at(self.position + 1)? == TokenKind::Word
        {
            self.word()
        } else {
            self.push_token(Kind::Operator);
            Some(())
        }
    }

    fn is_sign_after_a_word(&self, token: Token) -> bool {
        self.variant != CssVariant::Scss
            && !self.follows_operator
            && token.text(self.source) == "+"
            && self
                .source
                .as_bytes()
                .get(token.end as usize)
                .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.')
            && self.frames.last().is_some_and(|frame| frame.list < self.nodes.len())
            && self.nodes.last().is_some_and(|node| node.is_any_word() || node.is_function())
            && !self
                .frames
                .iter()
                .any(|frame| frame.call.is_some_and(|call| call.text.eq_ignore_ascii_case("calc")))
    }

    fn open(&mut self, call: Option<Call<'a>>) {
        self.has_space = false;
        self.follows_operator = false;
        let length = self.nodes.len();
        let open = self.tokens[self.position].start;
        self.frames.push(Frame { open, groups: length, list: length, call });
        self.position += 1;
    }

    fn close(&mut self) -> Option<()> {
        let end = self.tokens[self.position].end;
        self.position += 1;
        self.has_space = false;
        self.follows_operator = false;
        if self.frames.last()?.list < self.nodes.len() {
            self.flatten()?;
        }
        let frame = self.frames.pop()?;
        if self.frames.is_empty() {
            return None;
        }
        let nodes = &self.nodes[frame.groups..];
        let is_url = frame.call.is_some_and(|call| call.text == "url");
        let groups: &'a [Node<'a>] = if is_url && self.is_raw_url(nodes) {
            let (start, end) = (frame.open + 1, end - 1);
            let text = trim(&self.source[start as usize..end as usize]);
            self.allocator.alloc_slice_copy(&[Node {
                kind: Kind::Plain,
                text,
                start,
                end,
                glued: true,
            }])
        } else if frame.call.is_some_and(|call| call.text.eq_ignore_ascii_case("url"))
            && nodes.iter().any(is_split_by_spaces)
        {
            return None;
        } else {
            self.allocator.alloc_slice_copy(nodes)
        };
        self.nodes.truncate(frame.groups);
        let paren = Node {
            kind: Kind::Paren { is_open: true, groups },
            text: "",
            start: frame.open,
            end,
            glued: false,
        };
        self.nodes.push(match frame.call {
            None => paren,
            Some(call) => Node {
                kind: Kind::Function(self.allocator.alloc(paren)),
                text: call.text,
                start: call.start,
                end,
                glued: call.glued,
            },
        });
        Some(())
    }

    fn word(&mut self) -> Option<()> {
        let first = self.tokens[self.position];
        if first.kind != TokenKind::Other {
            while self.kind_at(self.position + 1) == Some(TokenKind::Word) {
                self.position += 1;
            }
        }
        let last = self.tokens[self.position];
        let word = &self.source[first.start as usize..last.end as usize];
        let is_number = number_length(last.text(self.source)) > 0;
        let is_condition = self.scope == AtRuleScope::Supports
            && self.position > 0
            && ["not", "and", "or"].iter().any(|name| word.eq_ignore_ascii_case(name));
        let is_call =
            !is_number && !is_condition && self.kind_at(self.position + 1) == Some(TokenKind::Open);
        if self.scope == AtRuleScope::Supports && word == "selector" {
            let gap = self.tokens[self.position + 1..]
                .iter()
                .take_while(|token| matches!(token.kind, TokenKind::Space | TokenKind::Comment))
                .count();
            let open = self.position + 1 + gap;
            if gap > 0 && self.kind_at(open) == Some(TokenKind::Open) {
                self.push(Kind::Word, word, first.start, last.end);
                self.position += 1;
                while self.position < open {
                    if self.kind_at(self.position) == Some(TokenKind::Comment) {
                        let comment = self.tokens[self.position].text(self.source);
                        self.push_token(Kind::Comment { is_line: comment.starts_with("//") });
                    } else {
                        self.has_space = true;
                        self.position += 1;
                    }
                }
                self.open(None);
                return self.selector(true);
            }
        }
        let mut from = 0;
        while from < word.len() {
            let to = if first.kind == TokenKind::AtWord {
                word.as_bytes()[from + 1..]
                    .iter()
                    .position(|&byte| byte == b'@')
                    .map_or(word.len(), |at| from + 1 + at)
            } else {
                word.len()
            };
            let piece = &word[from..to];
            let (start, end) = (first.start + offset(from), first.start + offset(to));
            if let Some(name) = piece.strip_prefix('@') {
                self.push(Kind::AtWord, name, start, end);
            } else if is_number {
                if self.kind_at(self.position + 1) == Some(TokenKind::Open)
                    && !piece.ends_with("==")
                {
                    return None;
                }
                let mut split = number_length(piece);
                if self.variant == CssVariant::Scss
                    && piece[split..] == *".."
                    && piece[..split].ends_with('.')
                {
                    split -= 1;
                }
                if piece[..split].ends_with('.')
                    && piece[split..].starts_with('.')
                    && self.variant != CssVariant::Scss
                {
                    return None;
                }
                self.push(Kind::Number { split: offset(split) }, piece, start, end);
            } else if is_call {
                if to < word.len() {
                    return None;
                }
                let glued = !std::mem::take(&mut self.has_space);
                self.position += 1;
                self.open(Some(Call { text: piece, start, glued }));
                return if piece == "selector" { self.selector(false) } else { Some(()) };
            } else {
                self.push(Kind::Word, piece, start, end);
            }
            from = to;
        }
        self.position += 1;
        Some(())
    }

    fn selector(&mut self, is_kept: bool) -> Option<()> {
        let mut depth = 0usize;
        let mut comments = 0;
        let mut ends_with_line_comment = false;
        let from = self.tokens.get(self.position)?.start;
        loop {
            let kind = self.kind_at(self.position)?;
            if kind == TokenKind::Comment {
                comments += 1;
                let comment = self.tokens[self.position].text(self.source);
                ends_with_line_comment = comment.starts_with("//");
            } else if kind != TokenKind::Space && (kind != TokenKind::Close || depth > 0) {
                ends_with_line_comment = false;
            }
            match kind {
                TokenKind::Open => depth += 1,
                TokenKind::Close if depth == 0 => break,
                TokenKind::Close => depth -= 1,
                _ => {}
            }
            self.position += 1;
        }
        let to = self.tokens.get(self.position)?.start;
        let selector = trim(&self.source[from as usize..to as usize]);
        if ends_with_line_comment {
            return None;
        }
        if is_kept || comments > 0 {
            self.push(Kind::Verbatim { comments }, selector, from, to);
            return Some(());
        }
        let selectors = selector_text::parse(selector, self.allocator)?;
        self.push(Kind::Selector(selectors), selector, from, to);
        Some(())
    }

    fn is_raw_url(&self, groups: &[Node<'a>]) -> bool {
        let mut previous: Option<&Node<'a>> = None;
        let mut has_value = false;
        let mut starts_with_variable = None;
        for node in groups.iter().flat_map(|group| match group.kind {
            Kind::Group(nodes) => nodes,
            _ => std::slice::from_ref(group),
        }) {
            if node.is_word_of(&["{"])
                && previous
                    .is_some_and(|previous| previous.is_word() && previous.text.ends_with('#'))
            {
                return true;
            }
            has_value |= matches!(node.kind, Kind::Str) || node.is_function();
            starts_with_variable.get_or_insert(
                self.variant == CssVariant::Scss && node.is_word() && node.text.starts_with('$'),
            );
            previous = Some(node);
        }
        !has_value && starts_with_variable != Some(true)
    }
}

fn is_split_by_spaces(node: &Node<'_>) -> bool {
    let nodes = node.children();
    matches!(node.kind, Kind::Group(_))
        && nodes.windows(2).any(|pair| {
            pair[0].end != pair[1].start && !pair.iter().any(|node| node.is_operator("+"))
        })
        || nodes.iter().any(is_split_by_spaces)
}

fn parse<'a>(
    source: &'a str,
    variant: CssVariant,
    scope: AtRuleScope,
    allocator: &'a Allocator,
) -> Option<Node<'a>> {
    let mut tokens = SmallVec::new();
    tokenize(source, variant, &mut tokens)?;
    if tokens.is_empty() {
        return None;
    }
    let mut frames = SmallVec::new();
    frames.push(Frame { open: 0, groups: 0, list: 0, call: None });
    let mut parser = Parser {
        source,
        allocator,
        tokens: &tokens,
        position: 0,
        nodes: SmallVec::new(),
        frames,
        follows_operator: true,
        has_space: false,
        variant,
        scope,
    };
    parser.run()
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum AtRuleScope {
    #[default]
    None,
    Control,
    Forward,
    Import,
    Namespace,
    Supports,
    Utility,
    Other,
}

impl AtRuleScope {
    pub fn of(name: &str, scss: bool) -> Self {
        match name {
            "if" | "else" | "for" | "each" | "while" if scss => Self::Control,
            _ if name.eq_ignore_ascii_case("forward") => Self::Forward,
            _ if name.eq_ignore_ascii_case("import") => Self::Import,
            _ if name.eq_ignore_ascii_case("namespace") => Self::Namespace,
            _ if name.eq_ignore_ascii_case("supports") => Self::Supports,
            _ if name.eq_ignore_ascii_case("utility") => Self::Utility,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Declaration,
    LessVariable,
    AtRule,
}

const IMPORTANT_TAIL_WIDTH: u32 = 12;

#[derive(Clone, Copy)]
struct ValueRoot<'a> {
    source: &'a str,
    place: Place,
    scope: AtRuleScope,
    property: Option<&'a str>,
    tail: u32,
}

impl ValueRoot<'_> {
    fn keeps_last_comma(&self, variant: CssVariant) -> bool {
        variant == CssVariant::Css || self.property.is_some_and(|name| name.starts_with("--"))
    }

    fn is_grid(&self) -> bool {
        self.property.is_some_and(|name| name == "grid" || name.starts_with("grid-template"))
    }
}

struct Above<'b, 'a> {
    node: &'b Node<'a>,
    up: Option<&'b Above<'b, 'a>>,
    has_math: OnceCell<bool>,
}

impl<'b, 'a> Above<'b, 'a> {
    fn new(node: &'b Node<'a>, up: Option<&'b Above<'b, 'a>>) -> Self {
        Self { node, up, has_math: OnceCell::new() }
    }

    fn has_math(&self) -> bool {
        *self.has_math.get_or_init(|| self.node.children().iter().any(Node::is_math))
    }

    fn grandparent(&self) -> Option<&'b Node<'a>> {
        self.up.map(|above| above.node)
    }

    fn function_name(&self) -> Option<&'a str> {
        let mut above = Some(self);
        while let Some(current) = above {
            if current.node.is_function() {
                return Some(current.node.text);
            }
            above = current.up;
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Separator {
    Line,
    DedentedLine,
    Hard,
    DedentedHard,
    Soft,
}

#[derive(Clone, Copy)]
enum Item {
    Node(usize),
    Raw(usize),
    Space,
    EscapeEnd,
    Line,
}

#[derive(Default)]
struct Entries {
    items: SmallVec<[Item; 24]>,
    starts: SmallVec<[(usize, Option<Separator>); 12]>,
    head: Option<usize>,
}

impl Entries {
    fn new() -> Self {
        Self { items: SmallVec::new(), starts: smallvec![(0, None)], head: None }
    }

    fn separate(&mut self, separator: Separator) {
        self.starts.push((self.items.len(), Some(separator)));
    }
}

fn is_color_function(name: &str) -> bool {
    [
        "red",
        "green",
        "blue",
        "alpha",
        "a",
        "rgb",
        "hue",
        "h",
        "saturation",
        "s",
        "lightness",
        "l",
        "whiteness",
        "w",
        "blackness",
        "b",
        "tint",
        "shade",
        "blend",
        "blenda",
        "contrast",
        "hsl",
        "hsla",
        "hwb",
        "hwba",
    ]
    .iter()
    .any(|known| name.eq_ignore_ascii_case(known))
}

fn divides_a_number(node: Option<&Node<'_>>) -> bool {
    let Some(node) = node else {
        return false;
    };
    match node.kind {
        Kind::Number { .. } => true,
        Kind::Function(_) => {
            node.text.starts_with("--")
                || ["var", "calc", "min", "max", "clamp"]
                    .iter()
                    .any(|name| node.text.eq_ignore_ascii_case(name))
        }
        _ => false,
    }
}

fn starts_on_another_line(source: &str, node: &Node<'_>, next: &Node<'_>) -> bool {
    let from = if matches!(node.kind, Kind::Str) { node.end } else { start_of(source, node).1 };
    let to = start_of(source, next).1;
    source
        .as_bytes()
        .get(from.min(to) as usize..from.max(to) as usize)
        .is_some_and(|between| between.contains(&b'\n'))
}

fn start_of(source: &str, node: &Node<'_>) -> (u32, u32) {
    match node.kind {
        Kind::Operator if matches!(node.text, "+" | "-" | "*" | "/") => {
            let before = &source.as_bytes()[..node.start as usize];
            let line = memchr::memchr_iter(b'\n', before).count() + 1;
            (offset(line), node.start)
        }
        Kind::Group(children) | Kind::Paren { groups: children, .. } => children
            .iter()
            .map(|child| start_of(source, child))
            .chain([(node.start, node.start)])
            .min()
            .unwrap_or((node.start, node.start)),
        _ => (node.start, node.start),
    }
}

fn starts_at_an_operator(node: &Node<'_>) -> bool {
    fn holds_an_operator(node: &Node<'_>) -> bool {
        match node.kind {
            Kind::Operator => matches!(node.text, "+" | "-" | "*" | "/"),
            Kind::Group(children) | Kind::Paren { groups: children, .. } => {
                children.iter().any(holds_an_operator)
            }
            _ => false,
        }
    }
    // Prettier compares the line of the operator, the second one, with the place of the parenthesis
    matches!(node.kind, Kind::Paren { .. }) && node.start > 2 && holds_an_operator(node)
}

fn skip(bytes: &[u8], from: usize, set: &[u8]) -> usize {
    let mut i = from;
    while bytes.get(i).is_some_and(|byte| set.contains(byte)) {
        i += 1;
    }
    i
}

fn is_next_line_empty(source: &str, from: u32) -> bool {
    let bytes = source.as_bytes();
    let mut line = from as usize;
    loop {
        line = skip(bytes, line, b",; \t");
        match (bytes.get(line), bytes.get(line + 1)) {
            (Some(b'/'), Some(b'*')) => {
                let Some(length) = source[line + 2..].find("*/") else {
                    return false;
                };
                line += length + 4;
            }
            (Some(b'/'), Some(b'/')) => {
                line = scan(bytes, line, &LINE_END);
                break;
            }
            _ => break,
        }
    }
    let rest = match bytes.get(line) {
        Some(b'\n') => line + 1,
        Some(b'\r') if bytes.get(line + 1) == Some(&b'\n') => line + 2,
        _ => return false,
    };
    matches!(bytes.get(skip(bytes, rest, b" \t")), Some(b'\n' | b'\r'))
}

fn is_followed_by_comma(source: &str, from: u32) -> bool {
    let bytes = source.as_bytes();
    let mut at = from as usize;
    loop {
        at = skip(bytes, at, b" \t\r\n");
        let Some(rest) = source.get(at..) else {
            return false;
        };
        let end = if rest.starts_with("/*") { "*/" } else { "\n" };
        if !rest.starts_with("/*") && !rest.starts_with("//") {
            return rest.starts_with(',');
        }
        let Some(length) = rest.find(end) else {
            return false;
        };
        at += length + end.len();
    }
}

fn write_node<'a>(
    node: &Node<'a>,
    above: Option<&Above<'_, 'a>>,
    root: ValueRoot<'a>,
    is_block_pair: bool,
    f: &mut CssFormatter<'_, 'a>,
) {
    match node.kind {
        Kind::Word => write_word(node.text, f),
        Kind::AtWord => {
            write!(f, "@");
            if !node.text.is_empty() {
                write!(f, text(node.text));
            }
        }
        Kind::Number { split } => {
            let split = split as usize;
            write_number(node.text, split, f);
            if split > 0
                && node.text[..split].ends_with('.')
                && f.options().variant == CssVariant::Less
                && root.source.as_bytes().get(node.start as usize + split) == Some(&b'/')
            {
                write!(f, ".");
            }
        }
        Kind::Str => value::write_str_raw(node.text, f),
        Kind::Selector(selectors) => {
            selector_text::write_parsed_list(selectors, SelectorListStyle::Hard, f);
        }
        Kind::Comment { is_line } => {
            let comment = format_with(|f: &mut CssFormatter<'_, '_>| {
                write_whole_text(node.text.trim_ascii_end(), f);
            });
            if is_line {
                write!(f, line_suffix(&comment));
            } else {
                write!(f, comment);
            }
        }
        Kind::Verbatim { .. } => write!(f, text(node.text)),
        Kind::Colon => {
            let is_tight = above.is_some_and(|above| {
                above.function_name().is_some_and(|name| name.eq_ignore_ascii_case("url"))
            });
            if is_tight {
                write!(f, ":");
            } else {
                write!(
                    f,
                    group(&format_with(|f: &mut CssFormatter<'_, 'a>| {
                        write!(f, [":", soft_line_break_or_space()]);
                    }))
                );
            }
        }
        Kind::Operator | Kind::Plain => {
            if !node.text.is_empty() {
                write!(f, text(node.text));
            }
        }
        Kind::Function(arguments) => {
            write!(f, text(node.text));
            if root.scope == AtRuleScope::Supports
                && ["not", "and", "or"].iter().any(|word| node.text.eq_ignore_ascii_case(word))
            {
                write!(f, space());
            }
            let above = Above::new(node, above);
            write_node(arguments, Some(&above), root, false, f);
        }
        Kind::Group(groups) => write_group(node, groups, above, root, is_block_pair, f),
        Kind::Paren { is_open: true, groups } => write_paren(node, groups, above, root, f),
        Kind::Paren { groups, .. } => write_list(node, groups, root, f),
    }
}

fn write_word<'a>(word: &'a str, f: &mut CssFormatter<'_, 'a>) {
    let is_lowered = match word.as_bytes().first() {
        Some(b'#') => {
            matches!(word.len(), 4 | 5 | 7 | 9)
                && word.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
        }
        Some(b'i' | b'I' | b'u' | b'U' | b'r' | b'R') => value::is_wide_keyword(word),
        _ => false,
    };
    if is_lowered && word.bytes().any(|byte| byte.is_ascii_uppercase()) {
        let lower = word.cow_to_ascii_lowercase();
        write!(f, text(arena_cow_str(&lower, f)));
    } else {
        write!(f, text(word));
    }
}

fn write_number<'a>(number: &'a str, split: usize, f: &mut CssFormatter<'_, 'a>) {
    let (digits, unit) = number.split_at(split);
    if unit.starts_with('.') {
        write!(f, text(number));
        return;
    }
    let is_whole = digits.bytes().all(|byte| byte.is_ascii_digit());
    if is_whole && matches!(unit, "" | "%" | "px" | "em" | "rem" | "s" | "ms" | "vh" | "vw" | "fr")
    {
        write!(f, text(number));
        return;
    }
    if is_whole {
        if !digits.is_empty() {
            write!(f, text(digits));
        }
    } else {
        let printed = value::print_css_number(digits);
        write!(f, text(arena_cow_str(&printed, f)));
    }
    if !unit.is_empty() {
        value::print_unit(unit, f);
    }
}

fn is_single(source: &str) -> bool {
    let bytes = source.as_bytes();
    let first = match bytes {
        [b'-', second, ..] => *second,
        [first, ..] => *first,
        [] => return false,
    };
    if first.is_ascii_digit() || first == b'.' {
        let unit = &bytes[number_length(source)..];
        return unit.len() < bytes.len()
            && (unit == b"%" || unit.iter().all(u8::is_ascii_alphabetic));
    }
    (first.is_ascii_alphabetic()
        || first == b'-'
        || matches!(bytes[0], b'#' | b'$') && bytes.len() > 1)
        && bytes[1..].iter().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn write_single<'a>(source: &'a str, f: &mut CssFormatter<'_, 'a>) {
    let split = number_length(source);
    if split > 0 {
        write_number(source, split, f);
    } else {
        write_word(source, f);
    }
}

fn has_no_comment_before(end: u32, f: &CssFormatter<'_, '_>) -> bool {
    f.context().comments().peek().is_none_or(|comment| comment.span.end > end)
}

fn write_list<'a>(
    node: &Node<'a>,
    groups: &[Node<'a>],
    root: ValueRoot<'a>,
    f: &mut CssFormatter<'_, 'a>,
) {
    let above = Above::new(node, None);
    let is_hard = groups
        .iter()
        .any(|group| matches!(group.kind, Kind::Group(_)) || group.has_a_space_behind_an_escape())
        && match root.place {
            Place::Declaration => !root.property.is_some_and(|name| name.starts_with("--")),
            Place::LessVariable => true,
            Place::AtRule => false,
        };
    let entry = |i: usize| {
        let above = &above;
        format_with(move |f: &mut CssFormatter<'_, 'a>| {
            write_node(&groups[i], Some(above), root, false, f);
            if i + 1 < groups.len() {
                write!(f, ",");
            }
        })
    };
    if is_hard {
        let body = format_with(|f: &mut CssFormatter<'_, 'a>| {
            for i in 0..groups.len() {
                write!(f, [hard_line_break(), entry(i)]);
            }
        });
        write!(f, indent(&body));
        return;
    }
    let body = format_with(|f: &mut CssFormatter<'_, 'a>| {
        if root.place == Place::Declaration {
            write!(f, soft_line_break());
        }
        let mut filler = f.fill();
        for i in 0..groups.len() {
            filler.entry(&soft_line_break_or_space(), &entry(i));
        }
        filler.finish();
    });
    write!(f, group(&indent(&body)));
}

fn is_map_item(
    node: &Node<'_>,
    above: Option<&Above<'_, '_>>,
    root: ValueRoot<'_>,
    scss: bool,
) -> bool {
    if !scss {
        return false;
    }
    let groups = node.children();
    if groups.is_empty() || groups.len() == 1 && !matches!(groups[0].kind, Kind::Group(_)) {
        return false;
    }
    let parent = above.map(|above| above.node);
    if parent.is_some_and(|parent| parent.is_function() && parent.text == "if") {
        return false;
    }
    let grandparent = above.and_then(Above::grandparent);
    let in_map = grandparent.is_some_and(Node::is_map);
    if !node.is_map() && !in_map {
        return false;
    }
    if root.property.is_some_and(|name| name.starts_with('$')) {
        return true;
    }
    if in_map {
        return above.is_some_and(|above| !above.node.is_function() && !above.has_math());
    }
    grandparent.is_some_and(Node::is_function)
}

fn position_in(parent: &Node<'_>, node: &Node<'_>) -> Option<usize> {
    parent.children().element_offset(node)
}

fn write_paren<'a>(
    node: &Node<'a>,
    groups: &[Node<'a>],
    above: Option<&Above<'_, 'a>>,
    root: ValueRoot<'a>,
    f: &mut CssFormatter<'_, 'a>,
) {
    let scss = f.options().variant == CssVariant::Scss;
    let parent = above.map(|above| above.node);
    let here = Above::new(node, above);
    let is_url = parent
        .is_some_and(|parent| parent.is_function() && parent.text.eq_ignore_ascii_case("url"));
    if is_url
        && match groups {
            [_] => true,
            [first, ..] => first.children().first().is_some_and(|word| {
                matches!(first.kind, Kind::Group(_))
                    && word.is_word()
                    && word.text.starts_with("data:")
            }),
            [] => false,
        }
    {
        write!(f, "(");
        for (i, group) in groups.iter().enumerate() {
            if i > 0 {
                write!(f, ",");
            }
            write_node(group, Some(&here), root, false, f);
        }
        write!(f, ")");
        return;
    }

    let position = parent
        .filter(|parent| matches!(parent.kind, Kind::Group(_)))
        .and_then(|parent| Some((parent, position_in(parent, node)?)));
    let is_key = position.is_some_and(|(parent, position)| {
        parent.is_pair() && parent.children().get(position + 1).is_some_and(Node::is_colon)
    });
    let is_configuration = groups.iter().all(|group| matches!(group.kind, Kind::Group(_)))
        && position.is_some_and(|(parent, position)| {
            position > 0 && parent.children()[position - 1].is_word_of(&["with"])
        });
    let is_item = is_map_item(node, above, root, scss);
    let should_break = is_configuration || is_item && !is_key;
    let is_dedented = is_configuration || is_key;
    let has_one_entry =
        groups.len() == 1 && !groups[0].holds_a_colon() && !parent.is_some_and(Node::is_function);
    let is_last_in_container = parent.is_none_or(Node::is_function)
        || above.is_some_and(|above| {
            above.up.is_none()
                && above.node.children().last().is_some_and(|last| last.end == node.end)
        });
    let last_entry = match groups.last() {
        Some(Node { kind: Kind::Group(children), .. }) => *children,
        Some(comment) if comment.is_comment() => std::slice::from_ref(comment),
        _ => &[],
    };
    let closing_comment = last_entry.split_last().filter(|(last, rest)| {
        matches!(last.kind, Kind::Comment { is_line: true }) && !rest.iter().all(Node::is_comment)
    });
    let comment = closing_comment.map_or("", |(comment, _)| comment.text.trim_ascii_end());
    let should_break = should_break
        || closing_comment.is_some()
        || matches!(groups.last().map(|group| &group.kind), Some(Kind::Comment { is_line: true }));
    let here = &here;
    let body = format_with(move |f: &mut CssFormatter<'_, 'a>| {
        if groups.is_empty() {
            write!(f, if_group_breaks(&empty_line().without_expand_parent()));
            return;
        }
        write!(f, soft_line_break());
        for (i, group) in groups.iter().enumerate() {
            if i > 0 {
                write!(f, soft_line_break_or_space());
            }
            let is_block_pair = root.scope != AtRuleScope::Control
                && group.is_pair()
                && matches!(group.after_comments(), [key, _, value, ..] if !key.is_paren() && value.is_paren());
            let closing_comment = closing_comment.filter(|_| i + 1 == groups.len());
            match closing_comment {
                None => write_node(group, Some(here), root, is_block_pair, f),
                Some((_, [value])) => write_node(value, Some(here), root, false, f),
                Some((_, rest)) => {
                    let children = f.allocator().alloc_slice_copy(rest);
                    let entry = Node { kind: Kind::Group(children), ..*group };
                    write_node(&entry, Some(here), root, is_block_pair, f);
                }
            }
            if i + 1 < groups.len() {
                write!(f, ",");
                if group.children().last().is_some_and(|last| {
                    matches!(group.kind, Kind::Group(_))
                        && is_next_line_empty(root.source, last.end)
                }) {
                    write!(f, empty_line());
                }
                continue;
            }
            let keeps_comma = parent.is_some_and(|parent| {
                parent.is_function() && parent.text.eq_ignore_ascii_case("var")
            }) || scss && has_one_entry
                || root.keeps_last_comma(f.options().variant);
            let value_end = last_entry
                .iter()
                .rfind(|child| !child.is_comment())
                .map_or(group.end, |child| child.end);
            if keeps_comma && is_followed_by_comma(root.source, value_end) {
                write!(f, ",");
            } else if is_item && !has_one_entry && f.options().allow_trailing_comma() {
                if closing_comment.is_some() && !is_last_in_container {
                    write!(f, [",", hard_line_break(), text(comment)]);
                    return;
                }
                if last_entry.is_empty() || !last_entry.iter().all(Node::is_comment) {
                    write!(f, if_group_breaks(&token(",")));
                }
            }
            if closing_comment.is_some() {
                let suffix = format_with(|f: &mut CssFormatter<'_, 'a>| {
                    write!(f, [space(), text(comment)]);
                });
                write!(f, line_suffix(&suffix));
            }
        }
    });
    let content = format_with(move |f: &mut CssFormatter<'_, 'a>| {
        write!(f, ["(", indent(&body), soft_line_break(), ")"]);
    });
    if is_dedented {
        write!(f, dedent(&group(&content).should_expand(should_break)));
    } else {
        write!(f, group(&content).should_expand(should_break));
    }
}

fn arrange<'a>(
    groups: &[Node<'a>],
    above: Option<&Above<'_, 'a>>,
    root: ValueRoot<'a>,
    is_block_pair: bool,
    variant: CssVariant,
) -> Entries {
    let scss = variant == CssVariant::Scss;
    let less = variant == CssVariant::Less;
    let is_control = root.scope == AtRuleScope::Control;
    let has_logic = is_control && groups.iter().any(|node| node.is_word_of(&["and", "or", "not"]));
    let is_grid = above.is_none() && root.is_grid();
    let function = above.and_then(Above::function_name).unwrap_or("");
    let in_url = function.eq_ignore_ascii_case("url");
    let in_calc = function.eq_ignore_ascii_case("calc");
    let in_type = function.eq_ignore_ascii_case("type");
    let in_if_branch = scss
        && above.is_some_and(|above| {
            above.node.is_paren()
                && above.grandparent().is_some_and(|node| node.is_function() && node.text == "if")
        });
    let is_color = above
        .and_then(Above::grandparent)
        .is_some_and(|node| node.is_function() && is_color_function(node.text));
    let mut entries = Entries::new();
    let mut in_string_interpolation = false;
    let mut breaks_grid = false;
    let leading_comments = groups.iter().take_while(|node| node.is_comment()).count();
    for (i, node) in groups.iter().enumerate() {
        let previous = i.checked_sub(1).and_then(|i| groups.get(i));
        entries.items.push(
            if in_string_interpolation && matches!(node.kind, Kind::Number { .. }) {
                Item::Raw(i)
            } else {
                Item::Node(i)
            },
        );
        let next = groups.get(i + 1);
        if in_url {
            if next.is_some_and(|next| next.is_operator("+")) || node.is_operator("+") {
                entries.items.push(Item::Space);
            }
            continue;
        }
        let Some(next) = next else {
            continue;
        };
        if root.scope == AtRuleScope::Forward
            && node.is_word()
            && groups[..i]
                .iter()
                .rfind(|before| !before.is_comment())
                .is_some_and(|before| before.is_word_of(&["as"]))
            && next.is_operator("*")
            || root.scope == AtRuleScope::Utility && node.is_word() && next.is_operator("*")
            || next.is_operator("*")
                && next.glued
                && node.is_name_before_a_wildcard(groups.get(i + 2))
            || in_if_branch && next.is_word_of(&[";"])
        {
            continue;
        }
        if matches!(node.kind, Kind::Str) {
            in_string_interpolation =
                opens_interpolation(node.text).unwrap_or(in_string_interpolation);
        }
        if in_string_interpolation
            || node.is_colon()
            || next.is_colon()
            || matches!(node.kind, Kind::AtWord)
                && (node.text.is_empty() || node.text.ends_with('['))
            || next.is_word() && next.text.starts_with(']')
            || node.value() == "~"
        {
            continue;
        }
        let is_dot_division = |number: &Node<'_>| {
            matches!(number.kind, Kind::Number { .. }) && number.text.ends_with('.')
        };
        if less
            && (matches!(node.kind, Kind::AtWord) && next.is_wrapped() && node.end == next.start
                || next.glued
                    && (next.is_operator("/") && is_dot_division(node)
                        || node.is_operator("/") && previous.is_some_and(is_dot_division)))
        {
            continue;
        }
        if less
            && (next.is_word_of(&["["])
                || next.glued && node.is_mixin_call() && next.text.starts_with('[')
                || node.is_word() && node.text.ends_with('[') && next.is_any_word()
                || node.is_any_word()
                    && node.text.ends_with("[$")
                    && matches!(next.kind, Kind::AtWord)
                || node.is_word_of(&["$"])
                    && previous.is_some_and(|previous| {
                        previous.is_any_word() && previous.text.ends_with('[')
                    })
                    && matches!(next.kind, Kind::AtWord))
        {
            continue;
        }
        let has_an_escape = !matches!(node.kind, Kind::Str) && node.value().contains('\\');
        if !next.glued
            && matches!(node.kind, Kind::Word | Kind::AtWord | Kind::Number { .. })
            && ends_with_an_escape(&root.source.as_bytes()[..node.end as usize])
            && root
                .source
                .as_bytes()
                .get(next.start as usize)
                .is_some_and(|byte| !value::ENDS_OF_AN_ESCAPE.contains(byte))
        {
            entries.items.push(if next.start > node.end + 1 {
                Item::EscapeEnd
            } else {
                Item::Space
            });
            continue;
        }
        let is_escaped_comma = matches!(next.kind, Kind::Str) && node.text.ends_with(',');
        if has_an_escape && next.glued && !next.is_math() && !next.is_comment() && !is_escaped_comma
            || node.is_hash()
            || node.is_word_of(&["{"])
            || next.is_word_of(&["}"])
            || next.is_word_of(&["{"]) && next.glued
            || node.is_word_of(&["}"]) && next.glued
            || node.value() == "--" && next.is_hash()
        {
            continue;
        }
        let would_open_a_comment =
            node.is_operator("/") && (next.is_operator("/") || next.is_comment());
        let is_math = node.is_math();
        let is_next_math = next.is_math();
        if (is_math && next.is_hash() || is_next_math && node.is_word_of(&["}"])) && next.glued
            || next.is_operator("+") && in_type && next.glued
            || previous.is_none() && node.is_operator("/") && !would_open_a_comment
            || in_calc
                && next.glued
                && [node, next].iter().any(|side| side.is_operator("+") || side.is_operator("-"))
        {
            continue;
        }
        if (scss || previous.is_none())
            && node.is_operator("-")
            && next.is_function()
            && node.end != next.start
        {
            entries.items.push(Item::Space);
            continue;
        }
        let after_next = groups.get(i + 2);
        let is_signed_channel = (node.is_operator("+") || node.is_operator("-"))
            && i == 0
            && (matches!(next.kind, Kind::Number { .. })
                || next.is_word() && next.text.len() > 1 && next.text.starts_with('#'))
            && is_color
            && !next.glued;
        let leads_to_word = after_next.is_some_and(|node| node.is_function() || node.is_any_word())
            || node.is_function()
            || node.is_any_word();
        let follows_word = next.is_function()
            || next.is_any_word()
            || previous.is_some_and(|node| node.is_function() || node.is_any_word());
        let is_tight = !(would_open_a_comment
            || next.is_operator("*")
            || node.is_operator("*")
            || in_calc
            || is_signed_channel)
            && (next.is_operator("/") && !leads_to_word
                || node.is_operator("/") && !follows_word
                || next.is_operator("+") && !leads_to_word
                || node.is_operator("+") && !follows_word
                || next.is_operator("-")
                || node.is_operator("-"))
            && (next.glued || is_math && previous.is_none_or(Node::is_math));
        let is_sign = |node: &Node<'_>| node.is_operator("+") || node.is_operator("-");
        let is_spaced = matches!(*entries.items, [.., Item::Space, Item::Node(_)] if node.glued);
        if less && is_sign(node) && is_sign(next) && is_spaced {
            entries.items.push(Item::Space);
            continue;
        }
        if is_sign(node) && next.glued && previous.is_some_and(|node| node.is_word_of(&["%"])) {
            continue;
        }
        if is_tight
            || (scss || less)
                && node.is_operator("-")
                && next.is_wrapped()
                && node.end == next.start
        {
            continue;
        }
        if matches!(node.kind, Kind::Comment { is_line: true }) {
            let is_entry = above.is_some_and(|above| above.node.is_paren());
            entries.separate(if is_entry && !is_block_pair {
                Separator::DedentedHard
            } else {
                Separator::Hard
            });
            continue;
        }
        let is_comparison = |node: &Node<'_>| node.is_word_of(&["==", "!=", "<", ">", "<=", ">="]);
        if is_control
            && (is_comparison(next)
                || has_logic && is_comparison(node)
                || next.is_word_of(&["and", "or", "not"])
                || node.is_word_of(&["in", "from", "through", "end"]))
            || root.scope == AtRuleScope::Namespace
        {
            entries.items.push(Item::Space);
            continue;
        }
        if is_grid {
            if starts_on_another_line(root.source, node, next) {
                breaks_grid = true;
                entries.separate(Separator::Hard);
            } else {
                entries.items.push(Item::Space);
            }
            continue;
        }
        if root.property.is_some_and(|name| name == "font" || name.starts_with("--"))
            && !would_open_a_comment
            && (next.is_operator("/") && next.glued && divides_a_number(Some(node))
                || node.is_operator("/") && node.glued && divides_a_number(previous))
        {
            continue;
        }
        if is_next_math {
            entries.items.push(Item::Space);
            continue;
        }
        if next.value() == "..." {
            continue;
        }
        if node.value() == "with" && next.is_wrapped() {
            entries.items.push(Item::Space);
            entries.head = Some(entries.items.len());
            continue;
        }
        let leads_the_entry =
            root.scope == AtRuleScope::None && !is_block_pair && i < leading_comments;
        entries.separate(if leads_the_entry { Separator::DedentedLine } else { Separator::Line });
    }
    if breaks_grid {
        entries.starts[0].1 = Some(Separator::Hard);
    }
    entries
}

#[derive(Default)]
struct FlatWidth {
    total: u32,
    before_break: Option<u32>,
    must_break: bool,
}

impl FlatWidth {
    fn add(&mut self, elements: &[FormatElement<'_>], indent_width: IndentWidth) {
        let mut hidden = 0u32;
        for element in elements {
            match element {
                FormatElement::Tag(Tag::StartConditionalContent(_)) => hidden += 1,
                FormatElement::Tag(Tag::EndConditionalContent) => hidden -= 1,
                _ if hidden > 0 => {}
                FormatElement::Space => self.total += 1,
                FormatElement::Token { text } | FormatElement::Text { text, .. } => {
                    self.total += text_width(text, indent_width);
                }
                FormatElement::Interned(elements) => self.add(elements, indent_width),
                FormatElement::Line(mode) => {
                    self.before_break.get_or_insert(self.total);
                    self.must_break |= !matches!(mode, LineMode::Soft | LineMode::SoftOrSpace);
                    self.total += u32::from(matches!(mode, LineMode::SoftOrSpace));
                }
                _ => {}
            }
        }
    }
}

struct GridLine<'w> {
    widths: &'w [FlatWidth],
    column: u32,
    nested: u32,
    tail: u32,
    line_width: u32,
}

impl GridLine<'_> {
    fn fits(&self) -> bool {
        let total: u32 = self.widths.iter().map(|width| width.total).sum();
        self.column + total <= self.line_width && !self.widths.iter().any(|width| width.must_break)
    }

    fn broken_after_a_line(&self) -> Option<usize> {
        let total: u32 = self.widths.iter().map(|width| width.total).sum();
        if self.column + total + self.tail <= self.line_width {
            return None;
        }
        self.widths.iter().position(|width| width.before_break.is_some())
    }

    fn broken(&self) -> Vec<usize> {
        let mut rest = self.tail;
        let mut rests = vec![0; self.widths.len()];
        for (i, width) in self.widths.iter().enumerate().rev() {
            rests[i] = rest;
            rest = width.before_break.unwrap_or(width.total + rest);
        }
        let mut column = self.column;
        let mut broken = Vec::new();
        for (i, width) in self.widths.iter().enumerate() {
            let fits = !width.must_break && column + width.total + rests[i] <= self.line_width;
            if fits || width.before_break.is_none() {
                column += width.total;
            } else {
                column = self.nested + 1;
                broken.push(i);
            }
        }
        broken
    }
}

fn settle_grid<'a>(
    entries: &mut Entries,
    node: &Node<'a>,
    groups: &[Node<'a>],
    root: ValueRoot<'a>,
    f: &mut CssFormatter<'_, 'a>,
) {
    let can_break = entries.items.windows(2).any(|pair| match *pair {
        [Item::Node(i), Item::Space] => {
            matches!(groups[i].kind, Kind::Function(_) | Kind::Paren { .. })
        }
        [Item::Space, Item::Node(i)] => starts_at_an_operator(&groups[i]),
        _ => false,
    });
    if !can_break {
        return;
    }
    let options = *f.options();
    let indent = u32::from(options.indent_width.value());
    let line_width = u32::from(options.line_width.value());
    let depth = f.context().block_depth().get();
    let nested = (depth + 1) * indent;
    let here = Above::new(node, None);
    let widths: Vec<FlatWidth> = entries
        .items
        .iter()
        .map(|item| {
            let mut width = FlatWidth::default();
            match *item {
                Item::EscapeEnd => width.total = 2,
                Item::Space | Item::Line => width.total = 1,
                Item::Raw(i) => width.total = text_width(groups[i].text, options.indent_width),
                Item::Node(i) => {
                    let node = format_with(|f: &mut CssFormatter<'_, 'a>| {
                        write_node(&groups[i], Some(&here), root, false, f);
                    });
                    if let Some(element) = f.intern(&node) {
                        width.add(&[element], options.indent_width);
                    }
                }
            }
            width
        })
        .collect();
    let mut is_start = vec![false; widths.len()];
    for &(start, _) in &entries.starts[1..] {
        if let Some(start) = is_start.get_mut(start) {
            *start = true;
        }
    }
    let name = root.property.map_or(0, |name| text_width(name, options.indent_width));
    let mut follows_break = vec![false; widths.len()];
    let mut starts_on_its_own_line = entries.starts[0].1.is_some();
    loop {
        let known_breaks = follows_break.clone();
        let mut column = if starts_on_its_own_line { nested } else { depth * indent + name + 2 };
        let mut remeasures = starts_on_its_own_line;
        let mut from = 0;
        while from < widths.len() {
            let to = (from + 1..widths.len())
                .find(|&i| is_start[i] || known_breaks[i])
                .unwrap_or(widths.len());
            let tail = if to == widths.len() { root.tail } else { 0 };
            let line = GridLine { widths: &widths[from..to], column, nested, tail, line_width };
            let fits = line.fits();
            let broken = if !fits {
                line.broken()
            } else if remeasures {
                line.broken_after_a_line().into_iter().collect()
            } else {
                Vec::new()
            };
            for i in broken {
                if matches!(entries.items.get(from + i + 1), Some(Item::Space)) {
                    follows_break[from + i + 1] = true;
                }
                if i > 1
                    && matches!(entries.items[from + i - 1], Item::Space)
                    && matches!(entries.items[from + i], Item::Node(at) if starts_at_an_operator(&groups[at]))
                {
                    follows_break[from + i - 1] = true;
                }
            }
            remeasures = fits;
            column = nested;
            from = to + usize::from(known_breaks.get(to) == Some(&true));
        }
        if follows_break == known_breaks {
            break;
        }
        starts_on_its_own_line = true;
    }
    let may_be_indented = f.context().is_fragment();
    if !may_be_indented && !follows_break.contains(&true) {
        return;
    }
    let mut settled = Entries::new();
    settled.starts[0].1 =
        Some(if starts_on_its_own_line { Separator::Hard } else { Separator::Soft });
    let mut starts = entries.starts[1..].iter().peekable();
    for (i, &item) in entries.items.iter().enumerate() {
        while let Some(&(_, separator)) = starts.next_if(|(start, _)| *start == i) {
            settled.separate(separator.unwrap_or(Separator::Hard));
        }
        if follows_break[i] {
            settled.separate(Separator::Hard);
        } else if may_be_indented
            && matches!(item, Item::Space)
            && i.checked_sub(1).is_some_and(|before| widths[before].before_break.is_some())
        {
            settled.items.push(Item::Line);
        } else {
            settled.items.push(item);
        }
    }
    *entries = settled;
}

fn write_group<'a>(
    node: &Node<'a>,
    groups: &[Node<'a>],
    above: Option<&Above<'_, 'a>>,
    root: ValueRoot<'a>,
    is_block_pair: bool,
    f: &mut CssFormatter<'_, 'a>,
) {
    let mut entries = arrange(groups, above, root, is_block_pair, f.options().variant);
    if above.is_none() && root.is_grid() {
        settle_grid(&mut entries, node, groups, root, f);
    }
    let entries = &entries;
    let here = Above::new(node, above);
    let here = &here;
    let write_items = move |from: usize, to: usize, f: &mut CssFormatter<'_, 'a>| {
        for item in &entries.items[from..to] {
            match *item {
                Item::Node(i) => write_node(&groups[i], Some(here), root, false, f),
                Item::Raw(i) => write!(f, text(groups[i].text)),
                Item::Space => write!(f, space()),
                Item::EscapeEnd => write!(f, "  "),
                Item::Line => write!(f, group(&soft_line_break_or_space())),
            }
        }
    };
    let end_of =
        move |i: usize| entries.starts.get(i + 1).map_or(entries.items.len(), |&(start, _)| start);
    let write_separator =
        |separator: Option<Separator>, f: &mut CssFormatter<'_, 'a>| match separator {
            Some(Separator::Hard) => write!(f, hard_line_break()),
            Some(Separator::Soft) => write!(f, soft_line_break()),
            Some(Separator::DedentedHard) => write!(f, dedent(&hard_line_break())),
            Some(Separator::DedentedLine) => write!(f, dedent(&soft_line_break_or_space())),
            _ => write!(f, soft_line_break_or_space()),
        };
    let is_control = root.scope == AtRuleScope::Control;
    let head = entries.head.unwrap_or(0);
    let write_run = move |from: usize, to: usize, f: &mut CssFormatter<'_, 'a>| {
        if is_control {
            for (i, &(start, separator)) in entries.starts.iter().enumerate() {
                let (start, end) = (start.max(from), end_of(i).min(to));
                if start < end {
                    if i > 0 && start > from {
                        write_separator(separator, f);
                    }
                    write_items(start, end, f);
                }
            }
            return;
        }
        let mut filler = f.fill();
        for (i, &(start, separator)) in entries.starts.iter().enumerate() {
            let (start, end) = (start.max(from), end_of(i).min(to));
            if start >= end {
                continue;
            }
            filler.entry(
                &format_with(move |f: &mut CssFormatter<'_, 'a>| write_separator(separator, f)),
                &format_with(move |f: &mut CssFormatter<'_, 'a>| write_items(start, end, f)),
            );
        }
        filler.finish();
    };
    let body = format_with(move |f: &mut CssFormatter<'_, 'a>| {
        if let separator @ Some(_) = entries.starts[0].1 {
            write_separator(separator, f);
        }
        if head > 0 {
            write_run(0, head, f);
        }
        write_run(head, entries.items.len(), f);
    });
    if is_block_pair {
        let inner = format_with(move |f: &mut CssFormatter<'_, 'a>| {
            write!(f, dedent(&group(&indent(&body))));
        });
        write!(f, group(&inner));
    } else if root.scope == AtRuleScope::Import
        && matches!(groups, [first, _] if first.is_function() && first.text == "url")
    {
        write!(f, group(&body));
    } else {
        write!(f, group(&indent(&body)));
    }
}

fn count_comments(node: &Node<'_>, is_css: bool) -> usize {
    match node.kind {
        Kind::Comment { is_line } => usize::from(!(is_css && is_line)),
        Kind::Verbatim { comments } => comments,
        Kind::Function(arguments) => count_comments(arguments, is_css),
        _ => node.children().iter().map(|child| count_comments(child, is_css)).sum(),
    }
}

fn holds_all_comments(node: &Node<'_>, span: Span, f: &CssFormatter<'_, '_>) -> bool {
    let mut pending = 0;
    for comment in f.context().comments().iter_before(span.end) {
        if comment.span.start < span.start
            || !f.context().counts_whole_texts()
                && f.context().source_text().text_for(&comment.span).contains('\n')
        {
            return false;
        }
        pending += 1;
    }
    pending == 0 || pending == count_comments(node, f.options().variant == CssVariant::Css)
}

pub(super) fn important_start(value: &str) -> Option<u32> {
    let (_, word) = value.split_at_checked(value.len().checked_sub("important".len())?)?;
    let before = value[..value.len() - word.len()].trim_ascii_end().strip_suffix('!')?;
    (word.eq_ignore_ascii_case("important") && !before.trim_ascii_end().is_empty())
        .then_some(offset(before.len()))
}

/// `image-set(url(//a.b) 1x)`: Prettier reads the `//` in parentheses as a comment
/// that hides the `)`, and prints a value that it cannot read as written.
fn holds_a_nested_address(value: &str) -> bool {
    if !value.contains("//") {
        return false;
    }
    let mut end = 0;
    let mut depth = 0i32;
    statement::opaque_parts(value, false).any(|part| {
        for byte in value[end..part.start].bytes() {
            depth += i32::from(byte == b'(') - i32::from(byte == b')');
        }
        end = part.end;
        depth > 0
            && value.as_bytes()[part.start].eq_ignore_ascii_case(&b'u')
            && value[part].contains("//")
    })
}

pub(super) fn write_value<'a>(
    span: Span,
    place: Place,
    property: Option<&'a str>,
    f: &mut CssFormatter<'_, 'a>,
) -> bool {
    let context = f.context();
    if context.template_placeholder().is_some() {
        return false;
    }
    let after = &context.source_text().as_str()[span.end as usize..];
    let is_important = after.trim_ascii_start().starts_with('!');
    let source = context.source_text().text_for(&span);
    let source = if is_important { source.trim_ascii() } else { trim(source) };
    if is_single(source) && has_no_comment_before(span.end, f) {
        write_single(source, f);
        return true;
    }
    if f.options().variant == CssVariant::Less && source.starts_with("~`") {
        let can_keep_comments = f
            .context()
            .comments()
            .iter_before(span.end)
            .all(|comment| !comment.inline && comment.span.start >= span.start);
        if !can_keep_comments {
            return false;
        }
        f.context().comments().take_before(span.end);
        write!(f, text(source));
        return true;
    }
    if source.starts_with("progid:") || holds_a_nested_address(source) {
        f.context().comments().take_before(span.end);
        write_whole_text(source, f);
        return true;
    }
    let Some(node) =
        parse(source, f.options().variant, f.context().at_rule_scope().get(), f.allocator())
    else {
        return false;
    };
    if !holds_all_comments(&node, span, f) {
        return false;
    }
    f.context().comments().take_before(span.end);
    let scope = f.context().at_rule_scope().get();
    let tail = if is_important { IMPORTANT_TAIL_WIDTH } else { 1 };
    let root = ValueRoot { source, place, scope, property, tail };
    write_node(&node, None, root, false, f);
    let is_variable = f.options().variant == CssVariant::Scss
        && property.is_some_and(|name| name.starts_with('$'));
    if is_variable && is_list_of_one(source, &node)
        || (root.keeps_last_comma(f.options().variant)
            || f.options().variant == CssVariant::Less && place == Place::Declaration)
            && source.ends_with(',')
    {
        write!(f, ",");
    }
    true
}

pub(super) fn write_at_rule_value<'a>(
    span: Span,
    is_expression: bool,
    f: &mut CssFormatter<'_, 'a>,
) -> bool {
    let context = f.context();
    if context.template_placeholder().is_some() {
        return false;
    }
    let has_block = context.source_text().as_str()[span.end as usize..].starts_with('{');
    let params = context.source_text().text_for(&span);
    let source = if has_block { params.trim_ascii() } else { trim(params) };
    let ends_with_a_space = trim(params).len() > source.len();
    let scope = context.at_rule_scope().get();
    if scope != AtRuleScope::Control && is_single(source) && has_no_comment_before(span.end, f) {
        write!(f, space());
        write_single(source, f);
        return true;
    }
    if holds_a_nested_address(source) {
        f.context().comments().take_before(span.end);
        write!(f, space());
        write_whole_text(source, f);
        if scope == AtRuleScope::Control {
            write!(f, space());
        }
        return true;
    }
    let source: &'a str = match join_split_tokens(source, is_expression) {
        Some(joined) => f.allocator().alloc_str(&joined),
        None => source,
    };
    let Some(node) = parse_params(source, span, f) else {
        return false;
    };
    let root = ValueRoot { source, place: Place::AtRule, scope, property: None, tail: 1 };
    let content = format_with(|f: &mut CssFormatter<'_, 'a>| {
        write!(f, space());
        write_node(&node, None, root, false, f);
        if is_expression && is_list_of_one(source, &node) {
            write!(f, ",");
        }
        if scope == AtRuleScope::Control {
            if node.is_wrapped() || ends_with_a_space {
                write!(f, space());
            } else {
                write!(f, soft_line_break_or_space());
            }
        }
    });
    write!(f, group(&content));
    true
}

pub(super) fn write_plain_params(span: Span, f: &mut CssFormatter<'_, '_>) -> bool {
    if f.context().template_placeholder().is_some() {
        return false;
    }
    let source = trim(f.context().source_text().text_for(&span));
    if holds_a_nested_address(source) {
        f.context().comments().take_before(span.end);
        write!(f, space());
        write_whole_text(source, f);
        return true;
    }
    let Some(node) = parse_params(source, span, f) else {
        return false;
    };
    let scope = f.context().at_rule_scope().get();
    write!(f, space());
    write_node(
        &node,
        None,
        ValueRoot { source, place: Place::AtRule, scope, property: None, tail: 1 },
        false,
        f,
    );
    true
}

fn parse_params<'a>(source: &'a str, span: Span, f: &CssFormatter<'_, 'a>) -> Option<Node<'a>> {
    let node =
        parse(source, f.options().variant, f.context().at_rule_scope().get(), f.allocator())?;
    if !holds_all_comments(&node, span, f) {
        return None;
    }
    f.context().comments().take_before(span.end);
    Some(node)
}

fn is_list_of_one(source: &str, node: &Node<'_>) -> bool {
    source.ends_with(',') && !matches!(node.kind, Kind::Paren { is_open: false, .. })
}

fn join_split_tokens(source: &str, is_expression: bool) -> Option<String> {
    let mut start = 0;
    while let Some(comment) = source[start..].strip_prefix("/*") {
        let after = &comment[comment.find("*/")? + 2..];
        start = source.len() - after.trim_ascii_start().len();
    }
    let name = source[start..]
        .find(|c: char| c.is_ascii_whitespace() || matches!(c, '"' | '\'' | '('))
        .filter(|&end| end > 0 && !source[start..].starts_with("if"))
        .map(|end| start + end)?;
    if is_expression && !source.starts_with('$') && !source[..name].eq_ignore_ascii_case("not") {
        return None;
    }
    let name = if source.as_bytes()[start..name].contains(&b'/') {
        source[start..name].find("//").map_or(name, |end| start + end)
    } else {
        name
    };
    let rest = &source[name..];
    let arguments = rest.trim_ascii_start();
    let gap = &rest[..rest.len() - arguments.len()];
    (!gap.is_empty() && arguments.starts_with('('))
        .then(|| [&source[..name], "(", gap, &arguments[1..]].concat())
}

pub(super) fn is_value_at_rule(name: &str) -> bool {
    matches!(
        name,
        "namespace"
            | "supports"
            | "if"
            | "else"
            | "for"
            | "each"
            | "while"
            | "debug"
            | "mixin"
            | "include"
            | "function"
            | "return"
            | "define-mixin"
            | "add-mixin"
    )
}
