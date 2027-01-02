use cow_utils::CowUtils;
use memchr::{memchr, memchr_iter, memmem};
use oxc_span::SourceType;

use super::{
    AttributeValue, COMMENT_START, JavaScriptSource, SCRIPT_START, find_attribute,
    find_script_closing_angle,
};

const SCRIPT_CLOSE: &str = "</script";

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
        let lower = self.source_text.cow_to_ascii_lowercase();
        let mut sources = Vec::new();
        let mut pointer = 0;
        while let Some(offset) = memchr(b'<', &lower.as_bytes()[pointer..]) {
            pointer += offset;
            let rest = &lower[pointer..];
            if let Some(comment) = rest.strip_prefix(COMMENT_START) {
                let Some(length) = length_of_comment(comment) else { break };
                pointer += COMMENT_START.len() + length;
                continue;
            }
            if !rest.strip_prefix(SCRIPT_START).is_some_and(ends_a_name) {
                pointer += 1;
                continue;
            }
            pointer += SCRIPT_START.len();
            let Some(angle) = find_script_closing_angle(&lower, pointer) else { break };
            let source_type = source_type(&self.source_text[pointer..pointer + angle]);
            let start = pointer + angle + 1;
            let Some(length) = length_of_script(&lower[start..]) else { break };
            let end = start + length;
            pointer = end + SCRIPT_CLOSE.len();
            if let Some(source_type) = source_type
                && !self.source_text[start..end].trim().is_empty()
                && let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end))
            {
                sources.push(JavaScriptSource::partial(source_type, start, end));
            }
        }
        sources
    }
}

fn ends_a_name(rest: &str) -> bool {
    rest.starts_with(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/'))
}

fn length_of_comment(text: &str) -> Option<usize> {
    if let Some(end) = [">", "->"].iter().find(|end| text.starts_with(**end)) {
        return Some(end.len());
    }
    memchr_iter(b'>', text.as_bytes())
        .find(|at| ["--", "--!"].iter().any(|end| text[..*at].ends_with(end)))
        .map(|at| at + 1)
}

fn length_of_script(text: &str) -> Option<usize> {
    memmem::find_iter(text.as_bytes(), SCRIPT_CLOSE)
        .find(|at| ends_a_name(&text[at + SCRIPT_CLOSE.len()..]))
}

fn source_type(attributes: &str) -> Option<SourceType> {
    let Some(AttributeValue::Value(value)) = find_attribute(attributes, "type") else {
        return Some(SourceType::script());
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
