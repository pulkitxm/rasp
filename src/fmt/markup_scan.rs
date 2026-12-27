const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];
const MAY_STAY_OPEN: [&str; 18] = [
    "colgroup", "dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc", "tbody",
    "td", "tfoot", "th", "thead", "tr", "caption",
];
const RAW: [&str; 4] = ["script", "style", "textarea", "title"];

const MOST_LEVELS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialect {
    Vue,
    Svelte,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Script<'a> {
    pub(super) attributes: &'a str,
    pub(super) start: usize,
    pub(super) end: usize,
}

struct Tag<'a> {
    name: &'a str,
    attributes: &'a str,
    is_closing: bool,
    is_empty: bool,
    end: usize,
}

struct Scan<'a> {
    text: &'a str,
    dialect: Dialect,
    at: usize,
}

impl<'a> Scan<'a> {
    fn byte(&self, at: usize) -> Option<u8> {
        self.text.as_bytes().get(at).copied()
    }

    fn starts_with(&self, at: usize, part: &str) -> bool {
        let bytes = self.text.as_bytes();
        bytes
            .get(at..at + part.len())
            .is_some_and(|found| found.eq_ignore_ascii_case(part.as_bytes()))
    }

    fn after(&self, at: usize, part: &str) -> usize {
        self.text
            .get(at..)
            .and_then(|rest| rest.find(part))
            .map_or(self.text.len(), |found| at + found + part.len())
    }

    fn after_a_string(&self, at: usize, quote: u8, ends_at_a_line: bool) -> usize {
        let mut at = at + 1;
        while let Some(byte) = self.byte(at) {
            at += 1;
            match byte {
                b'\\' if ends_at_a_line => at += 1,
                b'\n' if ends_at_a_line => return at,
                _ if byte == quote => return at,
                _ => {}
            }
        }
        self.text.len()
    }

    fn after_braces(&self, at: usize) -> usize {
        let mut open = vec![b'{'];
        let mut at = at + 1;
        while let (Some(within), Some(byte)) = (open.last().copied(), self.byte(at)) {
            if within == b'`' {
                match byte {
                    b'\\' => at += 1,
                    b'`' => drop(open.pop()),
                    b'$' if self.byte(at + 1) == Some(b'{') => {
                        open.push(b'{');
                        at += 1;
                    }
                    _ => {}
                }
                at += 1;
                continue;
            }
            match byte {
                b'"' | b'\'' => {
                    at = self.after_a_string(at, byte, true);
                    continue;
                }
                b'/' if self.byte(at + 1) == Some(b'/') => {
                    at = self.after(at, "\n");
                    continue;
                }
                b'/' if self.byte(at + 1) == Some(b'*') => {
                    at = self.after(at + 2, "*/");
                    continue;
                }
                b'`' | b'{' => open.push(byte),
                b'}' => drop(open.pop()),
                _ => {}
            }
            at += 1;
        }
        at.min(self.text.len())
    }

    fn tag(&self, at: usize) -> Option<Tag<'a>> {
        let is_closing = self.byte(at + 1) == Some(b'/');
        let start = at + 1 + usize::from(is_closing);
        if !self.byte(start)?.is_ascii_alphabetic() {
            return None;
        }
        let mut end = start;
        while self
            .byte(end)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && byte != b'>' && byte != b'/')
        {
            end += 1;
        }
        let name = self.text.get(start..end)?;
        let mut last = end;
        let mut at = end;
        while let Some(byte) = self.byte(at) {
            match byte {
                b'>' => {
                    return Some(Tag {
                        name,
                        attributes: self.text.get(end..at)?,
                        is_closing,
                        is_empty: self.byte(last) == Some(b'/') && last >= end,
                        end: at + 1,
                    });
                }
                b'"' | b'\'' => {
                    last = at;
                    at = self.after_a_string(at, byte, false);
                    continue;
                }
                b'{' if self.dialect == Dialect::Svelte => {
                    last = at;
                    at = self.after_braces(at);
                    continue;
                }
                _ if byte.is_ascii_whitespace() => {}
                _ => last = at,
            }
            at += 1;
        }
        Some(Tag {
            name,
            attributes: "",
            is_closing,
            is_empty: true,
            end: self.text.len(),
        })
    }

    fn end_of_raw(&self, from: usize, name: &str) -> Option<usize> {
        let bytes = self.text.as_bytes();
        let mut at = from;
        while let Some(found) = memchr::memchr(b'<', bytes.get(at..)?) {
            at += found;
            let after = at + 2 + name.len();
            if self.byte(at + 1) == Some(b'/')
                && self.starts_with(at + 2, name)
                && self
                    .byte(after)
                    .is_none_or(|byte| byte == b'>' || byte == b'/' || byte.is_ascii_whitespace())
            {
                return Some(at);
            }
            at += 1;
        }
        None
    }
}

impl<'a> Iterator for Scan<'a> {
    type Item = Script<'a>;

    fn next(&mut self) -> Option<Script<'a>> {
        let mut open: Vec<&str> = Vec::new();
        while let Some(byte) = self.byte(self.at) {
            if byte == b'{' && self.dialect == Dialect::Svelte {
                self.at = self.after_braces(self.at);
                continue;
            }
            if byte != b'<' {
                self.at += 1;
                continue;
            }
            if self.starts_with(self.at, "<!--") {
                self.at = self.after(self.at + 4, "-->");
                continue;
            }
            let Some(tag) = self.tag(self.at) else {
                self.at += 1;
                continue;
            };
            self.at = tag.end;
            let is = |known: &&str| tag.name.eq_ignore_ascii_case(known);
            if tag.is_closing {
                let above = open.len().saturating_sub(MOST_LEVELS);
                let near = open.get(above..).unwrap_or_default();
                if let Some(at) = near.iter().rposition(is) {
                    open.truncate(above + at);
                }
                continue;
            }
            if tag.is_empty || VOID.iter().any(is) {
                continue;
            }
            let is_a_block = self.dialect == Dialect::Vue
                && open.is_empty()
                && (!is(&"template") || tag.attributes.contains("lang"));
            if is_a_block || RAW.iter().any(is) {
                let end = self.end_of_raw(tag.end, tag.name)?;
                self.at = end;
                if is(&"script") && open.is_empty() && self.starts_with(end, "</script>") {
                    return Some(Script {
                        attributes: tag.attributes,
                        start: tag.end,
                        end,
                    });
                }
                continue;
            }
            if !MAY_STAY_OPEN.iter().any(is) {
                open.push(tag.name);
            }
        }
        None
    }
}

pub(super) const fn scripts(text: &str, dialect: Dialect) -> impl Iterator<Item = Script<'_>> {
    Scan {
        text,
        dialect,
        at: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{Dialect, scripts};

    fn found(text: &str, dialect: Dialect) -> Vec<&str> {
        scripts(text, dialect)
            .filter_map(|script| text.get(script.start..script.end))
            .collect()
    }

    #[test]
    fn only_scripts_of_the_component_itself_are_found() {
        for (text, expected) in [
            ("<!-- <script>a</script> --><script>b</script>", &["b"][..]),
            ("<p a=\"<script>a</script>\"/><SCRIPT x>b</SCRIPT>", &["b"]),
            (
                "<template><a><script>a</script></a></template><script>b</script>",
                &["b"],
            ),
            (
                "<template lang=\"pug\">\nscript.\n  <b\n</template><script>b</script>",
                &["b"],
            ),
            (
                "<docs>\n<template> it's `<script>`\n</docs><script>b</script>",
                &["b"],
            ),
            ("<script src='x'/><script a=\"b > c\">b</script>", &["b"]),
            ("<script>a</script><script>b</script>", &["a", "b"]),
            ("<script>a", &[]),
            ("<script>a</script >", &[]),
            ("<", &[]),
            ("< é <é> <script>é</script>", &["é"]),
        ] {
            assert_eq!(found(text, Dialect::Vue), expected, "{text}");
        }
        for (text, expected) in [
            (
                "{@html \"<script>a</script>\"}<script>b</script>",
                &["b"][..],
            ),
            (
                "{@html `<script>${`}`}'</script>`}<script>b</script>",
                &["b"],
            ),
            ("{#if a /* ' */ === '}'}<br><script>b</script>{/if}", &["b"]),
            (
                "<svelte:head><script>a</script></svelte:head><script>b</script>",
                &["b"],
            ),
            (
                "<a on:click={() => a > \"}\"}>x</a><script>b</script>",
                &["b"],
            ),
            ("<p>one<p>two<li>three <script>b</script>", &["b"]),
            ("{ <script>b</script>", &[]),
        ] {
            assert_eq!(found(text, Dialect::Svelte), expected, "{text}");
        }
    }

    #[test]
    fn a_long_text_takes_linear_time() {
        for part in [
            "<script", "<script>", "<!--", "{", "{`${", "<a b='", "</", "<a ", "<a></b>",
        ] {
            for dialect in [Dialect::Vue, Dialect::Svelte] {
                drop(found(&part.repeat(200_000), dialect));
            }
        }
    }
}
