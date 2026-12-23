use crate::arena::Key;

#[must_use]
pub(crate) fn width(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.chars().map(char::len_utf16).sum()
    }
}

#[expect(
    clippy::string_slice,
    reason = "both ends are bounds of a token or a node of this text"
)]
#[must_use]
pub(crate) fn span<K: Key>(text: &str, start: K, end: K) -> &str {
    &text[start.at()..end.at()]
}

#[must_use]
pub(crate) fn first_break(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let at = bytes.iter().position(|b| matches!(b, b'\n' | b'\r'))?;
    if bytes.get(at..at + 2) == Some(b"\r\n") {
        Some(at + 2)
    } else {
        Some(at + 1)
    }
}

#[must_use]
pub(crate) fn contains_break(text: &str) -> bool {
    text.bytes().any(|b| matches!(b, b'\n' | b'\r'))
}

#[must_use]
pub(crate) fn line_separator(text: &str) -> &'static str {
    let bytes = text.as_bytes();
    match bytes.iter().position(|b| matches!(b, b'\n' | b'\r')) {
        Some(at) if bytes.get(at) == Some(&b'\r') => {
            if bytes.get(at + 1) == Some(&b'\n') {
                "\r\n"
            } else {
                "\r"
            }
        }
        _ => "\n",
    }
}

#[must_use]
pub(crate) fn newline_len_at(text: &str, at: usize) -> usize {
    match text.as_bytes().get(at) {
        Some(b'\r') => 1 + usize::from(text.as_bytes().get(at + 1) == Some(&b'\n')),
        Some(b'\n') => 1,
        _ => 0,
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Lines<'t> {
    rest: &'t str,
}

#[must_use]
pub(crate) const fn lines(text: &str) -> Lines<'_> {
    Lines { rest: text }
}

impl<'t> Iterator for Lines<'t> {
    type Item = &'t str;

    fn next(&mut self) -> Option<&'t str> {
        if self.rest.is_empty() {
            return None;
        }
        let end = first_break(self.rest).unwrap_or(self.rest.len());
        let (line, rest) = self.rest.split_at(end);
        self.rest = rest;
        Some(line)
    }
}

#[must_use]
pub(crate) const fn is_guava_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}'
            | ' '
            | '\u{85}'
            | '\u{1680}'
            | '\u{2000}'..='\u{2006}'
            | '\u{2008}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

#[must_use]
pub(crate) const fn is_java_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}'
            | '\u{1c}'..='\u{20}'
            | '\u{1680}'
            | '\u{2000}'..='\u{2006}'
            | '\u{2008}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

#[must_use]
pub(crate) fn is_identifier_start(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(c, '_' | '$')
        || (!c.is_ascii() && (unicode_ident::is_xid_start(c) || is_currency(c) || is_connector(c)))
}

#[must_use]
pub(crate) fn is_identifier_part(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '_' | '$')
        || matches!(c, '\0'..='\u{8}' | '\u{e}'..='\u{1b}' | '\u{7f}'..='\u{9f}')
        || (!c.is_ascii()
            && (unicode_ident::is_xid_continue(c)
                || is_currency(c)
                || is_connector(c)
                || is_format(c)))
}

const fn is_currency(c: char) -> bool {
    matches!(
        c,
        '\u{a2}'..='\u{a5}'
            | '\u{58f}'
            | '\u{60b}'
            | '\u{9f2}'
            | '\u{9f3}'
            | '\u{af1}'
            | '\u{bf9}'
            | '\u{e3f}'
            | '\u{17db}'
            | '\u{20a0}'..='\u{20c0}'
            | '\u{fdfc}'
            | '\u{fe69}'
            | '\u{ff04}'
            | '\u{ffe0}'
            | '\u{ffe1}'
            | '\u{ffe5}'
            | '\u{ffe6}'
    )
}

const fn is_connector(c: char) -> bool {
    matches!(
        c,
        '\u{203f}' | '\u{2040}' | '\u{2054}' | '\u{fe33}' | '\u{fe34}' | '\u{fe4d}'
            ..='\u{fe4f}' | '\u{ff3f}'
    )
}

const fn is_format(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
    )
}

#[must_use]
pub(crate) fn first_line_width(text: &str) -> Option<usize> {
    first_break(text).map(|at| width(span(text, 0, at)))
}

#[must_use]
pub(crate) fn last_line_width(text: &str) -> usize {
    width(text.rsplit(['\n', '\r']).next().unwrap_or(text))
}
