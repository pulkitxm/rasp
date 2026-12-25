use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

const UNORDERED: &[&str] = &[
    "class",
    "classname",
    "style",
    "d",
    "points",
    "transform",
    "viewbox",
    "srcset",
    "sizes",
    "rel",
    "media",
];

pub(super) fn attributes(text: &str) -> Vec<Range<usize>> {
    static VALUE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"[\s"'](?P<name>[\w:@.#*()\[\]-]+)\s*=\s*(?P<value>"[^"]*"|'[^']*')"#).ok()
    });
    let Some(value) = VALUE.as_ref() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for attribute in value.captures_iter(text) {
        let (Some(name), Some(value)) = (attribute.name("name"), attribute.name("value")) else {
            continue;
        };
        let name = name.as_str().to_ascii_lowercase();
        let is_code = name.starts_with(['@', ':', '#', '*', '(', '['])
            || ["on", "v-", "x-"]
                .iter()
                .any(|start| name.starts_with(start));
        let is_free = if is_code {
            !value.as_str().contains('`')
        } else {
            UNORDERED.contains(&name.as_str())
        };
        if value.as_str().contains('\n') && !is_free {
            found.push(value.range());
        }
    }
    found
}

pub(super) fn templates(text: &str) -> Vec<Range<usize>> {
    static CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"(?is)\A\s*---\s.*?\n---|<(?:script|style)\b.*?</(?:script|style)").ok()
    });
    let code: Vec<Range<usize>> = CODE
        .iter()
        .flat_map(|code| code.find_iter(text))
        .map(|code| code.range())
        .collect();
    let mut found = Vec::new();
    let mut open: Vec<Option<Range<usize>>> = Vec::new();
    for at in memchr::memchr3_iter(b'{', b'}', b'`', text.as_bytes()) {
        let next = code.partition_point(|part| part.end <= at);
        if code.get(next).is_some_and(|part| part.start <= at) {
            continue;
        }
        match text.as_bytes().get(at) {
            Some(b'{') => open.push(None),
            Some(b'}') => found.extend(open.pop().flatten()),
            _ => {
                if let Some(ticks) = open.last_mut() {
                    let start = ticks.as_ref().map_or(at, |ticks| ticks.start);
                    *ticks = Some(start..at + 1);
                }
            }
        }
    }
    found.extend(open.into_iter().flatten());
    found.retain(|ticks| {
        text.get(ticks.clone())
            .is_some_and(|held| held.contains('\n'))
    });
    found
}

pub(super) fn tags(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text.get(from..).and_then(|rest| rest.find("<%")) {
        let start = from + at;
        let rest = text.get(start..).unwrap_or("");
        let end = rest.find("%>").map_or(text.len(), |end| start + end);
        let held = text.get(start..end).unwrap_or("");
        if held.contains('\n') && held.contains(['`', '"', '\'']) {
            found.push(start..end);
        }
        from = end.max(start + 2);
    }
    found
}

pub(super) fn after_the_halt(text: &str, strings: &[Range<usize>]) -> Option<Range<usize>> {
    static HALT: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"(?im)(?:^|[;{}]|<\?php|<\?)\s*__halt_compiler\s*\(\s*\)\s*(?:;|\?>)").ok()
    });
    let is_code = |at: usize| !strings.iter().any(|string| string.contains(&at));
    let mut halts = HALT.as_ref()?.find_iter(text);
    let halt = halts.find(|halt| is_code(halt.end() - 1))?;
    Some(halt.end()..text.len() + 1)
}
