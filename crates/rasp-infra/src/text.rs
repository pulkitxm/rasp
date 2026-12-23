use crate::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct Fault {
    pub(crate) span: Span,
    pub(crate) message: String,
}

pub(crate) fn word_length(text: &str, hyphens: bool, continues: impl Fn(char) -> bool) -> usize {
    let bytes = text.as_bytes();
    let in_word =
        |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_' || (hyphens && *byte == b'-');
    let length = bytes.iter().position(|byte| !in_word(byte));
    let length = length.unwrap_or(bytes.len());
    if bytes.get(length).is_none_or(u8::is_ascii) {
        return length;
    }
    text.find(|c| !continues(c)).unwrap_or(text.len())
}

impl Span {
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    #[must_use]
    pub const fn to(self, other: Self) -> Self {
        Self {
            start: self.start,
            end: other.end,
        }
    }

    #[must_use]
    pub fn text(self, source: &str) -> &str {
        source.get(self.start..self.end).unwrap_or_default()
    }
}

#[must_use]
pub fn position(source: &str, offset: usize) -> (usize, usize) {
    let before = source.get(..offset).unwrap_or(source);
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |index| index + 1);
    let column = before.get(start..).unwrap_or_default().chars().count() + 1;
    (line, column)
}

pub(crate) fn error(source: &str, offset: usize, message: impl Into<String>) -> Error {
    let (line, column) = position(source, offset);
    Error {
        line,
        column,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::word_length;

    #[test]
    fn a_word_ends_at_the_same_place_with_and_without_other_scripts() {
        let continues = |c: char| c == '_' || c.is_alphanumeric();
        for (text, length) in [
            ("", 0),
            ("abc_1", 5),
            ("abc-1", 3),
            ("abc.d", 3),
            ("ab\u{e9}c d", 5),
            ("ab\u{2014}c", 2),
            ("a.\u{e9}", 1),
        ] {
            assert_eq!(word_length(text, false, continues), length, "{text}");
        }
        assert_eq!(word_length("a-b c", true, continues), 3);
    }
}
