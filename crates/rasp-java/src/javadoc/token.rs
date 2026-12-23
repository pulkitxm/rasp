/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */
use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Begin,
    End,
    FooterTag,
    SnippetBegin,
    SnippetEnd,
    ListOpen,
    ListClose,
    ListItemOpen,
    ListItemClose,
    HeaderOpen,
    HeaderClose,
    ParagraphOpen,
    ParagraphClose,
    BlockQuoteOpen,
    BlockQuoteClose,
    MarkdownBlockQuoteOpen,
    MarkdownBlockQuoteClose,
    BlockQuoteMarker,
    PreOpen,
    PreClose,
    CodeOpen,
    CodeClose,
    TableOpen,
    TableClose,
    MoeBegin,
    MoeEnd,
    HtmlComment,
    Break,
    CodeSpanStart,
    CodeSpanEnd,
    FencedCode(usize),
    MarkdownTable,
    HardLineBreak,
    Whitespace,
    ForcedNewline,
    OptionalLineBreak,
    Literal,
}

#[derive(Debug, Clone)]
pub(super) struct Token<'a> {
    pub kind: Kind,
    pub text: Cow<'a, str>,
    pub first_fragment: usize,
}

impl<'a> Token<'a> {
    pub(super) const fn new(kind: Kind, text: &'a str) -> Self {
        Self {
            kind,
            text: Cow::Borrowed(text),
            first_fragment: text.len(),
        }
    }

    pub(super) fn has_multiple_newlines(&self) -> bool {
        self.text
            .bytes()
            .filter(|&byte| byte == b'\n')
            .nth(1)
            .is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stop {
    Rejected,
    Crashed,
}
