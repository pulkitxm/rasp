use std::collections::HashMap;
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
    "afterprint",
    "afterscriptexecute",
    "animationcancel",
    "animationend",
    "animationiteration",
    "animationstart",
    "auxclick",
    "beforecopy",
    "beforecut",
    "beforeinput",
    "beforepaste",
    "beforeprint",
    "beforetoggle",
    "beforeunload",
    "blur",
    "cancel",
    "canplay",
    "canplaythrough",
    "change",
    "click",
    "close",
    "contextmenu",
    "copy",
    "cuechange",
    "cut",
    "dblclick",
    "drag",
    "dragend",
    "dragenter",
    "dragexit",
    "dragleave",
    "dragover",
    "dragstart",
    "drop",
    "durationchange",
    "emptied",
    "ended",
    "error",
    "focus",
    "focusin",
    "focusout",
    "formdata",
    "fullscreenchange",
    "fullscreenerror",
    "gotpointercapture",
    "hashchange",
    "input",
    "invalid",
    "keydown",
    "keypress",
    "keyup",
    "languagechange",
    "load",
    "loadeddata",
    "loadedmetadata",
    "loadstart",
    "lostpointercapture",
    "message",
    "messageerror",
    "mousedown",
    "mouseenter",
    "mouseleave",
    "mousemove",
    "mouseout",
    "mouseover",
    "mouseup",
    "mousewheel",
    "offline",
    "online",
    "pagehide",
    "pageshow",
    "paste",
    "pause",
    "play",
    "playing",
    "pointercancel",
    "pointerdown",
    "pointerenter",
    "pointerleave",
    "pointermove",
    "pointerout",
    "pointerover",
    "pointerup",
    "popstate",
    "progress",
    "ratechange",
    "readystatechange",
    "reset",
    "resize",
    "scroll",
    "scrollend",
    "search",
    "securitypolicyviolation",
    "seeked",
    "seeking",
    "select",
    "selectionchange",
    "selectstart",
    "slotchange",
    "stalled",
    "storage",
    "submit",
    "suspend",
    "timeupdate",
    "toggle",
    "touchcancel",
    "touchend",
    "touchmove",
    "touchstart",
    "transitioncancel",
    "transitionend",
    "transitionrun",
    "transitionstart",
    "unhandledrejection",
    "unload",
    "volumechange",
    "waiting",
    "webkitanimationend",
    "webkitanimationiteration",
    "webkitanimationstart",
    "webkittransitionend",
    "wheel",
];

const ALPINE: &[&str] = &[
    "anchor",
    "bind",
    "collapse",
    "data",
    "effect",
    "for",
    "html",
    "id",
    "if",
    "init",
    "intersect",
    "mask",
    "model",
    "modelable",
    "on",
    "ref",
    "resize",
    "show",
    "sort",
    "teleport",
    "text",
    "transition",
    "trap",
];

fn is_code(name: &str) -> bool {
    let event = |event: &str| EVENTS.contains(&event);
    let directive = |rest: &str| {
        let word = rest.split([':', '.']).next().unwrap_or(rest);
        ALPINE.contains(&word)
    };
    name.starts_with(['@', ':', '#', '*', '(', '['])
        || name.starts_with("v-")
        || name.strip_prefix("on").is_some_and(event)
        || name.strip_prefix("x-").is_some_and(directive)
}

struct Marks<'a> {
    text: &'a str,
    known: HashMap<&'static str, Vec<usize>>,
    ends: HashMap<(usize, &'static str), Option<usize>>,
}

impl<'a> Marks<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            known: HashMap::new(),
            ends: HashMap::new(),
        }
    }

    fn next(&mut self, mark: &'static str, from: usize) -> Option<usize> {
        let text = self.text;
        let places = self
            .known
            .entry(mark)
            .or_insert_with(|| text.match_indices(mark).map(|(at, _)| at).collect());
        let next = places.partition_point(|at| *at < from);
        places.get(next).copied()
    }

    fn next_code(&mut self, from: usize) -> Option<Range<usize>> {
        let mut found: Option<Range<usize>> = None;
        for (open, close) in [("<%", "%>"), ("{{", "}}")] {
            let Some(start) = self.next(open, from) else {
                continue;
            };
            if let Some(end) = self.next(close, start + open.len())
                && found.as_ref().is_none_or(|found| start < found.start)
            {
                found = Some(start..end + close.len());
            }
        }
        found
    }

    fn end_of_value(&mut self, from: usize, quote: &'static str) -> Option<usize> {
        let mut passed = Vec::new();
        let mut at = from;
        let end = loop {
            if let Some(end) = self.ends.get(&(at, quote)) {
                break *end;
            }
            #[cfg(test)]
            crate::keep::work::add(1);
            passed.push(at);
            let Some(end) = self.next(quote, at) else {
                break None;
            };
            match self.next_code(at) {
                Some(code) if code.start < end => at = code.end,
                _ => break Some(end),
            }
        };
        let ends = passed.into_iter().map(|at| ((at, quote), end));
        self.ends.extend(ends);
        end.or_else(|| self.next(quote, from))
    }
}

pub(super) fn attributes(text: &str) -> Vec<Range<usize>> {
    static START: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"[\s"'}/](?P<name>[\w:@.#*()\[\]$-]+)\s*=\s*(?P<quote>["'])"#).ok()
    });
    let mut found = Vec::new();
    let Some(start) = START.as_ref() else {
        return found;
    };
    let mut marks = Marks::new(text);
    let mut from = 0;
    while let Some(attribute) = start.captures_at(text, from) {
        let (Some(name), Some(quote)) = (attribute.name("name"), attribute.name("quote")) else {
            break;
        };
        let mark = if quote.as_str() == "'" { "'" } else { "\"" };
        let Some(end) = marks.end_of_value(quote.end(), mark) else {
            from = quote.end();
            continue;
        };
        from = end;
        let value = text.get(quote.range().start..end).unwrap_or("");
        if !value.contains('\n') {
            continue;
        }
        let name = name.as_str().to_ascii_lowercase();
        let is_free = if is_code(&name) {
            !value.contains('`')
        } else {
            UNORDERED.contains(&name.as_str())
        };
        if !is_free {
            found.push(quote.start()..end + 1);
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
    let quotes: &[char] = if has_strings {
        &['`', '"', '\'']
    } else {
        &['`']
    };
    let mut marks = Marks::new(text);
    let mut found = Vec::new();
    for (open, close) in [("{{", "}}"), ("{%", "%}")] {
        let mut from = 0;
        while let Some(start) = marks.next(open, from) {
            let Some(end) = marks.next(close, start + open.len()) else {
                break;
            };
            from = end + close.len();
            let held = text.get(start..from).unwrap_or("");
            if held.contains('\n') && held.contains(quotes) {
                found.push(start..from);
            }
        }
    }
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
        before.contains('"') && opens_a_heredoc(code)
    })
}

fn opens_a_heredoc(code: &str) -> bool {
    let bytes = code.as_bytes();
    let mut depth = 1_usize;
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'{' if depth > 0 || at > 0 && bytes.get(at - 1) == Some(&b'$') => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'<' if depth > 0 && bytes.get(at + 1) == Some(&b'<') => return true,
            _ => {}
        }
    }
    false
}
