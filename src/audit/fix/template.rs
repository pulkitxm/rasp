use std::path::{Path, PathBuf};

use scraper::ElementRef;

use super::page::{Page, attributes};
use super::sources::SIZE_LIMIT;
use super::tags::{self, Dialect, Tag, Value};
use crate::audit::discover::{Folder, relative};

const PAGES: usize = 12;
const PLACES: [&str; 5] = ["{{", "{%", "<%", "<?php", "<?="];
const ENOUGH: usize = 3;
const HEAD: [&str; 3] = ["link", "script", "style"];
const COMMON: [&str; 5] = ["html", "head", "body", "meta", "title"];

fn fixed(tag: &Tag) -> impl Iterator<Item = (&str, &str)> {
    tag.attrs.iter().filter_map(|attr| match &attr.value {
        Value::Static(value) => Some((attr.name.as_str(), value.as_str())),
        Value::Empty => Some((attr.name.as_str(), "")),
        Value::Dynamic => None,
    })
}

fn is_same(tag: &Tag, element: &ElementRef<'_>) -> bool {
    element.value().name().eq_ignore_ascii_case(&tag.name)
        && fixed(tag).all(|(name, value)| {
            attributes(element)
                .any(|(known, has)| known.eq_ignore_ascii_case(name) && has.trim() == value.trim())
        })
}

fn tells(name: &str) -> bool {
    !COMMON.contains(&name)
}

fn makes(source: &str, pages: &[&Page]) -> bool {
    let whole = source.to_ascii_lowercase().contains("<html");
    if !whole || !PLACES.iter().any(|place| source.contains(place)) {
        return false;
    }
    let tags: Vec<Tag> = tags::scan(source, Dialect::Template)
        .into_iter()
        .filter(|tag| !tag.conditional && tells(&tag.name) && fixed(tag).next().is_some())
        .collect();
    let pages = || pages.iter().take(PAGES);
    let (shared, other): (Vec<&Tag>, Vec<&Tag>) = tags
        .iter()
        .partition(|tag| pages().all(|page| page.elements().any(|element| is_same(tag, &element))));
    let in_body = |tags: &[&Tag]| {
        tags.iter()
            .filter(|tag| !HEAD.contains(&tag.name.as_str()))
            .count()
    };
    let body = in_body(&shared);
    if body >= ENOUGH && body >= in_body(&other) {
        return true;
    }
    !shared.is_empty()
        && other.is_empty()
        && pages().all(|page| {
            page.elements()
                .filter(|element| {
                    tells(element.value().name()) && attributes(element).next().is_some()
                })
                .all(|element| tags.iter().any(|tag| is_same(tag, &element)))
        })
}

pub(crate) fn template_of(root: &Path, folders: &[Folder], pages: &[&Page]) -> Option<String> {
    if pages.is_empty() {
        return None;
    }
    let mut paths: Vec<PathBuf> = crate::engine::walk(&[root.to_path_buf()], false)
        .into_iter()
        .filter(|entry| !entry.is_dir)
        .map(|entry| entry.path)
        .filter(|path| !folders.iter().any(|folder| path.starts_with(&folder.dir)))
        .filter(|path| {
            let shown = relative(path, root);
            let php = Path::new(&shown)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("php"));
            php || Dialect::detect(&shown) == Some(Dialect::Template)
        })
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter(|path| std::fs::metadata(path).is_ok_and(|about| about.len() <= SIZE_LIMIT))
        .find(|path| {
            std::fs::read(path).is_ok_and(|bytes| makes(&String::from_utf8_lossy(&bytes), pages))
        })
        .map(|path| relative(&path, root))
}

#[cfg(test)]
mod tests {
    use super::makes;
    use crate::audit::fix::page::Page;

    fn page(body: &str) -> Page {
        Page::parse(
            "a.html",
            format!("<html lang=en><head><title>a</title></head><body>{body}</body></html>"),
        )
    }

    fn template(body: &str) -> String {
        format!("<html lang=\"en\"><title>{{{{ t }}}}</title>{body}</html>")
    }

    #[test]
    fn a_template_makes_the_pages_that_it_explains() {
        let one = page("<nav class=top><a href=/>Home</a></nav><p>One</p>");
        let two = page("<nav class=top><a href=/>Home</a></nav><p>Two</p>");
        let other = page("<p>Else</p>");
        let more = page("<nav class=top><a href=/>Home</a></nav><p class=x>Two</p>");
        let nav = "<nav class=\"top\"><a href=\"/\">Home</a></nav>{{ b }}";
        assert!(makes(&template(nav), &[&one, &two]));
        assert!(!makes(&template(nav), &[&one, &other]));
        assert!(!makes(&template(nav), &[&one, &more]));
        assert!(!makes(&template("<a href=\"/\">Home</a>"), &[&one]));
        assert!(!makes(&template("<p>x</p>"), &[&one]));
        assert!(!makes(nav, &[&one]));
        let plain = template(nav).replace("{{ t }}", "x").replace("{{ b }}", "");
        assert!(!makes(&plain, &[&one]));
    }

    #[test]
    fn a_layout_with_optional_parts_still_makes_its_pages() {
        let layout =
            "<header id=\"h\"><svg viewBox=\"0 0 1 1\"><linearGradient id=\"g\"/></svg></header>";
        let foot = "<footer class=\"f\"><a href=\"/about\">About</a></footer>";
        let one = page(&format!("{layout}<p class=x>One</p>{foot}"));
        let two = page(&format!("{layout}<b class=y>Two</b>{foot}"));
        for part in [
            "{{if .X}}<i class=\"i\">a</i>{{end}}",
            "{% for a in b %}<li class=\"i\">a</li>{% endfor %}",
            "{{#if x}}<i class=\"i\">a</i>{{/if}}",
            "<% if (x) { %><i class=\"i\">a</i><% } %>",
            "<?php if ($x): ?><i class=\"i\">a</i><?php endif ?>",
            "{% block c %}<i class=\"i\">a</i>{% endblock %}",
        ] {
            let source = template(&format!("{layout}{part}{{{{ body }}}}{foot}"));
            assert!(makes(&source, &[&one, &two]), "{part}");
        }
        let app = template(&format!(
            "<header id=\"h\"><p class=\"1\"><p class=\"2\"><p class=\"3\"><p class=\"4\">{foot}"
        ));
        assert!(!makes(&app, &[&one, &two]));
    }
}
