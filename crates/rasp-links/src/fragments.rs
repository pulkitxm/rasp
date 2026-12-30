use std::collections::HashSet;

use percent_encoding::percent_decode_str;
use regex::Regex;
use url::Url;

use crate::extract::Kind;
use crate::settings::Fragments;
use crate::{html, markdown};

const DIRECTIVE: &str = ":~:";

#[derive(Debug, Default)]
pub(crate) struct Targets {
    ids: HashSet<String>,
    shown: Option<String>,
}

impl Targets {
    pub(crate) fn read(kind: Kind, text: &str, is_mdx: bool) -> Option<Self> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        match kind {
            Kind::Markdown => Some(Self {
                ids: markdown::anchors(text, is_mdx),
                shown: None,
            }),
            Kind::Html => Some(Self {
                ids: html::ids(text).collect(),
                shown: text.contains('<').then(|| html::shown_text(text)),
            }),
            Kind::Css | Kind::Xml | Kind::Plain => None,
        }
    }

    pub(crate) fn hold(&self, url: &Url, checks: Fragments) -> bool {
        let fragment = url.fragment().unwrap_or_default();
        let (id, directive) = fragment.split_once(DIRECTIVE).unwrap_or((fragment, ""));
        if checks.anchors && !self.holds_id(url, id) {
            return false;
        }
        let Some(shown) = self.shown.as_ref().filter(|_| checks.text) else {
            return true;
        };
        directive
            .split('&')
            .filter_map(|part| pattern(part.strip_prefix("text=")?))
            .all(|text| text.is_match(shown))
    }

    fn holds_id(&self, url: &Url, id: &str) -> bool {
        if id.is_empty() || id.eq_ignore_ascii_case("top") {
            return true;
        }
        let decoded = percent_decode_str(id).decode_utf8_lossy();
        let is_markdown = self.shown.is_none();
        let small = is_markdown.then(|| decoded.to_lowercase());
        let mut named = vec![id.to_owned(), decoded.into_owned()];
        named.extend(small);
        let is_github = url
            .host_str()
            .is_some_and(|host| host.ends_with("github.com"));
        named.iter().any(|name| self.ids.contains(name))
            || is_github
                && named
                    .iter()
                    .any(|name| self.ids.contains(&format!("user-content-{name}")))
    }
}

pub(crate) fn is_asked(url: &Url, checks: Fragments) -> bool {
    let fragment = url.fragment().unwrap_or_default();
    let (id, directive) = fragment.split_once(DIRECTIVE).unwrap_or((fragment, ""));
    checks.anchors && !id.is_empty() || checks.text && !directive.is_empty()
}

fn pattern(directive: &str) -> Option<Regex> {
    let mut parts: Vec<&str> = directive.split(',').collect();
    let has_prefix = parts.len() >= 2 && parts.first()?.ends_with('-');
    let prefix = has_prefix.then(|| parts.remove(0).trim_end_matches('-'));
    let has_suffix = parts.len() >= 2 && parts.last()?.starts_with('-');
    let suffix = if has_suffix { parts.pop() } else { None };
    let (start, end) = match parts.as_slice() {
        [start] if !start.is_empty() => (*start, None),
        [start, end] if !start.is_empty() => (*start, Some(*end)),
        _ => return None,
    };
    let words = |text: &str| {
        let text = percent_decode_str(text).decode_utf8_lossy();
        let words: Vec<&str> = text.split_whitespace().collect();
        regex::escape(&words.join(" "))
    };
    let mut pattern = prefix.map_or_else(String::new, |prefix| format!("{}\\s*", words(prefix)));
    pattern.push_str(&words(start));
    if let Some(end) = end {
        pattern.push_str(".+?");
        pattern.push_str(&words(end));
    }
    if let Some(suffix) = suffix {
        pattern.push_str("\\s*");
        pattern.push_str(&words(suffix.trim_start_matches('-')));
    }
    Regex::new(&pattern).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Fragments = Fragments {
        anchors: true,
        text: true,
    };

    fn holds(kind: Kind, text: &str, url: &str) -> bool {
        let url = Url::parse(url).unwrap();
        Targets::read(kind, text, false).is_none_or(|targets| targets.hold(&url, ALL))
    }

    #[test]
    fn anchors_are_found_in_every_spelling() {
        let page = "# Größe\n<a id=\"Big-One\"></a><a name=user-content-x></a>\n";
        for (url, wanted) in [
            ("file:///a.md#größe", true),
            ("file:///a.md#Gr%C3%B6%C3%9Fe", true),
            ("file:///a.md#Big-One", true),
            ("file:///a.md#big-one", false),
            ("file:///a.md#TOP", true),
            ("file:///a.md#", true),
            ("file:///a.md#x", false),
            ("https://github.com/a/b#x", true),
        ] {
            assert_eq!(holds(Kind::Markdown, page, url), wanted, "{url}");
        }
        assert!(holds(Kind::Plain, "", "file:///a.txt#x"));
        assert!(!holds(Kind::Html, "<p id=a>", "file:///a.html#A"));
        assert!(holds(Kind::Markdown, "\u{feff}# A\n", "file:///a.md#a"));
    }

    #[test]
    fn text_in_a_page_is_found() {
        let page = "<p>One  two\nthree</p><p>four (five)</p>";
        for (directive, wanted) in [
            ("text=one", false),
            ("text=One%20two", true),
            ("text=One,four", true),
            ("text=four,One", false),
            ("text=One-,two%20three", true),
            ("text=One-,three", false),
            ("text=two,-three", true),
            ("text=two,-four", false),
            ("text=(five)&text=six", false),
            ("other=x", true),
        ] {
            let url = format!("file:///a.html#:~:{directive}");
            assert_eq!(holds(Kind::Html, page, &url), wanted, "{directive}");
        }
    }
}
