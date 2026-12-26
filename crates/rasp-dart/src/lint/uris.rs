use std::fmt::Write as _;

const REPLACED: char = '\\';

pub(super) struct Uri<'a> {
    pub(super) scheme: Option<&'a str>,
    path: &'a str,
    rest: &'a str,
}

fn is_unreserved(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.' | b'_' | b'~')
}

fn is_allowed(c: u8) -> bool {
    is_unreserved(c) || b"!$&'()*+,;=:@/".contains(&c)
}

fn escape(text: &str, also: Option<u8>) -> String {
    let bytes = text.as_bytes();
    let mut escaped = String::new();
    let mut at = 0;
    while let Some(&c) = bytes.get(at) {
        at += 1;
        if is_allowed(c) || also == Some(c) {
            escaped.push(c.into());
            continue;
        }
        if c == b'\\' && also.is_none() {
            escaped.push('/');
            continue;
        }
        let digits = text
            .get(at..at + 2)
            .filter(|digits| c == b'%' && digits.bytes().all(|c| c.is_ascii_hexdigit()));
        let value = digits.and_then(|digits| u8::from_str_radix(digits, 16).ok());
        at += digits.map_or(0, str::len);
        let value = value.unwrap_or(c);
        if digits.is_some() && is_unreserved(value) {
            escaped.push(value.into());
        } else {
            _ = write!(escaped, "%{value:02X}");
        }
    }
    escaped
}

fn has_dot_segments(path: &str) -> bool {
    path.starts_with('.') || path.contains("/.")
}

fn without_dot_segments(path: &str) -> String {
    if !has_dot_segments(path) {
        return path.to_owned();
    }
    let mut output = Vec::new();
    let mut ends_with_dots = false;
    for segment in path.split('/') {
        ends_with_dots = matches!(segment, "." | "..");
        match segment {
            ".." => {
                if output.pop().is_some() && output.is_empty() {
                    output.push("");
                }
            }
            "." => {}
            _ => output.push(segment),
        }
    }
    if ends_with_dots {
        output.push("");
    }
    output.join("/")
}

fn relative_without_dot_segments(path: &str) -> String {
    if !has_dot_segments(path) {
        return path.to_owned();
    }
    let mut output = Vec::new();
    let mut ends_with_dots = false;
    for segment in path.split('/') {
        ends_with_dots = matches!(segment, "." | "..");
        match segment {
            ".." => {
                if output.last().is_none_or(|last| *last == "..") {
                    output.push("..");
                } else {
                    _ = output.pop();
                }
            }
            "." => {}
            "" if output.is_empty() => output.push("./"),
            _ => output.push(segment),
        }
    }
    if output.is_empty() {
        return "./".to_owned();
    }
    if ends_with_dots {
        output.push("");
    }
    output.join("/")
}

impl<'a> Uri<'a> {
    pub(super) fn new(text: &'a str) -> Option<Self> {
        let end = text.find([':', '/', '?', '#', REPLACED]);
        let (scheme, after) = match end {
            Some(end) if text[end..].starts_with(':') => (Some(&text[..end]), &text[end + 1..]),
            _ => (None, text),
        };
        let is_valid = scheme.is_none_or(|scheme| {
            scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
        });
        let (path, rest) = after.split_at(after.find(['?', '#']).unwrap_or(after.len()));
        is_valid.then_some(Self { scheme, path, rest })
    }

    fn has_authority(&self) -> bool {
        self.path.starts_with("//")
    }

    fn normal(&self) -> String {
        let path = escape(self.path, None);
        let mut normal = self.scheme.map_or_else(String::new, |scheme| {
            format!("{}:", scheme.to_ascii_lowercase())
        });
        if self.scheme.is_none() && !path.starts_with('/') {
            normal.push_str(&relative_without_dot_segments(&path));
        } else {
            normal.push_str(&without_dot_segments(&path));
        }
        let (query, fragment) = self
            .rest
            .split_at(self.rest.find('#').unwrap_or(self.rest.len()));
        for part in [query, fragment] {
            if let Some((mark, text)) = part.split_at_checked(1) {
                normal.push_str(mark);
                normal.push_str(&escape(text, Some(b'?')));
            }
        }
        normal
    }

    pub(super) fn is_simple(&self, text: &str, package: &str, from: &str) -> Option<bool> {
        if self.has_authority() {
            return None;
        }
        if self.normal() != text {
            return Some(false);
        }
        if self.scheme.is_some() || self.path.is_empty() || self.path.starts_with('/') {
            return Some(true);
        }
        let folder = from.rsplit_once('/').map_or("", |(folder, _)| folder);
        let target = without_dot_segments(&format!("{folder}/{}", self.path));
        let base: Vec<&str> = segments(package).chain(segments(folder)).collect();
        let target: Vec<&str> = segments(package).chain(segments(&target)).collect();
        let shared = base
            .iter()
            .zip(&target)
            .take_while(|(left, right)| left == right)
            .count();
        let up = std::iter::repeat_n("..", base.len() - shared);
        let short: Vec<&str> = up.chain(target[shared..].iter().copied()).collect();
        Some(short.join("/") == text)
    }
}

fn segments(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').filter(|segment| !segment.is_empty())
}

#[cfg(test)]
mod tests {
    use super::Uri;

    fn is_simple(uri: &str, from: &str) -> Option<bool> {
        Uri::new(uri).unwrap().is_simple(uri, "app", from)
    }

    #[test]
    fn simple_uris() {
        for uri in [
            "a.dart",
            "../b/a.dart",
            "package:a/b.dart",
            "dart:io",
            "/a.dart",
            "a%20b.dart",
        ] {
            assert_eq!(is_simple(uri, "/src/c.dart"), Some(true), "{uri}");
        }
        assert_eq!(is_simple("../a.dart", "/src/c.dart"), Some(true));
        assert_eq!(is_simple("../lib/a.dart", "/c.dart"), Some(false));
        for uri in [
            "./a.dart",
            "%41.dart",
            "a b.dart",
            "a//b.dart",
            "../src/a.dart",
            "../../../a.dart",
            "Package:a/b.dart",
            "package:a/../b.dart",
            "a.dart?b",
            "/../a.dart",
            "é.dart",
        ] {
            assert_eq!(is_simple(uri, "/src/c.dart"), Some(false), "{uri}");
        }
    }
}
