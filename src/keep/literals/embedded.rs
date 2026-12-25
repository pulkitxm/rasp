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
        || name.starts_with("on:")
        || name.strip_prefix("on").is_some_and(event)
        || name.strip_prefix("x-").is_some_and(directive)
}

const LONGEST_TAG: usize = 500;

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

pub(super) fn open_values(text: &str) -> Vec<Range<usize>> {
    static OPEN: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(
            r#"=(?:\s|/\*[^*]*\*/|//[^\n]*\n)*(?:(?P<double>"[^"\n]*\n)|(?P<single>'[^'\n]*\n))"#,
        )
        .ok()
    });
    let values = OPEN.iter().flat_map(|open| open.captures_iter(text));
    values
        .filter_map(|value| {
            let double = value.name("double").map(|value| (value, b'"'));
            let (start, quote) =
                double.or_else(|| value.name("single").map(|value| (value, b'\'')))?;
            let rest = text.as_bytes().get(start.end()..)?;
            let end = memchr::memchr(quote, rest).unwrap_or(rest.len());
            Some(start.start()..start.end() + end)
        })
        .collect()
}

pub(super) fn end_of_tag(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        #[cfg(test)]
        crate::keep::work::add(1);
        match byte {
            b'>' if depth == 0 => return Some(at),
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'"' | b'\'' => {
                at += 1 + memchr::memchr(byte, bytes.get(at + 1..)?)?;
            }
            _ => {}
        }
        at += 1;
    }
    None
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
    let last_tick = memchr::memrchr(b'`', text.as_bytes()).map_or(0, |at| at + 1);
    let mut from = 0;
    for at in memchr::memchr3_iter(b'{', b'}', b'`', text.as_bytes()) {
        if at < from {
            continue;
        }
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
                    if starts_a_template(text, at) {
                        let end = template_end(text, at + 1).unwrap_or(last_tick);
                        found.push(at..end);
                        from = end;
                    }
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

fn starts_a_template(text: &str, at: usize) -> bool {
    let from = at.saturating_sub(LONGEST_TAG);
    let before = text
        .as_bytes()
        .get(from..at)
        .unwrap_or(&[])
        .trim_ascii_end();
    let Some(before) = before.strip_suffix(b">") else {
        return true;
    };
    let tag = memchr::memrchr2(b'<', b'>', before).and_then(|start| before.get(start..));
    !tag.is_some_and(|tag| {
        matches!(tag, [b'<', b'/', ..])
            || matches!(tag, [b'<', name, ..] if name.is_ascii_alphabetic())
    })
}

fn template_end(text: &str, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut code: Vec<usize> = Vec::new();
    let mut at = from;
    while let Some(byte) = bytes.get(at) {
        #[cfg(test)]
        crate::keep::work::add(1);
        match (byte, code.last_mut()) {
            (b'\\', None) => at += 1,
            (b'`', None) => return Some(at + 1),
            (b'$', None) if bytes.get(at + 1) == Some(&b'{') => {
                code.push(0);
                at += 1;
            }
            (b'`', Some(_)) => return None,
            (b'{', Some(depth)) => *depth += 1,
            (b'}', Some(0)) => drop(code.pop()),
            (b'}', Some(depth)) => *depth -= 1,
            _ => {}
        }
        at += 1;
    }
    None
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
        let code = held.get(2..).unwrap_or("");
        let has_a_string = code.contains(['`', '"', '\'', '%']) || code.contains("<<");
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
    let marked = before.trim_end_matches(['r', 'R', '@']);
    let dollars = marked.len() - marked.trim_end_matches('$').len();
    let (open, close) = match lang {
        Lang::Swift => ("\\(".to_owned(), b')'),
        Lang::Kotlin => ("${".to_owned(), b'}'),
        Lang::CSharp if dollars > 0 => ("{".repeat(dollars), b'}'),
        Lang::Python if marked.ends_with(['f', 'F', 't', 'T']) => ("{".to_owned(), b'}'),
        Lang::Text if matches!(ext, "scala" | "sc" | "sbt" | "dart" | "groovy" | "gradle") => {
            ("${".to_owned(), b'}')
        }
        _ => return false,
    };
    let is_plain = string.starts_with("'''") && matches!(ext, "groovy" | "gradle");
    if is_plain
        || !["\"\"\"", "'''"]
            .iter()
            .any(|mark| string.starts_with(mark))
    {
        return false;
    }
    let mut rest = string;
    while let Some(at) = rest.find(&open) {
        let inside = rest.get(at + open.len()..).unwrap_or("");
        if open == "{"
            && let Some(after) = inside.strip_prefix('{')
        {
            rest = after;
            continue;
        }
        let Some(end) = end_of_code(inside, close) else {
            return true;
        };
        rest = inside.get(end..).unwrap_or("");
    }
    false
}

fn end_of_code(text: &str, close: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    let open = if close == b')' { b'(' } else { b'{' };
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        #[cfg(test)]
        crate::keep::work::add(1);
        if byte == close && depth == 0 {
            return Some(at);
        }
        if byte == close {
            depth -= 1;
        } else if byte == open {
            depth += 1;
        } else if matches!(byte, b'"' | b'\'') {
            at = end_of_string(bytes, at + 1, byte)?;
            continue;
        }
        at += 1;
    }
    None
}

fn end_of_string(bytes: &[u8], from: usize, quote: u8) -> Option<usize> {
    let mut at = from;
    loop {
        match bytes.get(at) {
            None | Some(b'\n') => return Some(from),
            Some(b'\\') => at += 2,
            Some(&byte) if byte == quote => {
                let is_long = at == from && bytes.get(at + 1) == Some(&quote);
                return (!is_long).then_some(at + 1);
            }
            Some(_) => at += 1,
        }
    }
}

pub(super) fn has_a_nested_text(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(found) = memchr::memchr(b'$', bytes.get(at..).unwrap_or(&[])) {
        let mark = at + found;
        let rest = bytes.get(mark + 1..).unwrap_or(&[]);
        let is_after_at = mark > 0 && bytes.get(mark - 1) == Some(&b'@');
        let (from, is_verbatim) = match rest {
            [b'"', b'"', b'"', ..] => {
                at = mark + 1;
                continue;
            }
            [b'"', ..] => (mark + 2, is_after_at),
            [b'@', b'"', ..] => (mark + 3, true),
            _ => {
                at = mark + 1;
                continue;
            }
        };
        let Some(end) = end_of_interpolated(bytes, from, is_verbatim) else {
            return true;
        };
        at = end;
    }
    false
}

fn end_of_interpolated(bytes: &[u8], from: usize, is_verbatim: bool) -> Option<usize> {
    let mut depth = 0_usize;
    let mut has_a_string = false;
    let mut at = from;
    while let Some(&byte) = bytes.get(at) {
        #[cfg(test)]
        crate::keep::work::add(1);
        let next = bytes.get(at + 1);
        match byte {
            b'\n' if depth == 0 && !is_verbatim => return Some(at),
            b'\\' if depth == 0 && !is_verbatim => at += 1,
            b'{' if depth == 0 && next == Some(&b'{') => at += 1,
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'"' if depth == 0 && is_verbatim && next == Some(&b'"') => at += 1,
            b'"' if depth == 0 => {
                let is_cut = has_a_string && bytes.get(from..at)?.contains(&b'\n');
                return (!is_cut).then_some(at + 1);
            }
            b'"' if at > 0 && matches!(bytes.get(at - 1), Some(b'@' | b'$')) => return None,
            b'"' | b'\'' if depth > 0 => {
                has_a_string |= byte == b'"';
                at = end_of_string(bytes, at + 1, byte)?;
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    Some(bytes.len())
}

pub(super) fn has_a_nested_heredoc(text: &str) -> bool {
    text.lines().any(|line| {
        let start = [line.find("${"), line.find("%{")]
            .into_iter()
            .flatten()
            .min();
        let Some((before, code)) = start.and_then(|start| line.split_at_checked(start)) else {
            return false;
        };
        before.contains('"') && opens_a_heredoc(code)
    })
}

fn opens_a_heredoc(code: &str) -> bool {
    let bytes = code.as_bytes();
    let mut depth = 0_usize;
    let mut last = b' ';
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'{' if depth > 0 || matches!(last, b'$' | b'%') => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'<' if depth > 0 && bytes.get(at + 1) == Some(&b'<') => return true,
            b'"' if depth > 0 => {
                at = end_of_string(bytes, at + 1, byte).unwrap_or(at + 1);
                last = byte;
                continue;
            }
            _ => {}
        }
        last = byte;
        at += 1;
    }
    false
}
