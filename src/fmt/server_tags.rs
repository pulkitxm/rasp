use std::sync::LazyLock;

use oxc_formatter_htmlish::HtmlishVariant;
use regex::Regex;

fn pattern(text: &str) -> Option<Regex> {
    Regex::new(text).ok()
}

static TEMPLATE_SCRIPT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r#"(?is)^<script\s[^>]*?\btype\s*=\s*["']?[^"'\s>]*(?:template|tmpl|html|ejs|underscore)[^>]*>"#,
    )
});
static SCRIPT_END: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"(?i)</script\s*>"));
static MAKO_LINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?m)^[ \t]*%[ \t]*end(?:if|for|while|try|with)[ \t]*\r?$"));
fn has(html: &str) -> bool {
    MAKO_LINE.as_ref().is_some_and(|line| line.is_match(html))
        || html.contains("<%") && outside_browser_code(html).contains("<%")
}

fn outside_browser_code(html: &str) -> String {
    let mut kept = String::with_capacity(html.len());
    let mut copied = 0;
    let mut at = 0;
    let mut comment_ends = Ahead::default();
    let mut script_ends = Ahead::default();
    let mut tag_ends = Ahead::default();
    let mut plain_until = 0;
    while let Some(open) = html
        .as_bytes()
        .get(at..)
        .and_then(|rest| memchr::memchr(b'<', rest))
    {
        let start = at + open;
        let rest = html.get(start..).unwrap_or_default();
        at = start + 1;
        let is_comment = rest
            .strip_prefix("<!--")
            .is_some_and(|inside| !inside.starts_with(['[', '>']));
        let end = if is_comment {
            comment_ends.next(start + 4, |from| {
                let end = from + html.get(from..)?.find("-->")? + 3;
                Some((end - 3, end))
            })
        } else if rest
            .get(..7)
            .is_some_and(|name| name.eq_ignore_ascii_case("<script"))
        {
            let tag_end = tag_ends.next(start, |from| {
                let end = from + html.get(from..)?.find('>')? + 1;
                Some((end - 1, end))
            });
            let script_end = tag_end.filter(|end| *end > plain_until).and_then(|end| {
                script_ends.next(end, |from| {
                    SCRIPT_END
                        .as_ref()?
                        .find_at(html, from)
                        .map(|found| (found.start(), found.end()))
                })
            });
            let tag = tag_end.and_then(|end| html.get(start..end)).unwrap_or("");
            let template = script_end.is_some()
                && TEMPLATE_SCRIPT
                    .as_ref()
                    .is_some_and(|script| script.is_match(tag));
            if !template && tag.chars().nth(7).is_some_and(char::is_whitespace) {
                plain_until = start + tag.len();
            }
            script_end.filter(|_| template)
        } else {
            None
        };
        if let Some(end) = end {
            kept.push_str(html.get(copied..start).unwrap_or_default());
            copied = end;
            at = end;
        }
    }
    kept.push_str(html.get(copied..).unwrap_or_default());
    kept
}

#[derive(Clone, Copy, Default)]
enum Ahead {
    #[default]
    Unknown,
    Found {
        start: usize,
        end: usize,
    },
    Nowhere,
}

impl Ahead {
    fn next(
        &mut self,
        from: usize,
        find: impl Fn(usize) -> Option<(usize, usize)>,
    ) -> Option<usize> {
        if matches!(self, Self::Unknown)
            || matches!(self, Self::Found { start, .. } if *start < from)
        {
            *self = find(from).map_or(Self::Nowhere, |(start, end)| Self::Found { start, end });
        }
        match self {
            Self::Found { end, .. } => Some(*end),
            Self::Unknown | Self::Nowhere => None,
        }
    }
}

pub(super) fn has_in(variant: HtmlishVariant, html: &str) -> bool {
    has(html) || is_cms_page(variant, html)
}

pub(super) fn format<E>(
    variant: HtmlishVariant,
    html: &str,
    format: impl Fn(&str) -> Result<String, E>,
) -> Option<String> {
    let is_page = matches!(variant, HtmlishVariant::Html | HtmlishVariant::Xhtml);
    if !is_page || is_cms_page(variant, html) {
        return None;
    }
    super::template::format_server_html(html, format)
        .filter(|formatted| !is_cms_page(variant, formatted))
}

pub(super) fn is_cms_page(variant: HtmlishVariant, html: &str) -> bool {
    matches!(variant, HtmlishVariant::Html | HtmlishVariant::Xhtml)
        && !html
            .trim_start_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}')
            .starts_with('<')
        && html.lines().any(|line| {
            let line = line.trim_end();
            line.len() > 1 && line.bytes().all(|byte| byte == b'=')
        })
}

#[cfg(test)]
mod before;

#[cfg(test)]
mod tests {
    use oxc_formatter_htmlish::HtmlishVariant;

    use super::has_in;

    #[test]
    fn code_that_runs_on_the_server_is_found() {
        for page in [
            "<p><%= name %></p>",
            "<%inherit file=\"main.html\" />\n<p>x</p>",
            "<script>\nvar a = JSON.parse('<%- data %>');\n</script>",
            "<ul>\n  % for item in items:\n  <li>x</li>\n  % endfor\n</ul>",
            "<!--[if IE]><script src=<%= url %>></script><![endif]-->",
            "url = \"/blog\"\n\n[posts]\n==\n<p>x</p>",
            "==\r\n<p>x</p>",
        ] {
            assert!(has_in(HtmlishVariant::Html, page), "{page}");
        }
    }

    #[test]
    fn templates_for_the_browser_and_comments_are_not_server_code() {
        for page in [
            "<!-- <% x %> -->\n<p>x</p>",
            "<script type=\"text/template\"><% if (a) { %>b<% } %></script>",
            "<script id=\"row\" type='text/x-tmpl'><%= a %></script>",
            "<p>50 % endif</p>",
            "<pre>\nTitle\n=====\n</pre>",
            "a == b\n<p>x</p>",
            "\u{FEFF}<!doctype html>\n<pre>\nTitle\n=====\n</pre>",
        ] {
            assert!(!has_in(HtmlishVariant::Html, page), "{page}");
        }
    }
}
