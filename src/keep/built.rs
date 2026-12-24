use crate::lang::Lang;

use super::Keep;

const SMALLEST: usize = 500;
const LONG_LINE: usize = 200;
const SHORTEST_AVERAGE: usize = 50;
const MAP_LINK: &str = "sourceMappingURL=";

#[derive(Debug, Default)]
struct Code {
    bytes: usize,
    spaces: usize,
    marks: usize,
}

pub(super) fn by_content(rel: &str, text: &str) -> Option<Keep> {
    let lang = Lang::detect(rel);
    let is_script = lang == Lang::JavaScript;
    if is_script || lang == Lang::Css {
        if is_minified(text, is_script) {
            return Some(Keep::Minified);
        }
        return links_a_map(text).then_some(Keep::Mapped);
    }
    match lang {
        Lang::TypeScript => links_a_map(text).then_some(Keep::Mapped),
        Lang::Json => is_a_map(text).then_some(Keep::Mapped),
        _ => None,
    }
}

fn is_a_map(text: &str) -> bool {
    let start = text.trim_start_matches('\u{feff}');
    let start = start.trim_start_matches(")]}'").trim_start();
    start.starts_with('{')
        && ["\"mappings\"", "\"version\"", "\"sources\""]
            .iter()
            .all(|key| memchr::memmem::find(text.as_bytes(), key.as_bytes()).is_some())
        && serde_json::from_str::<serde_json::Value>(start).is_ok_and(|map| {
            map.get("version").is_some_and(|version| version == 3)
                && map
                    .get("mappings")
                    .is_some_and(serde_json::Value::is_string)
                && map.get("sources").is_some_and(serde_json::Value::is_array)
        })
}

fn links_a_map(text: &str) -> bool {
    let text = text.trim_end();
    let last = text.rsplit('\n').next().unwrap_or(text).trim_start();
    ["//# ", "//@ ", "/*# ", "/*@ "]
        .iter()
        .filter_map(|start| last.strip_prefix(start))
        .filter_map(|comment| comment.trim_start().strip_prefix(MAP_LINK))
        .map(|url| url.trim_end_matches("*/").trim())
        .any(|url| !url.is_empty() && !url.contains([' ', '\t', '"', '\'', '`', '<']))
}

fn is_minified(text: &str, is_script: bool) -> bool {
    let body = without_comments_before(text);
    let lines = memchr::memchr_iter(b'\n', body.as_bytes()).count() + 1;
    if body.len() < SMALLEST || body.len() < lines * SHORTEST_AVERAGE {
        return false;
    }
    let (mut all, mut long) = (0, 0);
    let mut code = Code::default();
    for line in body.lines().map(str::trim_end) {
        if line.trim_start().is_empty() || is_a_comment(line) {
            continue;
        }
        let mut own = Code::default();
        own.read(line, is_script);
        all += own.bytes;
        if line.len() >= LONG_LINE {
            long += own.bytes;
            code.add(&own);
        }
    }
    long >= SMALLEST && long * 5 >= all * 4 && code.is_dense()
}

fn is_a_comment(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("//") || line.starts_with("/*") && line.ends_with("*/")
}

fn without_comments_before(text: &str) -> &str {
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        let after = if let Some(comment) = rest.strip_prefix("/*") {
            comment.split_once("*/").map(|(_, after)| after)
        } else if rest.starts_with("//") || rest.starts_with("#!") {
            rest.split_once('\n').map(|(_, after)| after)
        } else {
            return rest;
        };
        let Some(after) = after else { return "" };
        rest = after.trim_start();
    }
}

impl Code {
    const fn is_dense(&self) -> bool {
        self.spaces * 10 < self.bytes && self.marks >= 8 && self.marks * 100 >= self.bytes
    }

    const fn add(&mut self, other: &Self) {
        self.bytes += other.bytes;
        self.spaces += other.spaces;
        self.marks += other.marks;
    }

    fn read(&mut self, line: &str, is_script: bool) {
        let mut bytes = line.bytes();
        let mut before = b';';
        while let Some(byte) = bytes.next() {
            self.bytes += 1;
            match byte {
                b'"' | b'\'' | b'`' => skip_to(byte, &mut bytes),
                b'/' if is_script && b"(,=:[!&|?{};+-~".contains(&before) => {
                    skip_to(byte, &mut bytes);
                }
                b' ' | b'\t' => self.spaces += 1,
                b';' => self.marks += 1,
                b'(' if is_script => self.marks += 1,
                b'{' if !is_script => self.marks += 1,
                _ => {}
            }
            if !matches!(byte, b' ' | b'\t') {
                before = byte;
            }
        }
    }
}

fn skip_to(end: u8, bytes: &mut std::str::Bytes<'_>) {
    let mut in_class = false;
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' => _ = bytes.next(),
            b'[' if end == b'/' => in_class = true,
            b']' => in_class = false,
            _ if byte == end && !in_class => return,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
