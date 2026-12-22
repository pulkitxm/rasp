use oxc_markdown_parser::unicode::is_whitespace;

pub fn trim(value: &str) -> &str {
    value.trim_matches(is_whitespace)
}

pub fn trim_end(value: &str) -> &str {
    value.trim_end_matches(is_whitespace)
}

pub fn is_blank(value: &str) -> bool {
    value.chars().all(is_whitespace)
}

pub fn at(value: &str, index: usize) -> u8 {
    value.as_bytes().get(index).copied().unwrap_or(0)
}

pub fn whitespace_len(value: &str, index: usize) -> usize {
    value
        .get(index..)
        .and_then(|rest| rest.chars().next())
        .filter(|&c| is_whitespace(c))
        .map_or(0, char::len_utf8)
}

pub fn skip_whitespace(value: &str, mut index: usize) -> usize {
    loop {
        match whitespace_len(value, index) {
            0 => return index,
            len => index += len,
        }
    }
}

pub fn skip_blank(value: &str, mut index: usize) -> usize {
    while matches!(at(value, index), b' ' | b'\t') {
        index += 1;
    }
    index
}

pub fn skip_byte(value: &str, mut index: usize, byte: u8) -> usize {
    while at(value, index) == byte && index < value.len() {
        index += 1;
    }
    index
}

pub fn find(value: &str, from: usize, byte: u8) -> Option<usize> {
    memchr::memchr(byte, value.as_bytes().get(from..)?).map(|found| found + from)
}

pub fn line_end(value: &str, from: usize) -> usize {
    find(value, from, b'\n').unwrap_or(value.len())
}
