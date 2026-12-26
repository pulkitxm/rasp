use std::fmt;

use crate::encoding::{self, Decoded, EncodingError};

#[derive(Debug, Default)]
pub struct Source {
    pub path: String,
    pub raw: String,
    pub text: String,
    pub(crate) has_standard_directives: bool,
    pub(crate) heredocs_like_ruby: bool,
    binary: Option<Vec<u8>>,
    is_byte_text: bool,
    offsets: Option<Vec<u32>>,
    line_starts: Vec<u32>,
    len: u32,
}

impl Source {
    pub fn decode(path: &str, bytes: Vec<u8>) -> Result<Self, EncodingError> {
        match encoding::decode(bytes)? {
            Decoded::Text(text) => Ok(Self::new(path, text)),
            Decoded::Binary(bytes) => {
                let source = Self::new(path, encoding::latin_1(&bytes));
                let binary = source.text.chars().map(|c| c as u8).collect();
                Ok(Self {
                    binary: Some(binary),
                    is_byte_text: true,
                    ..source
                })
            }
        }
    }

    #[must_use]
    pub fn binary(&self) -> Option<&[u8]> {
        self.binary.as_deref()
    }

    pub(crate) const fn is_byte_text(&self) -> bool {
        self.is_byte_text
    }

    #[must_use]
    pub fn restored(&self, text: String) -> String {
        if !self.is_byte_text || text.is_ascii() {
            return text;
        }
        encoding::from_latin_1(&text)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or(text)
    }

    #[must_use]
    pub fn new(path: &str, raw: String) -> Self {
        let text = if raw.contains("\r\n") {
            raw.replace("\r\n", "\n")
        } else {
            raw.clone()
        };
        let mut line_starts = vec![0];
        let offsets = if text.is_ascii() {
            line_starts.extend(memchr_lines(text.as_bytes()));
            None
        } else {
            let mut offsets = Vec::with_capacity(text.len());
            for (index, (byte, ch)) in text.char_indices().enumerate() {
                offsets.push(to_u32(byte));
                if ch == '\n' {
                    line_starts.push(to_u32(index + 1));
                }
            }
            offsets.push(to_u32(text.len()));
            Some(offsets)
        };
        let bytes = (offsets.is_some() && encoding::is_binary(text.as_bytes()))
            .then(|| encoding::from_latin_1(&text))
            .flatten();
        let len = offsets
            .as_ref()
            .map_or_else(|| to_u32(text.len()), |o| to_u32(o.len() - 1));
        Self {
            path: path.to_owned(),
            raw,
            text,
            has_standard_directives: false,
            heredocs_like_ruby: false,
            is_byte_text: bytes.is_some(),
            binary: bytes.filter(|bytes| std::str::from_utf8(bytes).is_ok()),
            offsets,
            line_starts,
            len,
        }
    }

    #[must_use]
    pub fn with_heredocs_like_ruby(self) -> Self {
        Self {
            heredocs_like_ruby: true,
            ..self
        }
    }

    #[must_use]
    pub fn read_alike(&self, raw: String) -> Self {
        Self {
            heredocs_like_ruby: self.heredocs_like_ruby,
            ..Self::new(&self.path, raw)
        }
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn byte(&self, pos: usize) -> usize {
        self.offsets
            .as_ref()
            .map_or(pos, |offsets| offsets[pos.min(self.len())] as usize)
            .min(self.text.len())
    }

    #[must_use]
    pub fn char_pos(&self, byte: usize) -> usize {
        self.offsets.as_ref().map_or(byte, |offsets| {
            offsets.partition_point(|&o| (o as usize) < byte)
        })
    }

    #[must_use]
    pub fn slice(&self, begin: usize, end: usize) -> &str {
        let begin = self.byte(begin);
        let end = self.byte(end).max(begin);
        &self.text[begin..end]
    }

    #[must_use]
    pub fn from(&self, begin: usize) -> &str {
        &self.text[self.byte(begin)..]
    }

    #[must_use]
    pub fn char(&self, pos: usize) -> Option<char> {
        if pos >= self.len() {
            return None;
        }
        self.text[self.byte(pos)..].chars().next()
    }

    #[must_use]
    pub fn char_before(&self, pos: usize) -> Option<char> {
        pos.checked_sub(1).and_then(|p| self.char(p))
    }

    #[must_use]
    pub fn line_of(&self, pos: usize) -> usize {
        self.line_starts.partition_point(|&s| s as usize <= pos)
    }

    #[must_use]
    pub fn column_of(&self, pos: usize) -> usize {
        pos - self.line_start(self.line_of(pos))
    }

    #[must_use]
    pub fn line_start(&self, line: usize) -> usize {
        self.line_starts
            .get(line.saturating_sub(1))
            .map_or(self.len(), |&s| s as usize)
    }

    #[must_use]
    pub fn line_end(&self, line: usize) -> usize {
        self.line_starts
            .get(line)
            .map_or(self.len(), |&s| s as usize - 1)
    }

    #[must_use]
    pub fn line_count(&self) -> usize {
        if self.is_empty() {
            0
        } else {
            self.line_starts.len()
        }
    }

    #[must_use]
    pub fn line(&self, line: usize) -> &str {
        if line == 0 || line > self.line_count() {
            return "";
        }
        let text = self.slice(self.line_start(line), self.line_end(line));
        text.strip_suffix('\r').unwrap_or(text)
    }

    #[must_use]
    pub fn range(&self, begin: usize, end: usize) -> Range<'_> {
        Range {
            src: self,
            begin: to_u32(begin),
            end: to_u32(end),
        }
    }

    #[must_use]
    pub fn whole(&self) -> Range<'_> {
        self.range(0, self.len())
    }

    #[must_use]
    pub fn line_range(&self, line: usize) -> Range<'_> {
        self.range(self.line_start(line), self.line_end(line))
    }
}

fn memchr_lines(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    bytes
        .iter()
        .enumerate()
        .filter(|&(_, &b)| b == b'\n')
        .map(|(i, _)| to_u32(i + 1))
}

pub(crate) fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[derive(Clone, Copy)]
pub struct Range<'a> {
    pub src: &'a Source,
    pub(crate) begin: u32,
    pub(crate) end: u32,
}

impl fmt::Debug for Range<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{} {:?}", self.begin, self.end, self.source())
    }
}

impl PartialEq for Range<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.begin == other.begin && self.end == other.end
    }
}
impl Eq for Range<'_> {}

impl std::hash::Hash for Range<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.begin.hash(state);
        self.end.hash(state);
    }
}

impl PartialOrd for Range<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Range<'_> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.begin, self.end).cmp(&(other.begin, other.end))
    }
}

impl<'a> Range<'a> {
    #[must_use]
    pub const fn begin_pos(self) -> usize {
        self.begin as usize
    }

    #[must_use]
    pub const fn end_pos(self) -> usize {
        self.end as usize
    }

    #[must_use]
    pub fn source(self) -> &'a str {
        self.src.slice(self.begin_pos(), self.end_pos())
    }

    #[must_use]
    pub fn is(self, text: &str) -> bool {
        self.source() == text
    }

    #[must_use]
    pub const fn size(self) -> usize {
        self.end.saturating_sub(self.begin) as usize
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.end <= self.begin
    }

    #[must_use]
    pub fn line(self) -> usize {
        self.src.line_of(self.begin_pos())
    }

    #[must_use]
    pub fn first_line(self) -> usize {
        self.line()
    }

    #[must_use]
    pub fn last_line(self) -> usize {
        self.src.line_of(self.end_pos())
    }

    #[must_use]
    pub fn column(self) -> usize {
        self.src.column_of(self.begin_pos())
    }

    #[must_use]
    pub fn last_column(self) -> usize {
        self.src.column_of(self.end_pos())
    }

    #[must_use]
    pub fn source_line(self) -> &'a str {
        self.src.line(self.line())
    }

    #[must_use]
    pub fn begin(self) -> Self {
        Self {
            end: self.begin,
            ..self
        }
    }

    #[must_use]
    pub fn end(self) -> Self {
        Self {
            begin: self.end,
            ..self
        }
    }

    #[must_use]
    pub fn with_begin(self, begin: usize) -> Self {
        Self {
            begin: to_u32(begin),
            ..self
        }
    }

    #[must_use]
    pub fn with_end(self, end: usize) -> Self {
        Self {
            end: to_u32(end),
            ..self
        }
    }

    #[must_use]
    pub fn adjust(self, begin: i32, end: i32) -> Self {
        Self {
            begin: self.begin.saturating_add_signed(begin),
            end: self.end.saturating_add_signed(end),
            ..self
        }
    }

    #[must_use]
    pub fn resize(self, size: usize) -> Self {
        self.with_end(self.begin_pos() + size)
    }

    #[must_use]
    pub fn join(self, other: Range<'_>) -> Self {
        Self {
            begin: self.begin.min(other.begin),
            end: self.end.max(other.end),
            ..self
        }
    }

    #[must_use]
    pub const fn disjoint(self, other: Range<'_>) -> bool {
        if self.is_empty() && other.is_empty() {
            self.begin != other.begin
        } else {
            self.begin >= other.end || other.begin >= self.end
        }
    }

    #[must_use]
    pub const fn overlaps(self, other: Range<'_>) -> bool {
        !self.disjoint(other)
    }

    #[must_use]
    pub const fn contains(self, other: Range<'_>) -> bool {
        self.begin <= other.begin && other.end <= self.end
    }

    #[must_use]
    pub fn same_line(self, other: Range<'_>) -> bool {
        self.line() == other.line()
    }

    #[must_use]
    pub fn begins_its_line(self) -> bool {
        let start = self.src.line_start(self.line());
        let line = self.src.line(self.line());
        let column = self.begin_pos() - start;
        line.chars().position(|c| !is_space(c)) == Some(column)
    }

    #[must_use]
    pub fn ends_its_line(self) -> bool {
        let line = self.src.line(self.last_line());
        line.trim_end_matches(is_space).chars().count() == self.last_column()
    }
}

#[must_use]
pub const fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c')
}

pub trait RubyStr {
    fn is_blank(&self) -> bool;
    fn char_len(&self) -> usize;
    fn rstrip(&self) -> &str;
    fn lstrip(&self) -> &str;
    fn strip_ws(&self) -> &str;
    fn indentation(&self) -> usize;
    fn char_at(&self, index: usize) -> Option<char>;
}

impl RubyStr for str {
    fn is_blank(&self) -> bool {
        self.chars().all(is_space)
    }
    fn char_len(&self) -> usize {
        if self.is_ascii() {
            self.len()
        } else {
            self.chars().count()
        }
    }
    fn rstrip(&self) -> &str {
        self.trim_end_matches(|c| is_space(c) || c == '\0')
    }
    fn lstrip(&self) -> &str {
        self.trim_start_matches(|c| is_space(c) || c == '\0')
    }
    fn strip_ws(&self) -> &str {
        self.lstrip().rstrip()
    }
    fn indentation(&self) -> usize {
        self.chars().take_while(|&c| is_space(c)).count()
    }
    fn char_at(&self, index: usize) -> Option<char> {
        self.chars().nth(index)
    }
}
