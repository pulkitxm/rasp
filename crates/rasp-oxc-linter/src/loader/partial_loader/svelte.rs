use memchr::memmem;

use oxc_span::SourceType;

use crate::loader::JavaScriptSource;

use super::{
    AttributeValue, SCRIPT_START, Unclosed, find_attribute, find_script_closing_angle,
    find_script_end, find_script_start, holds_data,
};

const SCRIPT_CLOSE: &str = "</script";

pub(super) fn length_of_data(text: &str) -> usize {
    let next_script = text.find(SCRIPT_START);
    let data = &text[..next_script.unwrap_or(text.len())];
    find_script_end(data).map_or(0, |(_, end)| end)
}

pub struct SveltePartialLoader<'a> {
    source_text: &'a str,
}

impl<'a> SveltePartialLoader<'a> {
    pub fn new(source_text: &'a str) -> Self {
        Self { source_text }
    }

    /// Find the JS/TS code in the file.
    ///
    /// The sections must be returned in the order they appear in the file, and must not overlap.
    /// See [`PartialLoader::parse`].
    ///
    /// [`PartialLoader::parse`]: super::PartialLoader::parse
    pub fn parse(self) -> Vec<JavaScriptSource> {
        self.parse_scripts()
    }

    /// Each *.svelte file can contain at most
    ///  * one `<script>` block
    ///  * one `<script context="module">` or `<script module>` block
    ///    <https://github.com/sveltejs/svelte.dev/blob/ba7ad256f786aa5bc67eac3a58608f3f50b59e91/apps/svelte.dev/content/tutorial/02-advanced-svelte/08-script-module/02-module-exports/index.md>
    fn parse_scripts(&self) -> Vec<JavaScriptSource> {
        let mut pointer = 0;
        let mut unclosed = Unclosed::default();
        let mut scripts = Vec::new();
        let mut with_code = 0;
        while with_code < 2
            && let Some(script) = self.parse_script(&mut pointer, &mut unclosed)
        {
            let code = &self.source_text[script.start as usize..script.end as usize];
            with_code += usize::from(!code.trim().is_empty());
            scripts.push(script);
        }
        scripts
    }

    /// Find the next `<script>` block, starting at offset `pointer`, and advance `pointer` past it.
    fn parse_script(
        &self,
        pointer: &mut usize,
        unclosed: &mut Unclosed<'a>,
    ) -> Option<JavaScriptSource> {
        loop {
            // find opening "<script"
            *pointer += find_script_start(self.source_text, *pointer, unclosed)?;

            // skip `<script-...>` tags and keep searching for a real `<script>` block
            let is_script_tag_boundary = self.source_text[*pointer..]
                .chars()
                .next()
                .is_some_and(|ch| ch.is_whitespace() || ch == '>');
            if !is_script_tag_boundary {
                continue;
            }

            // find closing ">"
            let offset = find_script_closing_angle(self.source_text, *pointer)?;

            let content = &self.source_text[*pointer..*pointer + offset];
            let lang = Self::extract_lang_attribute(content);
            let mut source_type =
                SourceType::from_extension(lang).unwrap_or_else(|_| SourceType::mjs());

            // Keep existing behavior for plain `<script>` blocks while detecting `lang="ts"`.
            // In Svelte, module semantics are controlled by `module`/`context="module"`.
            if source_type.is_unambiguous() || Self::is_module_script(content) {
                source_type = source_type.with_module(true);
            }

            *pointer += offset + 1;
            let js_start = *pointer;

            if holds_data(content) {
                if !content.ends_with('/') {
                    *pointer += length_of_data(&self.source_text[js_start..]);
                }
                continue;
            }

            // find "</script>"
            let (offset, end) = if content.ends_with('/') {
                (0, 0)
            } else {
                Self::find_script_end(&self.source_text[*pointer..])?
            };
            let js_end = *pointer + offset;
            *pointer += end;

            // NOTE: loader checked that source_text.len() is less than u32::MAX
            #[expect(clippy::cast_possible_truncation)]
            return Some(JavaScriptSource::partial(source_type, js_start as u32, js_end as u32));
        }
    }

    fn find_script_end(text: &str) -> Option<(usize, usize)> {
        memmem::find_iter(text.as_bytes(), SCRIPT_CLOSE)
            .find_map(|start| {
                let rest = text[start + SCRIPT_CLOSE.len()..].trim_start();
                rest.starts_with('>').then(|| (start, text.len() - rest.len() + 1))
            })
            .or_else(|| find_script_end(text))
    }

    fn extract_lang_attribute(content: &str) -> &str {
        match find_attribute(content, "lang") {
            Some(AttributeValue::Value(lang)) if !lang.is_empty() => lang,
            _ => "mjs",
        }
    }

    fn is_module_script(content: &str) -> bool {
        find_attribute(content, "module").is_some()
            || matches!(find_attribute(content, "context"), Some(AttributeValue::Value("module")))
    }
}

#[cfg(test)]
mod test {
    use crate::loader::partial_loader::test_utils::SourcePart;

    use super::SveltePartialLoader;

    /// Parse `source_text` as a `.svelte` file, and get its JS/TS sections.
    fn parse_svelte_sections(source_text: &str) -> Vec<SourcePart<'_>> {
        SourcePart::collect(SveltePartialLoader::new(source_text).parse(), source_text)
    }

    /// Parse `source_text` as a `.svelte` file, and get the first JS/TS section.
    fn parse_svelte(source_text: &str) -> SourcePart<'_> {
        let sources = parse_svelte_sections(source_text);
        *sources.first().unwrap()
    }

    #[test]
    fn test_parse_svelte() {
        let source_text = r#"
        <script>
          console.log("hi");
        </script>
        <h1>Hello World</h1>
        "#;

        let result = parse_svelte(source_text);
        assert_eq!(result.source_text.trim(), r#"console.log("hi");"#);
        assert!(result.source_type.is_module());
    }

    #[test]
    fn test_script_inside_code_comment() {
        let source_text = r"
        <!-- <script>a</script> -->
        <!-- <script> -->
        <script>b</script>
        ";

        let result = parse_svelte(source_text);
        assert_eq!(result.source_text, "b");
        assert_eq!(result.start, 79);
    }

    #[test]
    fn test_parse_svelte_ts_with_generic() {
        let source_text = r#"
        <script lang="ts" generics="T extends Record<string, unknown>">
          console.log("hi");
        </script>
        <h1>Hello World</h1>
        "#;

        let result = parse_svelte(source_text);
        assert_eq!(result.source_text.trim(), r#"console.log("hi");"#);
        assert!(result.source_type.is_typescript());
        assert!(result.source_type.is_module());
    }

    #[test]
    fn test_parse_svelte_with_module_script() {
        let source_text = r#"
        <script module>
          export async function load() { /* some loading logic */ }
        </script>
        <script>
          console.log("hi");
        </script>
        <h1>Hello World</h1>
        "#;

        let sources = parse_svelte_sections(source_text);
        assert_eq!(sources.len(), 2);
        assert_eq!(
            sources[0].source_text.trim(),
            "export async function load() { /* some loading logic */ }"
        );
        assert_eq!(sources[1].source_text.trim(), r#"console.log("hi");"#);
        assert!(sources[0].source_type.is_module());
        assert!(sources[1].source_type.is_module());
    }

    #[test]
    fn test_parse_svelte_with_context_module_script() {
        let source_text = r#"
        <script context="module">
          debugger;
        </script>
        <script>
          console.log("hi");
        </script>
        "#;

        let sources = parse_svelte_sections(source_text);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].source_text.trim(), "debugger;");
        assert_eq!(sources[1].source_text.trim(), r#"console.log("hi");"#);
        assert!(sources[0].source_type.is_module());
        assert!(sources[1].source_type.is_module());
    }

    #[test]
    fn test_parse_svelte_module_script_lang_ts() {
        let source_text = r"
        <script module lang='ts'>
          debugger;
        </script>
        ";

        let result = parse_svelte(source_text);
        assert!(result.source_type.is_typescript());
        assert!(result.source_type.is_module());
        assert_eq!(result.source_text.trim(), "debugger;");
    }

    #[test]
    fn test_parse_svelte_context_module_script_lang_ts() {
        let source_text = r#"
        <script context="module" lang="ts">
          debugger;
        </script>
        "#;

        let result = parse_svelte(source_text);
        assert!(result.source_type.is_typescript());
        assert!(result.source_type.is_module());
        assert_eq!(result.source_text.trim(), "debugger;");
    }

    #[test]
    fn test_parse_svelte_does_not_treat_data_language_as_lang() {
        let source_text = r#"
        <script data-language="ts">
          debugger;
        </script>
        "#;

        let result = parse_svelte(source_text);
        assert!(!result.source_type.is_typescript());
        assert!(result.source_type.is_module());
        assert_eq!(result.source_text.trim(), "debugger;");
    }

    #[test]
    fn test_parse_svelte_ignores_script_like_tags() {
        let source_text = r#"
        <script-setup>
          debugger;
        </script-setup>
        <script>
          console.log("hi");
        </script>
        "#;

        let result = parse_svelte(source_text);
        assert_eq!(result.source_text.trim(), r#"console.log("hi");"#);
        assert!(result.source_type.is_module());
    }

    #[test]
    fn test_parse_svelte_script_tag_allows_newline_after_script_name() {
        let source_text = r#"
        <script
          lang="ts">
          debugger;
        </script>
        "#;

        let result = parse_svelte(source_text);
        assert_eq!(result.source_text.trim(), "debugger;");
        assert!(result.source_type.is_typescript());
        assert!(result.source_type.is_module());
    }

    #[test]
    fn test_parse_svelte_script_tag_allows_tab_after_script_name() {
        let source_text = "<script\tlang=\"ts\">\n  debugger;\n</script>\n";

        let result = parse_svelte(source_text);
        assert_eq!(result.source_text.trim(), "debugger;");
        assert!(result.source_type.is_typescript());
        assert!(result.source_type.is_module());
    }

    #[test]
    fn test_parse_svelte_script_tag_with_expression_lang_and_gt_in_other_attribute() {
        let source_text = r#"
        <script
            lang={"ts"}
            accesskey=">"
            >
            let scoops = 1;
            let flavours = [];
        </script>
        "#;

        let result = parse_svelte(source_text);
        assert!(!result.source_type.is_typescript());
        assert!(result.source_type.is_module());
        assert!(result.source_text.contains("let scoops = 1;"));
    }

    #[test]
    fn test_parse_svelte_script_tag_with_spaced_expression_lang_is_not_dropped() {
        let source_text = r#"
        <script
            lang={ "ts" }
            >
            let scoops = 1;
        </script>
        "#;

        let result = parse_svelte(source_text);
        assert!(!result.source_type.is_typescript());
        assert!(result.source_type.is_module());
        assert!(result.source_text.contains("let scoops = 1;"));
    }

    #[test]
    fn test_parse_svelte_with_many_script_like_tags() {
        let mut source_text = "<script-setup>noop</script-setup>\n".repeat(2_000);
        source_text.push_str("<script>debugger;</script>");

        let result = parse_svelte(&source_text);
        assert_eq!(result.source_text.trim(), "debugger;");
        assert!(result.source_type.is_module());
    }

    #[test]
    fn test_parse_svelte_script_with_callback_attribute() {
        let source_text = r#"<script>
let browser = true;
</script>
{#if browser}
  <script src="/" onload={() => {}}></script>
{/if}"#;

        let sources = parse_svelte_sections(source_text);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].source_text.trim(), "let browser = true;");
        assert_eq!(sources[1].source_text, "");
    }

    #[test]
    fn test_parse_svelte_script_with_callback_attribute_no_component_script() {
        let source_text = r#"{#if browser}
  <script src="/" onload={() => {}}></script>
{/if}"#;

        let sources = parse_svelte_sections(source_text);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].source_text, "");
    }

    #[test]
    fn a_script_below_structured_data_in_an_expression_is_read() {
        let closings = ["<\\/script>", "${\"<\"}/script>", "</${\"script\"}>", "</script>"];
        for closing in closings {
            let source_text = format!(
                "<svelte:head>\n  {{@html `<script type=\"application/ld+json\">${{JSON.stringify(a)}}{closing}`}}\n</svelte:head>\n<script>\n  debugger\n</script>\n"
            );
            let sources = parse_svelte_sections(&source_text);
            assert_eq!(sources.len(), 1, "{closing}");
            assert_eq!(sources[0].source_text.trim(), "debugger", "{closing}");
        }
    }

    #[test]
    fn structured_data_without_an_end_hides_no_script() {
        let source_text = "<script>\n  debugger\n</script>\n{@html `<script type=\"application/ld+json\">${a}<\\/script>`}\n";
        let sources = parse_svelte_sections(source_text);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].source_text.trim(), "debugger");
    }
}
