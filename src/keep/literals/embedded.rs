use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::lang::Lang;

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

const EVENTS: &[&str] = &[
    "abort",
    "after",
    "before",
    "blur",
    "change",
    "click",
    "close",
    "context",
    "copy",
    "cut",
    "dbl",
    "drag",
    "drop",
    "error",
    "focus",
    "input",
    "invalid",
    "key",
    "load",
    "message",
    "mouse",
    "page",
    "paste",
    "pointer",
    "reset",
    "resize",
    "scroll",
    "select",
    "submit",
    "toggle",
    "touch",
    "transition",
    "unload",
    "wheel",
];
const ALPINE: &[&str] = &[
    "bind",
    "data",
    "effect",
    "for",
    "html",
    "id",
    "if",
    "init",
    "model",
    "on",
    "show",
    "text",
    "transition",
];

fn starts_with_one_of(name: &str, start: &str, rest: &[&str]) -> bool {
    let after = name.strip_prefix(start);
    after.is_some_and(|after| rest.iter().any(|word| after.starts_with(word)))
}

pub(super) fn attributes(text: &str) -> Vec<Range<usize>> {
    static VALUE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"[\s"'](?P<name>[\w:@.#*()\[\]-]+)\s*=\s*(?P<value>"(?s:<%.*?%>|\{\{.*?\}\}|[^"])*"|'(?s:<%.*?%>|\{\{.*?\}\}|[^'])*')"#).ok()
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
            || name.starts_with("v-")
            || starts_with_one_of(&name, "on", EVENTS)
            || starts_with_one_of(&name, "x-", ALPINE);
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

pub(super) fn braces(text: &str) -> Vec<Range<usize>> {
    static CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"(?is)\A\u{feff}?\s*---\s.*?\n---|<(?:script|style)\b.*?</(?:script|style)")
            .ok()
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
    found.retain(|ticks| {
        text.get(ticks.clone())
            .is_some_and(|held| held.contains('\n'))
    });
    found
}

pub(super) fn double_braces(text: &str, has_strings: bool) -> Vec<Range<usize>> {
    static MARKS: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"(?s)\{\{.*?\}\}|\{%.*?%\}").ok());
    let quotes: &[char] = if has_strings {
        &['`', '"', '\'']
    } else {
        &['`']
    };
    let marks = MARKS.iter().flat_map(|marks| marks.find_iter(text));
    marks
        .filter(|mark| mark.as_str().contains('\n') && mark.as_str().contains(quotes))
        .filter(|mark| has_strings || !mark.as_str().contains("</"))
        .map(|mark| mark.range())
        .collect()
}

pub(super) fn tags(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text.get(from..).and_then(|rest| rest.find("<%")) {
        let start = from + at;
        let rest = text.get(start..).unwrap_or("");
        let end = rest.find("%>").map_or(text.len(), |end| start + end);
        let held = text.get(start..end).unwrap_or("");
        let has_a_string = held.contains(['`', '"', '\'']) || held.contains("<<");
        if held.contains('\n') && has_a_string {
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

pub(super) fn opens_code(lang: Lang, ext: &str, before: &str, string: &str) -> bool {
    let is_marked = |mark: char| before.trim_end_matches(['r', 'R', '@']).ends_with(mark);
    let (open, close) = match lang {
        Lang::Swift => ("\\(", ')'),
        Lang::Kotlin => ("${", '}'),
        Lang::CSharp if is_marked('$') => ("{", '}'),
        Lang::Python if is_marked('f') || is_marked('F') => ("{", '}'),
        Lang::Text if matches!(ext, "scala" | "sc" | "sbt" | "dart" | "groovy" | "gradle") => {
            ("${", '}')
        }
        _ => return false,
    };
    if !["\"\"\"", "'''"]
        .iter()
        .any(|mark| string.starts_with(mark))
    {
        return false;
    }
    let nested = if close == ')' { '(' } else { '{' };
    let mut rest = string;
    while let Some(at) = rest.find(open) {
        let inside = rest.get(at + open.len()..).unwrap_or("");
        if open == "{"
            && let Some(after) = inside.strip_prefix('{')
        {
            rest = after;
            continue;
        }
        let mut depth = 0_usize;
        let end = inside.find(|c: char| {
            if c == nested {
                depth += 1;
            } else if c == close && depth == 0 {
                return true;
            } else if c == close {
                depth -= 1;
            }
            false
        });
        let Some(end) = end else { return true };
        rest = inside.get(end..).unwrap_or("");
    }
    false
}

pub(super) fn has_a_nested_heredoc(text: &str) -> bool {
    text.lines().any(|line| {
        let Some((before, code)) = line.split_once("${") else {
            return false;
        };
        before.contains('"') && code.contains("<<")
    })
}
