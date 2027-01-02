use cow_utils::CowUtils;
use memchr::memmem::{Finder, FinderRev};
use oxc_span::SourceType;

use super::{
    AttributeValue, COMMENT_END, COMMENT_START, JavaScriptSource, SCRIPT_END, SCRIPT_START,
    find_attribute, find_script_closing_angle, find_script_start,
};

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
        let script_start = Finder::new(SCRIPT_START);
        let script_end = Finder::new(SCRIPT_END);
        let comment_start = FinderRev::new(COMMENT_START);
        let comment_end = Finder::new(COMMENT_END);
        let mut sources = Vec::new();
        let mut pointer = 0;
        while let Some(offset) =
            find_script_start(&lower, pointer, &script_start, &comment_start, &comment_end)
        {
            pointer += offset;
            if !lower[pointer..].starts_with(|c: char| c.is_ascii_whitespace() || c == '>') {
                continue;
            }
            let Some(angle) = find_script_closing_angle(&lower, pointer) else { break };
            let source_type = source_type(&self.source_text[pointer..pointer + angle]);
            let start = pointer + angle + 1;
            let Some(length) = script_end.find(&lower.as_bytes()[start..]) else { break };
            let end = start + length;
            pointer = end + SCRIPT_END.len();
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
