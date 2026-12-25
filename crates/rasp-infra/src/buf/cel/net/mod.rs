/*!
Derived from protovalidate-go, changed and rewritten in Rust.
Copyright 2023-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod ip;
mod uri;

use std::sync::OnceLock;

use regex::Regex;

pub(super) use uri::{is_uri, is_uri_ref};

const EMAIL: &str = r"^[a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*$";

#[derive(Debug, Clone, Copy)]
struct Cursor<'t> {
    text: &'t str,
    at: usize,
}

impl<'t> Cursor<'t> {
    fn new(text: &'t str) -> Self {
        Self { text, at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn is_done(&self) -> bool {
        self.at >= self.text.len()
    }

    fn accept(&mut self, wanted: impl Fn(u8) -> bool) -> bool {
        let found = self.peek().is_some_and(wanted);
        self.at += usize::from(found);
        found
    }

    fn take(&mut self, wanted: u8) -> bool {
        self.accept(|byte| byte == wanted)
    }

    fn skip(&mut self, wanted: impl Fn(u8) -> bool) -> usize {
        let start = self.at;
        while self.accept(&wanted) {}
        self.at - start
    }

    fn since(&self, start: usize) -> &'t str {
        self.text.get(start..self.at).unwrap_or_default()
    }
}

fn plain_number(text: &str, high: u32) -> Option<u32> {
    let known = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !known || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    text.parse().ok().filter(|value| *value <= high)
}

pub(super) fn is_ip(text: &str, version: i64) -> bool {
    match version {
        0 => ip::is_four(text) || ip::is_six(text),
        4 => ip::is_four(text),
        6 => ip::is_six(text),
        _ => false,
    }
}

pub(super) fn is_prefix(text: &str, version: i64, strict: bool) -> bool {
    match version {
        0 => ip::is_six_prefix(text, strict) || ip::is_four_prefix(text, strict),
        4 => ip::is_four_prefix(text, strict),
        6 => ip::is_six_prefix(text, strict),
        _ => false,
    }
}

pub(super) fn is_email(text: &str) -> bool {
    static PATTERN: OnceLock<Option<Regex>> = OnceLock::new();
    PATTERN
        .get_or_init(|| Regex::new(EMAIL).ok())
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(text))
}

pub(super) fn is_hostname(text: &str) -> bool {
    let text = text.strip_suffix('.').unwrap_or(text);
    let is_label = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    let is_number = |label: &str| label.bytes().all(|byte| byte.is_ascii_digit());
    text.len() <= 253
        && text.split('.').all(is_label)
        && !text.rsplit('.').next().is_some_and(is_number)
}

pub(super) fn is_host_and_port(text: &str, required: bool) -> bool {
    let is_port = |port: &str| plain_number(port, 65_535).is_some();
    if let Some(inner) = text.strip_prefix('[') {
        let Some((host, rest)) = inner.rsplit_once(']') else {
            return false;
        };
        return match rest.strip_prefix(':') {
            Some(port) => !port.contains(':') && is_ip(host, 6) && is_port(port),
            None => rest.is_empty() && !required && is_ip(host, 6),
        };
    }
    let is_host = |host: &str| is_hostname(host) || is_ip(host, 4);
    match text.rsplit_once(':') {
        Some((host, port)) => is_host(host) && is_port(port),
        None => !text.is_empty() && !required && is_host(text),
    }
}
