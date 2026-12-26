use std::sync::LazyLock;

use oxc_formatter_htmlish::HtmlishVariant;
use regex::Regex;

fn pattern(text: &str) -> Option<Regex> {
    Regex::new(text).ok()
}

static NOT_SERVER_CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r#"(?is)<!--(?:[^\[>].*?)?-->|<script\s[^>]*?\btype\s*=\s*["']?[^"'\s>]*(?:template|tmpl|html|ejs|underscore)[^>]*>.*?</script\s*>"#,
    )
});
static MAKO_LINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"(?m)^[ \t]*%[ \t]*end(?:if|for|while|try|with)[ \t]*\r?$"));
fn has(html: &str) -> bool {
    MAKO_LINE.as_ref().is_some_and(|line| line.is_match(html))
        || html.contains("<%")
            && NOT_SERVER_CODE
                .as_ref()
                .is_some_and(|other| other.replace_all(html, "").contains("<%"))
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
