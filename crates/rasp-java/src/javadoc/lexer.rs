/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */
use super::markdown::Positions;
use super::text::{
    ends_word, find_byte, is_line_terminator, is_space, is_space_or_tab, is_word, run_end,
};
use super::token::{Kind, Stop, Token};
use crate::arena::Arena;
use crate::text::span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Context {
    HtmlPre,
    HtmlCode,
    MarkdownCode,
    Table,
    Snippet,
    Brace,
    InlineTag,
    BlockQuote,
}

const CONTEXTS: usize = 8;

struct ContextStack {
    stack: Vec<Context>,
    counts: Arena<usize>,
}

impl Default for ContextStack {
    fn default() -> Self {
        Self {
            stack: Vec::new(),
            counts: vec![0; CONTEXTS].into(),
        }
    }
}

impl ContextStack {
    fn push(&mut self, context: Context) {
        self.counts[context as usize] += 1;
        self.stack.push(context);
    }

    fn pop(&mut self) -> Option<Context> {
        let context = self.stack.pop()?;
        self.counts[context as usize] -= 1;
        Some(context)
    }

    fn pop_until(&mut self, context: Context) {
        if self.contains(context) {
            while self.pop().is_some_and(|popped| popped != context) {}
        }
    }

    fn pop_brace(&mut self) -> Option<Context> {
        match self.stack.last() {
            Some(Context::Snippet | Context::InlineTag | Context::Brace) => self.pop(),
            _ => None,
        }
    }

    fn contains(&self, context: Context) -> bool {
        self.counts[context as usize] > 0
    }

    fn in_inline_tag(&self) -> bool {
        self.contains(Context::Snippet) || self.contains(Context::InlineTag)
    }

    fn in_braces(&self) -> bool {
        self.in_inline_tag() || self.contains(Context::Brace)
    }

    fn preserves_formatting(&self) -> bool {
        self.contains(Context::HtmlPre)
            || self.contains(Context::Table)
            || self.contains(Context::HtmlCode)
            || self.contains(Context::Snippet)
    }
}

#[derive(Clone, Copy)]
enum Element {
    Pre,
    Code,
    Table,
    Paragraph,
    List,
    ListItem,
    BlockQuote,
    Header,
    Break,
}

impl Element {
    fn parse(name: &[u8]) -> Option<Self> {
        const NAMES: [(&str, Element); 13] = [
            ("p", Element::Paragraph),
            ("li", Element::ListItem),
            ("ul", Element::List),
            ("code", Element::Code),
            ("pre", Element::Pre),
            ("ol", Element::List),
            ("br", Element::Break),
            ("dt", Element::ListItem),
            ("dd", Element::ListItem),
            ("dl", Element::List),
            ("table", Element::Table),
            ("blockquote", Element::BlockQuote),
            ("h", Element::Header),
        ];
        let name = match name {
            [h @ (b'h' | b'H'), b'1'..=b'6'] => std::slice::from_ref(h),
            [b'h' | b'H'] => return None,
            _ => name,
        };
        NAMES
            .iter()
            .find(|(known, _)| known.as_bytes().eq_ignore_ascii_case(name))
            .map(|&(_, element)| element)
    }

    const fn token_kind(self, closing: bool) -> Option<Kind> {
        Some(match (self, closing) {
            (Self::Pre, false) => Kind::PreOpen,
            (Self::Pre, true) => Kind::PreClose,
            (Self::Code, false) => Kind::CodeOpen,
            (Self::Code, true) => Kind::CodeClose,
            (Self::Table, false) => Kind::TableOpen,
            (Self::Table, true) => Kind::TableClose,
            (Self::Paragraph, false) => Kind::ParagraphOpen,
            (Self::Paragraph, true) => Kind::ParagraphClose,
            (Self::List, false) => Kind::ListOpen,
            (Self::List, true) => Kind::ListClose,
            (Self::ListItem, false) => Kind::ListItemOpen,
            (Self::ListItem, true) => Kind::ListItemClose,
            (Self::BlockQuote, false) => Kind::BlockQuoteOpen,
            (Self::BlockQuote, true) => Kind::BlockQuoteClose,
            (Self::Header, false) => Kind::HeaderOpen,
            (Self::Header, true) => Kind::HeaderClose,
            (Self::Break, false) => Kind::Break,
            (Self::Break, true) => return None,
        })
    }

    const fn context(self) -> Option<Context> {
        match self {
            Self::Pre => Some(Context::HtmlPre),
            Self::Code => Some(Context::HtmlCode),
            Self::Table => Some(Context::Table),
            _ => None,
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
pub(super) struct Lexer<'a, 'm> {
    input: &'a str,
    bytes: &'a [u8],
    position: usize,
    classic: bool,
    markdown: &'m Positions<'a>,
    cursor: usize,
    contexts: ContextStack,
    something_since_newline: bool,
    blanks_checked_until: usize,
    no_more_tag_ends: bool,
    no_more_comment_ends: bool,
    tokens: Vec<Token<'a>>,
}

impl<'a, 'm> Lexer<'a, 'm> {
    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    pub(super) fn new(input: &'a str, markdown: &'m Positions<'a>, classic: bool) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            position: 0,
            classic,
            markdown,
            cursor: 0,
            contexts: ContextStack::default(),
            something_since_newline: false,
            blanks_checked_until: 0,
            no_more_tag_ends: false,
            no_more_comment_ends: false,
            tokens: Vec::with_capacity(16 + input.len() / 8),
        }
    }

    pub(super) fn tokenize(mut self) -> Result<Vec<Token<'a>>, Stop> {
        self.tokens.push(Token::new(Kind::Begin, ""));
        while self.position < self.input.len() {
            while self.consume_markdown_tokens()? {}
            if self.position == self.input.len() {
                break;
            }
            self.read_token()?;
        }
        for index in self.markdown_tokens_here() {
            _ = self.push_markdown_token(index);
        }
        self.check_matching_tags()?;
        self.tokens.push(Token::new(Kind::End, ""));
        Ok(self.tokens)
    }

    fn markdown_tokens_here(&mut self) -> std::ops::Range<usize> {
        let entries = &self.markdown.entries;
        while entries
            .find(self.cursor)
            .is_some_and(|entry| entry.position < self.position)
        {
            self.cursor += 1;
        }
        let here = entries
            .iter()
            .skip(self.cursor)
            .take_while(|entry| entry.position == self.position)
            .count();
        self.cursor..self.cursor + here
    }

    fn consume_markdown_tokens(&mut self) -> Result<bool, Stop> {
        let mut consumed = false;
        for index in self.markdown_tokens_here() {
            let text = self.push_markdown_token(index);
            if !text.is_empty() {
                if !self.rest().starts_with(text) {
                    return Err(Stop::Crashed);
                }
                self.position += text.len();
                consumed = true;
            }
        }
        Ok(consumed)
    }

    fn push_markdown_token(&mut self, index: usize) -> &'a str {
        let entry = &self.markdown.entries[index];
        let kind = match entry.kind {
            Kind::CodeSpanStart => {
                self.contexts.push(Context::MarkdownCode);
                Kind::Literal
            }
            Kind::CodeSpanEnd => {
                self.contexts.pop_until(Context::MarkdownCode);
                Kind::Literal
            }
            Kind::MarkdownBlockQuoteOpen => {
                self.contexts.push(Context::BlockQuote);
                entry.kind
            }
            Kind::MarkdownBlockQuoteClose => {
                self.contexts.pop_until(Context::BlockQuote);
                entry.kind
            }
            kind => kind,
        };
        let start = self.position;
        if kind == Kind::Literal && self.rest().starts_with(entry.text) {
            self.push(kind, start, start + entry.text.len());
        } else {
            self.tokens.push(Token::new(kind, entry.text));
        }
        entry.text
    }

    fn rest(&self) -> &'a str {
        self.input.get(self.position..).unwrap_or_default()
    }

    const fn check_matching_tags(&self) -> Result<(), Stop> {
        if self.contexts.stack.is_empty() {
            Ok(())
        } else {
            Err(Stop::Rejected)
        }
    }

    fn push(&mut self, kind: Kind, start: usize, end: usize) {
        if matches!(kind, Kind::Literal | Kind::Whitespace)
            && let Some(last) = self.tokens.last_mut()
            && last.kind == kind
            && let Some(from) = start.checked_sub(last.text.len())
            && let Some(joined) = self.input.get(from..end)
        {
            last.text = joined.into();
            return;
        }
        self.tokens
            .push(Token::new(kind, span(self.input, start, end)));
    }

    fn take(&mut self, kind: Kind, end: usize) {
        self.push(kind, self.position, end);
        self.position = end;
    }

    fn read_token(&mut self) -> Result<(), Stop> {
        let start = self.position;
        let Some(&byte) = self.bytes.get(start) else {
            return Err(Stop::Crashed);
        };
        let preserve = self.contexts.preserves_formatting();
        if matches!(byte, b' ' | b'\t' | b'\n') {
            self.read_blank(preserve);
            return Ok(());
        }
        if byte == b'>'
            && !self.classic
            && !self.something_since_newline
            && self.contexts.contains(Context::BlockQuote)
        {
            let space = self.bytes.get(start + 1) == Some(&b' ');
            self.take(Kind::BlockQuoteMarker, start + 1 + usize::from(space));
            return Ok(());
        }
        if self.contexts.contains(Context::MarkdownCode) {
            return self.read_code_span_word();
        }
        if byte == b'\\' && !self.classic && self.read_backslash() {
            return Ok(());
        }
        if byte == b'@'
            && !self.something_since_newline
            && let Some(end) = self.footer_tag_end()
        {
            self.check_matching_tags()?;
            self.something_since_newline = true;
            self.take(Kind::FooterTag, end);
            return Ok(());
        }
        self.something_since_newline = true;
        match byte {
            b'{' => self.read_left_brace(),
            b'}' => {
                let kind = match self.contexts.pop_brace() {
                    Some(Context::Snippet) => Kind::SnippetEnd,
                    _ => Kind::Literal,
                };
                self.take(kind, start + 1);
            }
            b'<' if !self.contexts.in_inline_tag() => self.read_angle(preserve),
            _ => self.read_literal(),
        }
        Ok(())
    }

    fn read_blank(&mut self, preserve: bool) {
        let start = self.position;
        if start >= self.blanks_checked_until {
            let end = run_end(self.bytes, start, is_space_or_tab);
            if self.bytes.get(end) == Some(&b'\n') {
                self.something_since_newline = false;
                let kind = if preserve {
                    Kind::ForcedNewline
                } else {
                    Kind::Whitespace
                };
                self.take(kind, end + 1);
                return;
            }
            self.blanks_checked_until = end;
        }
        let end = if self.classic {
            self.blanks_checked_until
        } else {
            start + 1
        };
        self.take(
            if preserve {
                Kind::Literal
            } else {
                Kind::Whitespace
            },
            end,
        );
    }

    fn read_code_span_word(&mut self) -> Result<(), Stop> {
        let Some(first) = self
            .rest()
            .chars()
            .next()
            .filter(|&ch| !is_line_terminator(ch))
        else {
            return Err(Stop::Crashed);
        };
        let end = run_end(self.bytes, self.position + first.len_utf8(), |byte| {
            !matches!(byte, b' ' | b'\t' | b'\n' | b'`')
        });
        self.take(Kind::Literal, end);
        Ok(())
    }

    fn read_backslash(&mut self) -> bool {
        let after = self.position + 1;
        let end = run_end(self.bytes, after, is_space_or_tab);
        if self.bytes.get(end) == Some(&b'\n') {
            self.something_since_newline = false;
            self.take(Kind::HardLineBreak, end + 1);
            return true;
        }
        match self.input.get(after..).and_then(|rest| rest.chars().next()) {
            Some(ch) if !is_line_terminator(ch) => {
                self.something_since_newline = true;
                self.take(Kind::Literal, after + ch.len_utf8());
                true
            }
            _ => false,
        }
    }

    fn footer_tag_end(&self) -> Option<usize> {
        let name = self.position + 1;
        let name_end = run_end(self.bytes, name, is_word);
        if starts_at(self.bytes, name, b"param") {
            let after = name + "param".len();
            let open = run_end(self.bytes, after, is_space);
            if open > after && self.bytes.get(open) == Some(&b'<') {
                let close = run_end(self.bytes, open + 1, is_word);
                if close > open + 1 && self.bytes.get(close) == Some(&b'>') {
                    return Some(close + 1);
                }
            }
        }
        self.bytes
            .get(name)
            .is_some_and(u8::is_ascii_lowercase)
            .then_some(name_end)
    }

    fn read_left_brace(&mut self) {
        let start = self.position;
        if self.bytes.get(start + 1) != Some(&b'@') {
            if self.contexts.in_braces() {
                self.contexts.push(Context::Brace);
            }
            self.take(Kind::Literal, start + 1);
            return;
        }
        let snippet_end = start + "{@snippet".len();
        if starts_at(self.bytes, start, b"{@snippet") && ends_word(self.input, snippet_end) {
            if self.contexts.in_braces() {
                self.contexts.push(Context::Brace);
                self.take(Kind::Literal, snippet_end);
            } else {
                self.contexts.push(Context::Snippet);
                self.take(Kind::SnippetBegin, snippet_end);
            }
            return;
        }
        self.contexts.push(Context::InlineTag);
        let end = run_end(self.bytes, start + 2, is_word);
        self.take(Kind::Literal, end);
    }

    fn read_angle(&mut self, preserve: bool) {
        if let Some((element, closing, end)) = self.html_tag()
            && let Some(kind) = element.token_kind(closing)
        {
            if let Some(context) = element.context() {
                if closing {
                    self.contexts.pop_until(context);
                    let preserve = self.contexts.preserves_formatting();
                    self.take(if preserve { Kind::Literal } else { kind }, end);
                } else {
                    self.contexts.push(context);
                    self.take(if preserve { Kind::Literal } else { kind }, end);
                }
                return;
            }
            if !preserve {
                self.take(kind, end);
                return;
            }
        }
        if !preserve && let Some((kind, end)) = self.html_comment() {
            self.take(kind, end);
            return;
        }
        self.read_literal();
    }

    fn html_tag(&mut self) -> Option<(Element, bool, usize)> {
        let closing = self.bytes.get(self.position + 1) == Some(&b'/');
        let name = self.position + 1 + usize::from(closing);
        let name_end = run_end(self.bytes, name, is_word);
        let element = Element::parse(self.bytes.get(name..name_end)?)?;
        if self.no_more_tag_ends || !ends_word(self.input, name_end) {
            return None;
        }
        let end = find_byte(self.bytes, name_end, b'>');
        self.no_more_tag_ends = end.is_none();
        Some((element, closing, end? + 1))
    }

    fn html_comment(&mut self) -> Option<(Kind, usize)> {
        const OPEN: &str = "<!--";
        if self.no_more_comment_ends {
            return None;
        }
        let after = self.rest().strip_prefix(OPEN)?;
        let content = self.position + OPEN.len();
        let Some(length) = after.find("-->") else {
            self.no_more_comment_ends = true;
            return None;
        };
        let (text, _) = after.split_at_checked(length)?;
        let kind = match text.trim_matches(|ch| u8::try_from(ch).is_ok_and(is_space)) {
            "MOE:begin_intracomment_strip" => Kind::MoeBegin,
            "MOE:end_intracomment_strip" => Kind::MoeEnd,
            _ => Kind::HtmlComment,
        };
        Some((kind, content + length + "-->".len()))
    }

    fn read_literal(&mut self) {
        let Some(first) = self.rest().chars().next() else {
            return;
        };
        let after = self.position + first.len_utf8();
        let end = if self.classic {
            run_end(self.bytes, after, |byte| {
                !matches!(
                    byte,
                    b' ' | b'\t' | b'\n' | b'@' | b'<' | b'{' | b'}' | b'*'
                )
            })
        } else {
            let ascii_end = run_end(self.bytes, after, |byte| byte.is_ascii_alphabetic());
            if self.bytes.get(ascii_end).is_none_or(u8::is_ascii) {
                ascii_end
            } else {
                ascii_end
                    + self.input.get(ascii_end..).map_or(0, |rest| {
                        rest.find(|ch: char| !ch.is_alphabetic())
                            .unwrap_or(rest.len())
                    })
            }
        };
        self.take(Kind::Literal, end);
    }
}

fn starts_at(bytes: &[u8], at: usize, prefix: &[u8]) -> bool {
    bytes.get(at..).is_some_and(|rest| rest.starts_with(prefix))
}
