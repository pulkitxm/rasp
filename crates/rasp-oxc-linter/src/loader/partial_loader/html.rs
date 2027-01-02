use std::ops::Range;

use cow_utils::CowUtils;
use memchr::{memchr, memchr_iter, memchr2_iter, memmem};
use oxc_span::SourceType;

use super::{
    AttributeValue, COMMENT_END, COMMENT_START, JavaScriptSource, SCRIPT_CLOSE, SCRIPT_START,
    find_attribute, find_script_closing_angle,
};

const ELEMENTS_OF_TEXT: [&str; 8] =
    ["iframe", "noembed", "noframes", "noscript", "style", "textarea", "title", "xmp"];

#[derive(Clone, Copy)]
enum Part {
    Between,
    Equals,
    Value,
    Quoted(u8),
}

const JAVASCRIPT_TYPES: [&str; 16] = [
    "application/ecmascript",
    "application/javascript",
    "application/x-ecmascript",
    "application/x-javascript",
    "text/ecmascript",
    "text/javascript",
    "text/javascript1.0",
    "text/javascript1.1",
    "text/javascript1.2",
    "text/javascript1.3",
    "text/javascript1.4",
    "text/javascript1.5",
    "text/jscript",
    "text/livescript",
    "text/x-ecmascript",
    "text/x-javascript",
];

pub struct HtmlPartialLoader<'a> {
    source_text: &'a str,
}

impl<'a> HtmlPartialLoader<'a> {
    pub fn new(source_text: &'a str) -> Self {
        Self { source_text }
    }

    pub fn parse(self) -> Vec<JavaScriptSource> {
        let text = self.source_text;
        let mut scripts = self.every_script();
        scripts
            .retain(|script| !text[script.start as usize..script.end as usize].trim().is_empty());
        scripts
    }

    pub fn every_script(self) -> Vec<JavaScriptSource> {
        self.parse_with(|_| {}, |_, _| {})
    }

    fn parse_with(
        self,
        mut on_tag: impl FnMut(Range<usize>),
        mut on_other: impl FnMut(Range<usize>, Range<usize>),
    ) -> Vec<JavaScriptSource> {
        let lower = self.source_text.cow_to_ascii_lowercase();
        let mut sources = Vec::new();
        let mut pointer = 0;
        while let Some(offset) = memchr(b'<', &lower.as_bytes()[pointer..]) {
            pointer += offset;
            let rest = &lower[pointer..];
            if rest.starts_with(COMMENT_START) {
                let Some(length) = length_of_comment(rest) else { break };
                pointer += length;
                continue;
            }
            if !rest[1..].starts_with(|c: char| c.is_ascii_alphabetic()) {
                pointer += 1;
                continue;
            }
            let Some(length) = length_of_tag(rest) else { break };
            let tag = &rest[..length];
            on_tag(pointer..pointer + length);
            pointer += length;
            if !tag.strip_prefix(SCRIPT_START).is_some_and(ends_a_name) {
                if let Some(name) = name_of_text(tag) {
                    let Some(length) = length_of_text(&lower[pointer..], name) else { break };
                    pointer += length;
                }
                continue;
            }
            let start = pointer;
            let attributes = start - length + SCRIPT_START.len()..start - 1;
            let source_type = source_type(&self.source_text[attributes.clone()]);
            let Some(length) = length_of_script(&lower[start..]) else { break };
            let end = start + length;
            pointer = end + SCRIPT_CLOSE.len();
            if source_type.is_none() {
                on_other(attributes, start..end);
            }
            if let Some(source_type) = source_type
                && let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end))
            {
                sources.push(JavaScriptSource::partial(source_type, start, end));
            }
        }
        sources
    }
}

pub fn beside_scripts(page: &str, is_read: impl Fn(u32) -> bool) -> (Vec<&str>, Vec<&str>) {
    let mut handlers = Vec::new();
    let mut only_read = Vec::new();
    let scripts = HtmlPartialLoader::new(page).parse_with(
        |tag| handlers.extend(handlers_of(&page[tag])),
        |attributes, script| {
            if !holds_data(&page[attributes]) {
                only_read.push(&page[script]);
            }
        },
    );
    let mut unread = Vec::new();
    for script in scripts.iter().filter(|script| !is_read(script.start)) {
        let text = &page[script.start as usize..script.end as usize];
        if script.source_type.is_module() {
            only_read.push(text);
        } else {
            unread.push(text);
        }
    }
    handlers.extend(only_read);
    (handlers, unread)
}

fn holds_data(attributes: &str) -> bool {
    let Some(AttributeValue::Value(kind)) = find_attribute(attributes, "type") else {
        return false;
    };
    let kind = kind.cow_to_ascii_lowercase();
    ["json", "importmap", "speculationrules"].iter().any(|data| kind.contains(data))
}

fn handlers_of(tag: &str) -> Vec<&str> {
    let starts = |text: &str, with: &str| {
        text.get(..with.len()).is_some_and(|start| start.eq_ignore_ascii_case(with))
    };
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = tag[from..].find('=') {
        let at = from + offset;
        from = at + 1;
        let name = tag[..at].trim_ascii_end();
        let ends_a_name = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '/');
        let name = name.rsplit(ends_a_name).next().unwrap_or_default();
        let value = tag[from..].trim_ascii_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        let value = &value[quote.map_or(0, char::len_utf8)..];
        let start = tag.len() - value.len();
        let is_code = ["on", "@", ":", "x-", "v-", "hx-on"].iter().any(|with| starts(name, with));
        if is_code || starts(value.trim_ascii_start(), "javascript:") {
            let ends = |c: char| quote.map_or(c.is_ascii_whitespace() || c == '>', |end| c == end);
            let value = &value[..value.find(ends).unwrap_or(value.len())];
            found.push(value);
            from = start + value.len();
        }
    }
    found
}

pub(super) fn length_before_a_script(rest: &str) -> Option<usize> {
    let after = &rest[1..];
    let length = after
        .find(|c: char| !(c.is_ascii_alphanumeric() || "-.:_".contains(c)))
        .unwrap_or(after.len());
    let (name, after) = after.split_at(length);
    if name.is_empty() || !ends_a_name(after) {
        return Some(1);
    }
    let length = find_script_closing_angle(rest, 1)? + 2;
    let (tag, after) = rest.split_at(length);
    let holds_text = ["style", "textarea", "title"].contains(&name) && !tag.ends_with("/>");
    let text = if holds_text { length_of_text(after, name)? } else { 0 };
    if tag.contains(SCRIPT_START) {
        return None;
    }
    let hides_a_script = after[..text].contains(SCRIPT_START);
    Some(if hides_a_script { length } else { length + text })
}

fn ends_a_name(rest: &str) -> bool {
    rest.starts_with(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/'))
}

pub(super) fn length_of_comment(rest: &str) -> Option<usize> {
    let text = &rest[COMMENT_START.len()..];
    if let Some(end) = [">", "->"].iter().find(|end| text.starts_with(**end)) {
        return Some(COMMENT_START.len() + end.len());
    }
    memchr_iter(b'>', text.as_bytes())
        .find(|at| ["--", "--!"].iter().any(|end| text[..*at].ends_with(end)))
        .map(|at| COMMENT_START.len() + at + 1)
}

fn length_of_tag(text: &str) -> Option<usize> {
    let mut before = Part::Between;
    for (at, byte) in text.bytes().enumerate() {
        before = match (before, byte) {
            (Part::Quoted(quote), _) if byte != quote => before,
            (Part::Quoted(_), _) => Part::Between,
            (_, b'>') => return Some(at + 1),
            (Part::Equals, b'"' | b'\'') => Part::Quoted(byte),
            (Part::Equals, _) if byte.is_ascii_whitespace() => before,
            (Part::Between, b'=') => Part::Equals,
            (Part::Value, _) if !byte.is_ascii_whitespace() => before,
            (Part::Equals, _) => Part::Value,
            _ => Part::Between,
        };
    }
    None
}

fn name_of_text(tag: &str) -> Option<&'static str> {
    let is_named = |name: &&str| tag[1..].strip_prefix(*name).is_some_and(ends_a_name);
    ELEMENTS_OF_TEXT.into_iter().find(is_named).filter(|_| !tag.ends_with("/>"))
}

fn length_of_text(text: &str, name: &str) -> Option<usize> {
    memmem::find_iter(text.as_bytes(), "</").find(|at| {
        let after = text[at + 2..].strip_prefix(name);
        after.is_some_and(ends_a_name)
    })
}

fn length_of_script(text: &str) -> Option<usize> {
    let mut is_hidden = false;
    let mut is_nested = false;
    for at in memchr2_iter(b'<', b'-', text.as_bytes()) {
        let rest = &text[at..];
        if rest.starts_with(COMMENT_START) {
            is_hidden = true;
        } else if rest.starts_with(COMMENT_END) {
            is_hidden = false;
            is_nested = false;
        } else if is_hidden && rest.strip_prefix(SCRIPT_START).is_some_and(ends_a_name) {
            is_nested = true;
        } else if rest.strip_prefix(SCRIPT_CLOSE).is_some_and(ends_a_name) {
            if !is_nested {
                return Some(at);
            }
            is_nested = false;
        }
    }
    length_of_text(text, "script")
}

fn source_type(attributes: &str) -> Option<SourceType> {
    let value = match find_attribute(attributes, "type") {
        Some(AttributeValue::Value(value)) => value,
        Some(_) => "",
        None => return is_javascript_by_language(attributes).then(SourceType::script),
    };
    if value.is_empty() {
        return Some(SourceType::script());
    }
    let value = value.trim();
    if value.eq_ignore_ascii_case("module") {
        return Some(SourceType::mjs());
    }
    JAVASCRIPT_TYPES.iter().any(|name| value.eq_ignore_ascii_case(name)).then(SourceType::script)
}

fn is_javascript_by_language(attributes: &str) -> bool {
    let Some(AttributeValue::Value(language)) = find_attribute(attributes, "language") else {
        return true;
    };
    language.is_empty()
        || JAVASCRIPT_TYPES.iter().any(|name| {
            name.strip_prefix("text/").is_some_and(|name| language.eq_ignore_ascii_case(name))
        })
}

pub fn holds_template_tags(script: &str) -> bool {
    let is_open = |(at, _): (usize, &str)| !script[..at].ends_with('$');
    script.match_indices("{{").any(is_open)
        || ["{%", "<%", "<?"].iter().any(|tag| script.contains(tag))
}

#[cfg(test)]
mod test {
    use super::{HtmlPartialLoader, holds_template_tags};

    fn scripts(page: &str) -> Vec<(&str, bool)> {
        HtmlPartialLoader::new(page)
            .parse()
            .iter()
            .map(|source| {
                let text = &page[source.start as usize..source.end as usize];
                (text, source.source_type.is_module())
            })
            .collect()
    }

    #[test]
    fn a_type_without_quotes_is_read_to_its_end() {
        let page = "<script type=text/javascript>a</script><script type=text/template>b</script>";
        assert_eq!(scripts(page), [("a", false)]);
    }

    #[test]
    fn every_script_is_found_with_its_kind() {
        let page = "<SCRIPT>a</SCRIPT><script type=module>b</script>\n<script defer\n  type='text/javascript'>c</script>";
        assert_eq!(scripts(page), [("a", false), ("b", true), ("c", false)]);
    }

    #[test]
    fn data_templates_comments_and_empty_scripts_are_left_out() {
        let page = "<script type=\"application/ld+json\">{}</script><script type=\"importmap\">{}</script><script type=\"text/x-template\"><p></p></script><!-- <script>a</script> --><script src=\"a.js\"> </script><script-list>a</script-list><script>b</script>";
        assert_eq!(scripts(page), [("b", false)]);
    }

    #[test]
    fn a_comment_or_an_end_in_another_form_hides_no_script() {
        for before in [
            "<script>a = \"<!--\";</script>",
            "<!-- a --!>",
            "<!-->",
            "<!--->",
            "<script src=a.js></script >",
            "<script src=a.js></script\n>",
        ] {
            let page = format!("{before}<script>b</script>");
            assert_eq!(scripts(&page).last(), Some(&("b", false)), "{before}");
        }
        assert!(scripts("<!-- <script>a</script>").is_empty());
    }

    #[test]
    fn every_type_that_browsers_run_is_a_script() {
        for name in ["", "application/x-javascript", "TEXT/ECMAScript"] {
            let page = format!("<script type=\"{name}\">a</script>");
            assert_eq!(scripts(&page), [("a", false)], "{name}");
        }
        assert!(scripts("<script type=\"text/vbscript\">a</script>").is_empty());
    }

    #[test]
    fn the_language_counts_only_without_a_type() {
        for (attributes, is_script) in [
            ("language=\"VBScript\"", false),
            ("LANGUAGE=vbs", false),
            ("language=\"JavaScript\"", true),
            ("language=JavaScript1.2", true),
            ("language=\"\"", true),
            ("language", true),
            ("type=\"text/javascript\" language=\"VBScript\"", true),
            ("type=\"\" language=\"VBScript\"", true),
            ("type language=\"VBScript\"", true),
        ] {
            let page = format!("<script {attributes}>a</script>");
            assert_eq!(scripts(&page).len(), usize::from(is_script), "{attributes}");
        }
    }

    #[test]
    fn a_script_without_an_end_is_left_out() {
        assert!(scripts("<script>a").is_empty());
        assert!(scripts("<script").is_empty());
    }

    #[test]
    fn template_tags_are_told_from_template_literals() {
        assert!(holds_template_tags("const title = {{ .Title }};"));
        assert!(holds_template_tags("{% if shop %}a(){% endif %}"));
        assert!(holds_template_tags("a(<%= shop %>)"));
        assert!(!holds_template_tags("const a = `${{ b: 1 }.b}`;"));
        assert!(!holds_template_tags("if (a < b) { c({ d: 1 }); }"));
    }
}
