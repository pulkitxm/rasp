use std::sync::atomic::{AtomicBool, Ordering};

use cow_utils::CowUtils;
use memchr::{memchr, memmem};
use oxc_span::VALID_EXTENSIONS;

use crate::loader::JavaScriptSource;

mod astro;
mod html;
mod svelte;
mod vue;
pub use astro::AstroPartialLoader;
pub use html::{HtmlPartialLoader, beside_scripts, holds_template_tags};
use html::{length_before_a_script, length_of_comment};
pub use svelte::SveltePartialLoader;
pub use vue::VuePartialLoader;

const SCRIPT_START: &str = "<script";
const SCRIPT_CLOSE: &str = "</script";
const COMMENT_START: &str = "<!--";
const COMMENT_END: &str = "-->";

/// File extensions that can contain JS/TS code in certain parts, such as in `<script>` tags, and can
/// be loaded using a [`PartialLoader`].
pub const LINT_PARTIAL_LOADER_EXTENSIONS: &[&str] = &["vue", "astro", "svelte"];

/// All valid JavaScript/TypeScript extensions, plus additional framework files that
/// contain JavaScript/TypeScript code in them (e.g., Vue, Astro, Svelte, etc.).
pub const LINTABLE_EXTENSIONS: &[&str] =
    constcat::concat_slices!([&str]: VALID_EXTENSIONS, LINT_PARTIAL_LOADER_EXTENSIONS);

pub const HTML_EXTENSIONS: &[&str] = &["html", "htm"];

static READS_HTML: AtomicBool = AtomicBool::new(false);

pub fn read_scripts_of_html() {
    READS_HTML.store(true, Ordering::Relaxed);
}

pub fn is_partial(ext: &str) -> bool {
    holds(LINT_PARTIAL_LOADER_EXTENSIONS, ext) || holds(HTML_EXTENSIONS, ext)
}

fn holds(extensions: &[&str], ext: &str) -> bool {
    extensions.iter().any(|known| known.eq_ignore_ascii_case(ext))
}

pub fn is_lintable(ext: &str) -> bool {
    holds(LINTABLE_EXTENSIONS, ext)
        || (holds(HTML_EXTENSIONS, ext) && READS_HTML.load(Ordering::Relaxed))
}

pub fn lintable_extensions() -> Vec<&'static str> {
    let html = HTML_EXTENSIONS.iter().filter(|ext| is_lintable(ext));
    LINTABLE_EXTENSIONS.iter().chain(html).copied().collect()
}

/// Loader for a type of file which contains JS/TS code in certain parts.
pub enum PartialLoader {
    Vue,
    Astro,
    Svelte,
    Html,
}

impl PartialLoader {
    /// Get the [`PartialLoader`] for a file extension.
    /// Returns `None` if `ext` is neither one of [`LINT_PARTIAL_LOADER_EXTENSIONS`] nor of [`HTML_EXTENSIONS`].
    pub fn from_ext(ext: &str) -> Option<Self> {
        match &*ext.cow_to_ascii_lowercase() {
            "vue" => Some(Self::Vue),
            "astro" => Some(Self::Astro),
            "svelte" => Some(Self::Svelte),
            "html" | "htm" => Some(Self::Html),
            _ => None,
        }
    }

    /// Find the JS/TS sections of a file whose text is `source_text`.
    ///
    /// The sections are returned in the order they appear in the file, and do not overlap.
    /// The linter parses them in place with `Source::parse_section`, which requires that.
    pub fn parse(self, source_text: &str) -> Vec<JavaScriptSource> {
        let sections = match self {
            Self::Vue => VuePartialLoader::new(source_text).parse(),
            Self::Astro => AstroPartialLoader::new(source_text).parse(),
            Self::Svelte => SveltePartialLoader::new(source_text).parse(),
            Self::Html => HtmlPartialLoader::new(source_text).parse(),
        };

        debug_assert!(
            sections_are_in_order(&sections, source_text.len()),
            "Sections are out of order, or overlap"
        );

        sections
    }
}

impl PartialLoader {
    pub fn every_section(self, source_text: &str) -> Vec<JavaScriptSource> {
        if matches!(self, Self::Html) {
            HtmlPartialLoader::new(source_text).every_script()
        } else {
            self.parse(source_text)
        }
    }
}

/// Check that `sections` are in the order they appear in a file which is `file_len` bytes long,
/// do not overlap, and are within the file.
fn sections_are_in_order(sections: &[JavaScriptSource], file_len: usize) -> bool {
    let mut prev_end = 0;
    sections.iter().all(|section| {
        let is_in_order = section.start >= prev_end
            && section.start <= section.end
            && section.end as usize <= file_len;
        prev_end = section.end;
        is_in_order
    })
}

/// Find closing angle for situations where there is another `>` in between.
/// e.g. `<script generic="T extends Record<string, string>">`
/// or `<script attribute="text with > inside">`
/// or `<script onload={() => {}}>`
fn find_script_closing_angle(source_text: &str, pointer: usize) -> Option<usize> {
    let mut open_angle = 0;
    let mut open_brace = 0;
    let mut in_quote: Option<char> = None;

    for (offset, c) in source_text[pointer..].char_indices() {
        match c {
            '"' | '\'' => {
                if let Some(q) = in_quote {
                    if q == c {
                        in_quote = None;
                    }
                } else if open_brace == 0 {
                    in_quote = Some(c);
                }
            }
            '{' if in_quote.is_none() => {
                open_brace += 1;
            }
            '}' if in_quote.is_none() && open_brace > 0 => {
                open_brace -= 1;
            }
            '<' if in_quote.is_none() && open_brace == 0 => {
                open_angle += 1;
            }
            '>' if in_quote.is_none() && open_brace == 0 => {
                if open_angle == 0 {
                    return Some(offset);
                }
                open_angle -= 1;
            }
            _ => {}
        }
    }

    None
}

fn find_script_start(source_text: &str, pointer: usize) -> Option<usize> {
    let mut at = pointer;
    let mut do_comments_end = true;
    let mut do_tags_end = true;
    loop {
        at += memchr(b'<', &source_text.as_bytes()[at..])?;
        let rest = &source_text[at..];
        if rest.starts_with(SCRIPT_START) {
            return Some(at + SCRIPT_START.len() - pointer);
        }
        let (length, do_end) = if rest.starts_with(COMMENT_START) {
            (do_comments_end.then(|| length_of_comment(rest)), &mut do_comments_end)
        } else {
            (do_tags_end.then(|| length_before_a_script(rest)), &mut do_tags_end)
        };
        *do_end = length.flatten().is_some();
        at += length.flatten().unwrap_or(1);
    }
}

fn find_script_end(text: &str) -> Option<(usize, usize)> {
    memmem::find_iter(text.as_bytes(), SCRIPT_CLOSE).find_map(|start| {
        let rest = &text[start + SCRIPT_CLOSE.len()..];
        if !rest.starts_with(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/')) {
            return None;
        }
        Some((start, start + SCRIPT_CLOSE.len() + rest.find('>')? + 1))
    })
}

enum AttributeValue<'a> {
    Empty,
    Value(&'a str),
}

fn find_attribute<'a>(content: &'a str, target: &str) -> Option<AttributeValue<'a>> {
    let mut rest = content.trim();
    if let Some(stripped) = rest.strip_prefix("<script") {
        rest = stripped;
    }

    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if rest.is_empty() || rest.starts_with('>') {
            return None;
        }

        let name_end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(rest.len());
        if name_end == 0 {
            return None;
        }

        let name = &rest[..name_end];
        rest = &rest[name_end..];
        rest = rest.trim_start();

        let value = if let Some(stripped) = rest.strip_prefix('=') {
            rest = stripped.trim_start();

            match rest.chars().next() {
                Some('"' | '\'') => {
                    let quote = rest.chars().next().unwrap();
                    rest = &rest[quote.len_utf8()..];
                    let end = rest.find(quote)?;
                    let value = &rest[..end];
                    rest = &rest[end + quote.len_utf8()..];
                    AttributeValue::Value(value)
                }
                Some(_) => {
                    let end =
                        rest.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(rest.len());
                    let end = end - usize::from(rest[..end].ends_with('/'));
                    let value = &rest[..end];
                    rest = &rest[end..];
                    AttributeValue::Value(value)
                }
                None => return None,
            }
        } else {
            AttributeValue::Empty
        };

        if name.eq_ignore_ascii_case(target) {
            return Some(value);
        }
    }
}

#[cfg(test)]
mod test_utils {
    use oxc_span::SourceType;

    use crate::loader::JavaScriptSource;

    use super::sections_are_in_order;

    /// A JS/TS section of a file, with its text.
    ///
    /// Tests of the partial loaders use this to check the text of the sections which a loader found.
    #[derive(Clone, Copy)]
    pub struct SourcePart<'a> {
        /// Text of the JS/TS code.
        pub source_text: &'a str,
        pub source_type: SourceType,
        /// Offset of start of the JS/TS code within the file.
        pub start: u32,
    }

    impl<'a> SourcePart<'a> {
        /// Collect a [`SourcePart`] for each of `sources`, into a `Vec`.
        /// `sources` must be the sections of a file whose text is `file_source_text`.
        ///
        /// # Panics
        /// Panics if `sources` are not in the order they appear in the file, or overlap.
        pub fn collect(sources: Vec<JavaScriptSource>, file_source_text: &'a str) -> Vec<Self> {
            assert!(
                sections_are_in_order(&sources, file_source_text.len()),
                "Sections are out of order, or overlap"
            );

            sources
                .into_iter()
                .map(|source| Self {
                    source_text: &file_source_text[source.start as usize..source.end as usize],
                    source_type: source.source_type,
                    start: source.start,
                })
                .collect()
        }
    }
}
