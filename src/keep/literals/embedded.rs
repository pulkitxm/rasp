use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use rustc_hash::{FxHashMap, FxHashSet};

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
const DEEPEST_TEXT: usize = 20;

struct Marks<'a> {
    text: &'a str,
    known: FxHashMap<&'static str, Vec<usize>>,
    ends: FxHashMap<(usize, &'static str), Option<usize>>,
}

impl<'a> Marks<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            known: FxHashMap::default(),
            ends: FxHashMap::default(),
        }
    }

    fn next(&mut self, mark: &'static str, from: usize) -> Option<usize> {
        let text = self.text;
        let places = self
            .known
            .entry(mark)
            .or_insert_with(|| memchr::memmem::find_iter(text.as_bytes(), mark).collect());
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

pub(crate) fn is_a_word_list(text: &str, start: usize, end: usize) -> bool {
    let value = text.get(start..end).unwrap_or("");
    if !value.starts_with(['"', '\'']) || !value.contains('\n') || value.contains(['{', '`', '<']) {
        return false;
    }
    let before = text.get(..start).unwrap_or("").trim_end();
    let Some(before) = before.strip_suffix('=').map(str::trim_end) else {
        return false;
    };
    UNORDERED.iter().any(|name| {
        before
            .len()
            .checked_sub(name.len())
            .and_then(|at| before.split_at_checked(at))
            .is_some_and(|(space, found)| {
                found.eq_ignore_ascii_case(name)
                    && space.ends_with(|c: char| c.is_ascii_whitespace())
            })
    })
}

pub(super) fn open_values(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut lines = Next::new(bytes, b"\n");
    let mut comments = Next::new(bytes, b"*/");
    let mut known = FxHashMap::default();
    let mut seen = FxHashSet::default();
    let mut found = Vec::new();
    for equals in memchr::memchr_iter(b'=', bytes) {
        let mut at = equals + 1;
        let mut path = Vec::new();
        loop {
            if let Some(end) = known.get(&at) {
                at = *end;
                break;
            }
            path.push(at);
            let rest = bytes.get(at..).unwrap_or(&[]);
            let blank = rest.len() - rest.trim_ascii_start().len();
            #[cfg(test)]
            crate::keep::work::add(blank + 1);
            at += blank;
            at = match bytes.get(at..at + 2) {
                Some(b"/*") => comments.after(at + 2),
                Some(b"//") => lines.after(at + 2),
                _ => break,
            };
        }
        if path.len() > 1 {
            known.extend(path.into_iter().skip(1).map(|start| (start, at)));
        }
        let Some(&quote @ (b'"' | b'\'')) = bytes.get(at) else {
            continue;
        };
        if at > equals + 1 && !seen.insert(at) {
            continue;
        }
        let rest = bytes.get(at + 1..).unwrap_or(&[]);
        let end = memchr::memchr(quote, rest).map_or(bytes.len(), |end| at + 1 + end);
        #[cfg(test)]
        crate::keep::work::add(end - at);
        if lines.after(at + 1) <= end {
            found.push(at..end);
        }
    }
    found
}

struct Next<'a> {
    bytes: &'a [u8],
    mark: &'static [u8],
    from: usize,
    end: usize,
}

impl<'a> Next<'a> {
    const fn new(bytes: &'a [u8], mark: &'static [u8]) -> Self {
        Self {
            bytes,
            mark,
            from: 0,
            end: 0,
        }
    }

    fn after(&mut self, at: usize) -> usize {
        let is_known = self.from <= at && at + self.mark.len() <= self.end;
        if !is_known {
            let rest = self.bytes.get(at..).unwrap_or(&[]);
            let found = memchr::memmem::find(rest, self.mark);
            #[cfg(test)]
            crate::keep::work::add(found.unwrap_or(rest.len()));
            self.from = at;
            self.end = found.map_or(self.bytes.len() + self.mark.len(), |found| {
                at + found + self.mark.len()
            });
        }
        self.end
    }
}

pub(super) fn end_of_tag(text: &str, left: &mut usize) -> Option<usize> {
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
                let string = 1 + memchr::memchr(byte, bytes.get(at + 1..)?)?;
                *left = left.checked_sub(string)?;
                at += string;
            }
            _ => {}
        }
        *left = left.checked_sub(1)?;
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
    let mut strings = Strings::default();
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
            at = strings.end_of_short(bytes, at + 1, byte)?;
            continue;
        }
        at += 1;
    }
    None
}

#[derive(Default)]
struct Strings {
    open_until: [usize; 2],
}

impl Strings {
    fn end(&mut self, bytes: &[u8], from: usize, quote: u8) -> usize {
        let [double, single] = &mut self.open_until;
        let open_until = if quote == b'"' { double } else { single };
        if from <= *open_until {
            return from;
        }
        let mut at = from;
        loop {
            #[cfg(test)]
            crate::keep::work::add(1);
            match bytes.get(at) {
                None | Some(b'\n') => {
                    *open_until = at;
                    return from;
                }
                Some(b'\\') if bytes.get(at + 1) != Some(&b'\n') => at += 2,
                Some(&byte) if byte == quote => return at + 1,
                Some(_) => at += 1,
            }
        }
    }

    fn end_of_short(&mut self, bytes: &[u8], from: usize, quote: u8) -> Option<usize> {
        let is_long = bytes.get(from..from + 2) == Some(&[quote, quote]);
        (!is_long).then(|| self.end(bytes, from, quote))
    }
}

pub(super) fn has_a_nested_text(text: &str) -> bool {
    const MARKS: [&str; 4] = ["$\"", "$@\"", "\"\"\"\"", "#region"];
    if !MARKS.iter().any(|open| text.contains(open)) {
        return false;
    }
    let bytes = text.as_bytes();
    let mut strings = Strings::default();
    let mut at = 0;
    while let Some(found) = memchr::memchr3(b'"', b'\'', b'/', bytes.get(at..).unwrap_or(&[])) {
        let start = at + found;
        let after = bytes.get(start + 1..).unwrap_or(&[]);
        let end_after = |mark: &[u8]| {
            let end = memchr::memmem::find(after, mark);
            end.map_or(bytes.len(), |end| start + 1 + end + mark.len())
        };
        at = match (bytes.get(start), after.first()) {
            (Some(b'/'), Some(b'/')) => end_after(b"\n"),
            (Some(b'/'), Some(b'*')) if is_a_directive(bytes, start) => return true,
            (Some(b'/'), Some(b'*')) => end_after(b"*/"),
            (Some(b'\''), _) => strings.end(bytes, start + 1, b'\''),
            (Some(b'"'), _) => {
                let Some(string) = end_of_text(bytes, start, 0, &mut strings) else {
                    return true;
                };
                if string.has_a_string && is_misread(bytes, start..string.end) {
                    return true;
                }
                string.end
            }
            _ => start + 1,
        };
    }
    false
}

fn is_a_directive(bytes: &[u8], at: usize) -> bool {
    let before = bytes.get(at.saturating_sub(LONGEST_TAG)..at).unwrap_or(&[]);
    let line = memchr::memrchr(b'\n', before).and_then(|end| before.get(end..));
    line.unwrap_or(before).trim_ascii_start().starts_with(b"#")
}

fn is_misread(bytes: &[u8], string: Range<usize>) -> bool {
    let from = string.end;
    let text = bytes.get(string).unwrap_or(&[]);
    let has = |text: &[u8], mark: &[u8]| memchr::memmem::find(text, mark).is_some();
    if has(text, b"\n") {
        return true;
    }
    if !has(text, b"\\\"") && !has(text, b"'\"'") {
        return false;
    }
    let rest = bytes.get(from..).unwrap_or(&[]);
    let rest = rest.get(..LONGEST_TAG).unwrap_or(rest);
    let Some(line) = memchr::memchr(b'\n', rest).and_then(|end| rest.get(..end)) else {
        return true;
    };
    has(line, b"@") || has(line, b"\"\"\"")
}

struct Text {
    end: usize,
    has_a_string: bool,
}

fn end_of_text(bytes: &[u8], quote: usize, level: usize, strings: &mut Strings) -> Option<Text> {
    let before = bytes.get(quote.saturating_sub(8)..quote).unwrap_or(&[]);
    let marks = before.iter().rev();
    let marks: Vec<u8> = marks
        .take_while(|byte| matches!(byte, b'$' | b'@'))
        .copied()
        .collect();
    let is_verbatim = marks.contains(&b'@');
    let from = quote + 1;
    let plain = |end: usize| {
        Some(Text {
            end,
            has_a_string: false,
        })
    };
    if !is_verbatim && bytes.get(quote..quote + 3) == Some(b"\"\"\"") {
        let rest = bytes.get(quote..).unwrap_or(&[]);
        let count = rest.iter().take_while(|byte| **byte == b'"').count();
        let (mark, rest) = rest.split_at_checked(count)?;
        let end = memchr::memmem::find(rest, mark);
        let is_long =
            end.is_none_or(|end| rest.get(..end).is_some_and(|text| text.contains(&b'\n')));
        return Some(Text {
            end: end.map_or(bytes.len(), |end| quote + 2 * count + end),
            has_a_string: count > 3 && is_long,
        });
    }
    if !marks.contains(&b'$') {
        return plain(if is_verbatim {
            end_of_verbatim(bytes, from)
        } else {
            strings.end(bytes, from, b'"')
        });
    }
    if level > DEEPEST_TEXT {
        return None;
    }
    end_of_interpolated(bytes, from, is_verbatim, level, strings)
}

fn end_of_verbatim(bytes: &[u8], from: usize) -> usize {
    let mut at = from;
    while let Some(found) = memchr::memchr(b'"', bytes.get(at..).unwrap_or(&[])) {
        #[cfg(test)]
        crate::keep::work::add(found + 1);
        at += found + 1;
        if bytes.get(at) != Some(&b'"') {
            return at;
        }
        at += 1;
    }
    bytes.len()
}

fn end_of_interpolated(
    bytes: &[u8],
    from: usize,
    is_verbatim: bool,
    level: usize,
    strings: &mut Strings,
) -> Option<Text> {
    let mut depth = 0_usize;
    let mut has_a_string = false;
    let mut at = from;
    while let Some(&byte) = bytes.get(at) {
        #[cfg(test)]
        crate::keep::work::add(1);
        let next = bytes.get(at + 1);
        match byte {
            b'\n' if depth == 0 && !is_verbatim => break,
            b'\\' if depth == 0 && !is_verbatim => at += 1,
            b'{' if depth == 0 && next == Some(&b'{') => at += 1,
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'"' if depth == 0 && is_verbatim && next == Some(&b'"') => at += 1,
            b'"' if depth == 0 => {
                let end = at + 1;
                return Some(Text { end, has_a_string });
            }
            b'"' => {
                has_a_string = true;
                at = end_of_text(bytes, at, level + 1, strings)?.end;
                continue;
            }
            b'\'' if depth > 0 => {
                let end = strings.end(bytes, at + 1, byte);
                has_a_string |= bytes.get(at..end).is_some_and(|text| text.contains(&b'"'));
                at = end;
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    let end = at.min(bytes.len());
    Some(Text { end, has_a_string })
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
    let mut open = vec![b'"'];
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        #[cfg(test)]
        crate::keep::work::add(1);
        let next = bytes.get(at + 1);
        match (open.last(), byte) {
            (Some(b'"'), b'\\') => at += 1,
            (Some(b'"'), b'$' | b'%') if next == Some(&b'{') => {
                open.push(b'{');
                at += 1;
            }
            (Some(b'"'), b'"') | (Some(b'{'), b'}') => _ = open.pop(),
            (Some(b'{'), b'<') if open.contains(&b'"') && next == Some(&b'<') => return true,
            (None | Some(b'{'), b'"' | b'{') => open.push(byte),
            _ => {}
        }
        at += 1;
    }
    false
}
