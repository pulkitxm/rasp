use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriviaPiece<'a> {
    Backslashes(usize),
    BlockComment(&'a str),
    CarriageReturns(usize),
    CarriageReturnLineFeeds(usize),
    DocBlockComment(&'a str),
    DocLineComment(&'a str),
    Formfeeds(usize),
    LineComment(&'a str),
    Newlines(usize),
    Pounds(usize),
    Spaces(usize),
    Tabs(usize),
    UnexpectedText(&'a str),
    VerticalTabs(usize),
}

pub type Trivia<'a> = &'a [TriviaPiece<'a>];

impl<'a> TriviaPiece<'a> {
    pub const fn comment_text(&self) -> Option<&'a str> {
        match *self {
            Self::BlockComment(text)
            | Self::DocBlockComment(text)
            | Self::DocLineComment(text)
            | Self::LineComment(text) => Some(text),
            _ => None,
        }
    }

    pub fn write_to(self, out: &mut String) {
        let (text, count) = match self {
            Self::Backslashes(n) => ("\\", n),
            Self::CarriageReturns(n) => ("\r", n),
            Self::CarriageReturnLineFeeds(n) => ("\r\n", n),
            Self::Formfeeds(n) => ("\u{c}", n),
            Self::Newlines(n) => ("\n", n),
            Self::Pounds(n) => ("#", n),
            Self::Spaces(n) => (" ", n),
            Self::Tabs(n) => ("\t", n),
            Self::VerticalTabs(n) => ("\u{b}", n),
            Self::BlockComment(text)
            | Self::DocBlockComment(text)
            | Self::DocLineComment(text)
            | Self::LineComment(text)
            | Self::UnexpectedText(text) => (text, 1),
        };
        for _ in 0..count {
            out.push_str(text);
        }
    }

    pub const fn byte_len(self) -> usize {
        match self {
            Self::CarriageReturnLineFeeds(n) => n * 2,
            Self::Backslashes(n)
            | Self::CarriageReturns(n)
            | Self::Formfeeds(n)
            | Self::Newlines(n)
            | Self::Pounds(n)
            | Self::Spaces(n)
            | Self::Tabs(n)
            | Self::VerticalTabs(n) => n,
            Self::BlockComment(text)
            | Self::DocBlockComment(text)
            | Self::DocLineComment(text)
            | Self::LineComment(text)
            | Self::UnexpectedText(text) => text.len(),
        }
    }

    pub const fn is_newline(self) -> bool {
        matches!(
            self,
            Self::CarriageReturns(_) | Self::CarriageReturnLineFeeds(_) | Self::Newlines(_)
        )
    }

    pub const fn is_space_or_tab(self) -> bool {
        matches!(self, Self::Spaces(_) | Self::Tabs(_))
    }

    pub const fn is_whitespace(self) -> bool {
        self.is_newline()
            || self.is_space_or_tab()
            || matches!(self, Self::Formfeeds(_) | Self::VerticalTabs(_))
    }

    pub const fn is_comment(self) -> bool {
        self.comment_text().is_some()
    }
}

pub fn trivia_len(trivia: Trivia<'_>) -> usize {
    trivia.iter().map(|piece| piece.byte_len()).sum()
}

pub fn trivia_text(trivia: Trivia<'_>) -> String {
    let mut out = String::new();
    for piece in trivia {
        piece.write_to(&mut out);
    }
    out
}

pub fn escaped(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            _ => _ = out.write_char(c),
        }
    }
}
