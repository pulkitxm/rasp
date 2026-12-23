use std::path::Path;
use std::sync::LazyLock;

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use regex::Regex;

use super::parse::{pattern_length, quoted_length, starts_pattern};

const OPEN: &str = "<script";
const CLOSE: &str = "</script";
const MOST_READ_TWICE: usize = 4 * 1024 * 1024;

type Range = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Syntax {
    Page,
    Component,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Script {
    pub(super) tag: Range,
    pub(super) body: Range,
    is_certain: bool,
}

fn within(source: &str, range: Range) -> &str {
    source.get(range.0..range.1).unwrap_or("")
}

fn hide(out: &mut String, text: &str) {
    for ch in text.chars() {
        if ch == '\n' {
            out.push(ch);
        } else {
            out.extend(std::iter::repeat_n(' ', ch.len_utf8()));
        }
    }
}

pub(super) fn blank(source: &str, keep: &[Range]) -> String {
    let mut out = String::with_capacity(source.len());
    let mut from = 0;
    for (start, end) in keep {
        hide(&mut out, within(source, (from, *start)));
        out.push_str(within(source, (*start, *end)));
        from = *end;
    }
    hide(&mut out, source.get(from..).unwrap_or(""));
    out
}

fn apart(source: &str, keep: &[Range]) -> String {
    let mut text = blank(source, keep);
    for (_, end) in keep {
        if source.get(*end..).is_some_and(|rest| rest.starts_with('<')) {
            text.replace_range(*end..=*end, ";");
        }
    }
    text
}

pub(super) fn scripts(source: &str, start: usize, syntax: Syntax) -> Vec<Script> {
    let lower = (syntax == Syntax::Page).then(|| source.to_ascii_lowercase());
    let text = lower.as_deref().unwrap_or(source);
    let find = |from: usize, what: &str| {
        text.get(from..)
            .and_then(|rest| memchr::memmem::find(rest.as_bytes(), what.as_bytes()))
            .map(|at| from + at)
    };
    let quoted = if syntax == Syntax::Component {
        quoted(source, start)
    } else {
        Vec::new()
    };
    let mut found = Vec::new();
    let mut from = start;
    while let Some(open) = find(from, OPEN) {
        from = open + OPEN.len();
        let limit = quoted
            .iter()
            .filter_map(|ranges| ranges.get(ranges.partition_point(|(_, end)| *end <= open)))
            .filter(|(start, _)| *start <= open)
            .map(|(_, end)| *end)
            .min();
        let last = limit.unwrap_or(text.len());
        let Some((end, is_closed)) =
            tag_end(text.as_bytes(), from, syntax).filter(|(end, _)| *end <= last)
        else {
            continue;
        };
        let close = if is_closed {
            end
        } else {
            find(end, CLOSE).unwrap_or(last).min(last)
        };
        found.push(Script {
            tag: (from, end - 1),
            body: (end, close),
            is_certain: limit.is_none(),
        });
        from = close;
    }
    found
}

fn tag_end(bytes: &[u8], from: usize, syntax: Syntax) -> Option<(usize, bool)> {
    if !matches!(bytes.get(from)?, b'>' | b'/') && !bytes.get(from)?.is_ascii_whitespace() {
        return None;
    }
    let is_component = syntax == Syntax::Component;
    let mut at = from;
    let mut is_value = false;
    loop {
        let rest = bytes.get(at..)?;
        let byte = *rest.first()?;
        if byte == b'>' {
            let is_closed = is_component && bytes.get(at - 1) == Some(&b'/');
            return Some((at + 1, is_closed));
        }
        at += match byte {
            b'"' | b'\'' if is_value => memchr::memchr(byte, rest.get(1..)?)? + 2,
            b'`' if is_value && is_component => quoted_length(rest, byte),
            b'{' if is_component => braces_length(rest).unwrap_or(1),
            _ => 1,
        };
        is_value = byte == b'=' || is_value && byte.is_ascii_whitespace();
    }
}

fn braces_length(bytes: &[u8]) -> Option<usize> {
    let mut open: Vec<u8> = Vec::new();
    let mut at = 0;
    loop {
        let rest = bytes.get(at..)?;
        let byte = *rest.first()?;
        if open.last() == Some(&b'`') {
            at += match byte {
                b'\\' => 2,
                b'$' if rest.starts_with(b"${") => {
                    open.push(b'{');
                    2
                }
                b'`' => {
                    _ = open.pop();
                    1
                }
                _ => 1,
            };
            continue;
        }
        at += match byte {
            b'{' | b'`' => {
                open.push(byte);
                1
            }
            b'}' => {
                _ = open.pop();
                1
            }
            b'"' | b'\'' => quoted_length(rest, byte),
            b'/' if rest.starts_with(b"//") => memchr::memchr(b'\n', rest)?,
            b'/' if rest.starts_with(b"/*") => memchr::memmem::find(rest, b"*/")? + 2,
            b'/' if starts_pattern(bytes.get(..at)?) => pattern_length(rest),
            _ => 1,
        };
        if open.is_empty() {
            return Some(at);
        }
    }
}

fn holds_code(tag: &str) -> bool {
    static KIND: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"(?:^|\s)(?:type|lang)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#).ok()
    });
    KIND.as_ref().is_none_or(|kind| {
        kind.captures_iter(tag).all(|found| {
            let value = found
                .iter()
                .skip(1)
                .flatten()
                .next()
                .map_or("", |value| value.as_str())
                .trim();
            matches!(
                value,
                "" | "module" | "js" | "jsx" | "ts" | "tsx" | "babel" | "text/babel" | "text/jsx"
            ) || ["javascript", "typescript", "ecmascript"]
                .iter()
                .any(|name| value.contains(name))
        })
    })
}

fn is_plain_typescript(tag: &str) -> bool {
    static LANG: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"(?:^|\s)lang\s*=\s*["']?\s*(?:ts|typescript)\s*(?:["'\s]|$)"#).ok()
    });
    LANG.as_ref().is_some_and(|lang| lang.is_match(tag))
}

fn quoted(source: &str, start: usize) -> Vec<Vec<Range>> {
    [("<!--", 0), ("{@html", 0), ("set:html={", 9), ("{/*", 0)]
        .map(|(open, lead)| {
            let mut ranges = Vec::new();
            let mut from = start;
            while let Some(at) = source.get(from..).and_then(|rest| rest.find(open)) {
                let start = from + at + lead;
                let rest = source.get(start..).unwrap_or("");
                let length = if open == "<!--" {
                    rest.find("-->").map(|at| at + 3)
                } else {
                    braces_length(rest.as_bytes())
                };
                let Some(length) = length else {
                    break;
                };
                ranges.push((start, start + length));
                from = start + length;
            }
            ranges
        })
        .into()
}

fn parses(text: &str) -> bool {
    [SourceType::tsx(), SourceType::ts()]
        .into_iter()
        .any(|kind| {
            !Parser::new(&Allocator::default(), text, kind)
                .parse()
                .fatal_error
        })
}

fn component(source: &str, start: usize) -> Vec<Script> {
    let mut found = scripts(source, start, Syntax::Component);
    found.retain(|script| {
        script.is_certain && holds_code(within(source, script.tag))
            || parses(within(source, script.body))
    });
    found
}

fn frontmatter(source: &str) -> Option<Range> {
    let mut start = source.trim_start_matches('\u{feff}').trim_start();
    while let Some((_, after)) = start
        .strip_prefix("<!--")
        .and_then(|comment| comment.split_once("-->"))
    {
        start = after.trim_start();
    }
    let rest = start.strip_prefix("---")?;
    let open = source.len() - rest.len();
    let end = rest.find("\n---")?;
    Some((open, open + end))
}

fn mdx(source: &str) -> Vec<Range> {
    let mut keep = Vec::new();
    let mut lines = Vec::new();
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        lines.push((offset, line));
        offset += line.len();
    }
    let ends: Vec<usize> = lines
        .iter()
        .filter(|(_, line)| line.trim().is_empty())
        .map(|(at, _)| *at)
        .chain([source.len()])
        .collect();
    let mut budget = MOST_READ_TWICE;
    let mut fence: Option<&str> = None;
    let mut from = 0;
    for (at, line) in lines {
        if at < from {
            continue;
        }
        let trimmed = line.trim_start();
        let after = trimmed.trim_start_matches(['`', '~']);
        let marks = trimmed.get(..trimmed.len() - after.len()).unwrap_or("");
        let is_fence = marks.starts_with("```") && !after.contains('`') || marks.starts_with("~~~");
        match fence {
            Some(open) if is_fence && marks.starts_with(open) && after.trim().is_empty() => {
                fence = None;
            }
            None if is_fence => fence = Some(marks),
            _ => {}
        }
        if fence.is_some() || !(trimmed.starts_with("import ") || trimmed.starts_with("export ")) {
            continue;
        }
        let mut later = ends.iter().skip(ends.partition_point(|end| *end <= at));
        let mut end = later.next().copied().unwrap_or(source.len());
        let first = within(source, (at, end));
        from = end;
        let may_go_on = first.contains(['(', '[', '{', '`']) || first.trim_end().ends_with('=');
        let mut is_whole = parses(first);
        while !is_whole
            && may_go_on
            && budget > 0
            && let Some(next) = later.next()
        {
            let text = within(source, (at, *next));
            budget = budget.saturating_sub(text.len());
            is_whole = parses(text);
            if is_whole {
                end = *next;
                from = end;
            }
        }
        if is_whole || is_code(first) || may_go_on && budget == 0 {
            keep.push((at, end));
        }
    }
    keep
}

fn is_code(text: &str) -> bool {
    static CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(
            r#"^\s*import\s+(?:type\s+)?(?:[\w$]+\s*,\s*)?(?:\{|\*\s*as\b)|^\s*import\s+(?:(?:type\s+)?[\w$]+\s+from\s*)?["'][^"'\n]*["'][ \t]*(?:;|[\r\n]|$)|^\s*export\s+(?:default\s+)?(?:async\s+)?(?:(?:const|let|var|function\s*\*?|class|type|interface|enum)\s+[\w$]+\s*[=(<{:]|function\s*\*?\s*\(|[({*])"#,
        )
        .ok()
    });
    CODE.as_ref().is_none_or(|code| code.is_match(text))
}

pub(super) fn script_source(path: &Path, source: &str) -> Option<(String, [SourceType; 2])> {
    let is_astro = match path.extension().and_then(|e| e.to_str()) {
        Some("vue" | "svelte") => false,
        Some("astro") => true,
        Some("mdx") => {
            let text = blank(source, &mdx(source));
            return Some((text, [SourceType::tsx(), SourceType::ts()]));
        }
        _ => return None,
    };
    let front = is_astro.then(|| frontmatter(source)).flatten();
    let found = component(source, front.map_or(0, |(_, end)| end));
    let is_typescript = found
        .iter()
        .any(|script| is_plain_typescript(within(source, script.tag)));
    let kinds = if is_typescript {
        [SourceType::ts(), SourceType::tsx()]
    } else {
        [SourceType::tsx(), SourceType::ts()]
    };
    let keep: Vec<Range> = front
        .into_iter()
        .chain(found.iter().map(|script| script.body))
        .collect();
    Some((apart(source, &keep), kinds))
}

#[cfg(test)]
mod tests;
