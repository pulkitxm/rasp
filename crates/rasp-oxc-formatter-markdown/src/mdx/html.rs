use crate::parser::unicode::is_whitespace;
use cow_utils::CowUtils;

use super::ahead::{Ahead, Mark};
use super::chars::{at, skip_whitespace, whitespace_len};

fn attribute_value(value: &str, index: usize) -> Option<usize> {
    if let quote @ (b'"' | b'\'') = at(value, index) {
        return super::chars::find(value, index + 1, quote).map(|close| close + 1);
    }
    let len = value[index..]
        .bytes()
        .take_while(|b| *b > b' ' && !matches!(b, b'"' | b'\'' | b'=' | b'<' | b'>' | b'`'))
        .count();
    (len > 0).then_some(index + len)
}

pub fn open_close_tag(value: &str) -> Option<usize> {
    if at(value, 0) != b'<' {
        return None;
    }
    let closing = at(value, 1) == b'/';
    let mut index = if closing { 2 } else { 1 };
    if !at(value, index).is_ascii_alphabetic() {
        return None;
    }
    while at(value, index).is_ascii_alphanumeric() || at(value, index) == b'-' {
        index += 1;
    }
    if closing {
        index = skip_whitespace(value, index);
        return (at(value, index) == b'>').then_some(index + 1);
    }
    loop {
        let next = skip_whitespace(value, index);
        let c = at(value, next);
        if next > index && (c.is_ascii_alphabetic() || matches!(c, b'_' | b':')) {
            index = next;
            while at(value, index).is_ascii_alphanumeric()
                || matches!(at(value, index), b':' | b'.' | b'_' | b'-')
            {
                index += 1;
            }
            let equals = skip_whitespace(value, index);
            if at(value, equals) == b'='
                && let Some(end) = attribute_value(value, skip_whitespace(value, equals + 1))
            {
                index = end;
            }
            continue;
        }
        let end = if c == b'/' { next + 1 } else { next };
        return (at(value, end) == b'>').then_some(end + 1);
    }
}

fn comment(value: &str) -> Option<usize> {
    let rest = value.strip_prefix("<!--")?;
    if rest.starts_with("-->") {
        return Some(7);
    }
    let unit = |index: usize, excluded: &[u8]| {
        let start = if at(rest, index) == b'-' { index + 1 } else { index };
        (start < rest.len() && !excluded.contains(&at(rest, start))).then_some(start + 1)
    };
    let mut index = unit(0, b">-")?;
    loop {
        if rest.as_bytes()[index..].starts_with(b"-->") {
            return Some(4 + index + 3);
        }
        index = unit(index, b"-")?;
    }
}

pub fn is_html_comment(value: &str) -> bool {
    value.match_indices("<!--").any(|(start, _)| comment(&value[start..]).is_some())
}

pub fn tag(value: &str, ahead: &mut Ahead<'_>) -> Option<usize> {
    if let Some(end) = open_close_tag(value) {
        return Some(end);
    }
    if let Some(end) = comment(value) {
        return Some(end);
    }
    if value.starts_with("<?") {
        let end = ahead.find(value, 0, Mark::Byte(b'\n')).unwrap_or(value.len());
        let close = ahead.find(value, 2, Mark::Text("?>"));
        return close.map(|close| close + 2).filter(|close| *close <= end);
    }
    let rest = value.strip_prefix("<!")?;
    if rest.starts_with("[CDATA[") {
        return ahead.find(value, 9, Mark::Text("]]>")).map(|close| close + 3);
    }
    let name = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
    if name == 0 || whitespace_len(rest, name) == 0 {
        return None;
    }
    ahead.find(value, 2 + name, Mark::Byte(b'>')).map(|close| close + 1)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BlockClose {
    RawText,
    Comment,
    Instruction,
    Directive,
    CData,
    EmptyLine,
}

impl BlockClose {
    pub fn test(self, line: &str) -> bool {
        match self {
            Self::RawText => {
                let line = line.cow_to_ascii_lowercase();
                ["</script>", "</pre>", "</style>"].iter().any(|close| line.contains(close))
            }
            Self::Comment => line.contains("-->"),
            Self::Instruction => line.contains("?>"),
            Self::Directive => line.contains('>'),
            Self::CData => line.contains("]]>"),
            Self::EmptyLine => line.is_empty(),
        }
    }
}

fn is_raw_text(line: &str) -> bool {
    let lower = line.cow_to_ascii_lowercase();
    ["<script", "<pre", "<style"].iter().any(|open| {
        lower
            .strip_prefix(open)
            .is_some_and(|rest| rest.chars().next().is_none_or(|c| c == '>' || is_whitespace(c)))
    })
}

fn is_element(line: &str) -> bool {
    let ends = |index: usize| {
        index >= line.len()
            || whitespace_len(line, index) > 0
            || at(line, index) == b'>'
            || (at(line, index) == b'/' && at(line, index + 1) == b'>')
    };
    let start = if at(line, 1) == b'/' { 2 } else { 1 };
    if ends(start) || (start == 2 && ends(1)) {
        return true;
    }
    let mut index = start;
    loop {
        if !at(line, index).is_ascii_alphabetic() {
            return false;
        }
        while at(line, index).is_ascii_alphanumeric() {
            index += 1;
        }
        if at(line, index) != b'.' {
            return ends(index);
        }
        index += 1;
    }
}

pub fn block_open(line: &str) -> Option<(BlockClose, bool)> {
    if is_raw_text(line) {
        return Some((BlockClose::RawText, true));
    }
    if line.starts_with("<!--") {
        return Some((BlockClose::Comment, true));
    }
    if line.starts_with("<?") {
        return Some((BlockClose::Instruction, true));
    }
    if line.starts_with("<!") && at(line, 2).is_ascii_alphabetic() {
        return Some((BlockClose::Directive, true));
    }
    if line.starts_with("<![CDATA[") {
        return Some((BlockClose::CData, true));
    }
    if is_element(line) {
        return Some((BlockClose::EmptyLine, true));
    }
    open_close_tag(line)
        .filter(|&end| skip_whitespace(line, end) == line.len())
        .map(|_| (BlockClose::EmptyLine, false))
}
