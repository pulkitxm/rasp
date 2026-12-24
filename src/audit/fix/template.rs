use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use super::page::{Page, attributes};
use super::sources::SIZE_LIMIT;
use super::tags::{self, Dialect, Tag, Value};
use crate::audit::discover::{Folder, relative};

const PLACES: [&str; 5] = ["{{", "{%", "<%", "<?php", "<?="];
const COMMON: [&str; 5] = ["html", "head", "body", "meta", "title"];
const HEAD: [&str; 3] = ["link", "script", "style"];
const ENOUGH: usize = 3;

fn fixed(tag: &Tag) -> impl Iterator<Item = (&str, &str)> {
    tag.attrs.iter().filter_map(|attr| match &attr.value {
        Value::Static(value) => Some((attr.name.as_str(), value.as_str())),
        Value::Empty => Some((attr.name.as_str(), "")),
        Value::Dynamic => None,
    })
}

struct Part {
    tag: Tag,
    words: Vec<String>,
    of_head: bool,
}

fn word(tag: &str, name: &str, value: &str) -> String {
    format!(
        "{}\0{}\0{}",
        tag.to_ascii_lowercase(),
        name.to_ascii_lowercase(),
        value.trim()
    )
}

struct Known {
    words: HashSet<String>,
    elements: Vec<(String, Vec<(String, String)>)>,
}

impl Known {
    fn of(page: &Page) -> Self {
        let mut words = HashSet::new();
        let mut elements = Vec::new();
        for element in page.elements() {
            let tag = element.value().name().to_ascii_lowercase();
            let attrs: Vec<(String, String)> = attributes(&element)
                .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
                .collect();
            words.extend(attrs.iter().map(|(name, value)| word(&tag, name, value)));
            if !attrs.is_empty() && !COMMON.contains(&tag.as_str()) {
                elements.push((tag, attrs));
            }
        }
        Self { words, elements }
    }

    fn has(&self, part: &Part) -> bool {
        part.words.iter().all(|word| self.words.contains(word))
    }

    fn is_explained_by(&self, parts: &[Part]) -> bool {
        self.elements.iter().all(|(name, attrs)| {
            parts.iter().any(|Part { tag, .. }| {
                tag.name.eq_ignore_ascii_case(name)
                    && attrs.iter().all(|(name, value)| {
                        tag.attrs.iter().any(|attr| {
                            attr.name.eq_ignore_ascii_case(name)
                                && match &attr.value {
                                    Value::Static(written) => written.trim() == value,
                                    Value::Empty => value.is_empty(),
                                    Value::Dynamic => true,
                                }
                        })
                    })
            })
        })
    }
}

fn telling(source: &str) -> Vec<Part> {
    let whole = source.to_ascii_lowercase().contains("<html");
    if !whole || !PLACES.iter().any(|place| source.contains(place)) {
        return Vec::new();
    }
    tags::scan(source, Dialect::Template)
        .into_iter()
        .filter(|tag| {
            !tag.conditional && !COMMON.contains(&tag.name.as_str()) && fixed(tag).next().is_some()
        })
        .map(|tag| Part {
            words: fixed(&tag)
                .map(|(name, value)| word(&tag.name, name, value))
                .collect(),
            of_head: HEAD.contains(&tag.name.as_str()),
            tag,
        })
        .collect()
}

fn makes(parts: &[Part], page: &Known) -> bool {
    let body = || parts.iter().filter(|part| !part.of_head);
    let shared = body().filter(|part| page.has(part)).count();
    (shared >= ENOUGH && shared * 2 >= body().count())
        || (shared > 0 && parts.iter().all(|part| page.has(part)) && page.is_explained_by(parts))
}

pub(crate) struct Templates(Vec<(String, Vec<Part>)>);

impl Templates {
    pub(crate) fn of(root: &Path, folders: &[Folder]) -> Self {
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
        let found = paths
            .into_iter()
            .filter(|path| std::fs::metadata(path).is_ok_and(|about| about.len() <= SIZE_LIMIT))
            .filter_map(|path| {
                let parts = telling(&String::from_utf8_lossy(&std::fs::read(&path).ok()?));
                (!parts.is_empty()).then(|| (relative(&path, root), parts))
            })
            .collect();
        Self(found)
    }

    pub(crate) fn name(
        &self,
        pages: &[(&PathBuf, &Page)],
        parts: &mut BTreeMap<PathBuf, String>,
    ) -> Option<String> {
        let made: Vec<(&PathBuf, &String)> = pages
            .iter()
            .filter_map(|(path, page)| Some((*path, self.maker_of(page)?)))
            .collect();
        for (path, template) in &made {
            _ = parts
                .entry((*path).clone())
                .or_insert_with(|| (*template).clone());
        }
        made.first()
            .filter(|_| made.len() == pages.len())
            .map(|(_, template)| (*template).clone())
    }

    fn maker_of(&self, page: &Page) -> Option<&String> {
        if self.0.is_empty() {
            return None;
        }
        let known = Known::of(page);
        let (template, _) = self.0.iter().find(|(_, parts)| makes(parts, &known))?;
        Some(template)
    }
}

#[cfg(test)]
mod tests {
    use super::{Known, telling};
    use crate::audit::fix::page::Page;

    fn makes(source: &str, page: &str) -> bool {
        let page = format!("<html lang=en><head><title>a</title></head><body>{page}</body></html>");
        super::makes(&telling(source), &Known::of(&Page::parse("a.html", page)))
    }

    fn template(body: &str) -> String {
        format!("<html lang=\"en\"><title>{{{{ t }}}}</title>{body}</html>")
    }

    #[test]
    fn a_template_makes_the_pages_that_it_explains() {
        let nav = "<nav class=\"top\"><a href=\"/\">Home</a></nav>{{ b }}";
        let page = "<nav class=top><a href=/>Home</a></nav><p>One</p>";
        assert!(makes(&template(nav), page));
        assert!(!makes(&template(nav), "<p>Else</p>"));
        assert!(!makes(&template(nav), &page.replace("<p>", "<p class=x>")));
        assert!(!makes(&template(nav), &page.replace("<a ", "<a id=x ")));
        assert!(!makes(&template("<a href=\"/\">Home</a>"), page));
        assert!(!makes(&template("<p>x</p>"), page));
        assert!(!makes(nav, page));
        let plain = template(nav).replace("{{ t }}", "x").replace("{{ b }}", "");
        assert!(!makes(&plain, page));
    }

    #[test]
    fn a_bare_layout_makes_nothing_by_its_head() {
        let bare = template(
            "<link rel=\"stylesheet\" href=\"{{ url }}\"><script src=\"{{ js }}\" defer></script>{% block c %}{% endblock %}",
        );
        for page in [
            "<link rel=stylesheet href=style.css><p>x</p>",
            "<link rel=stylesheet href=style.css><script src=a.js defer></script><a href=/ target=_blank>x</a>",
        ] {
            assert!(!makes(&bare, page), "{page}");
        }
    }

    #[test]
    fn a_layout_with_optional_parts_still_makes_its_pages() {
        let layout =
            "<header id=\"h\"><svg viewBox=\"0 0 1 1\"><linearGradient id=\"g\"/></svg></header>";
        let foot = "<footer class=\"f\"><a href=\"/about\">About</a></footer>";
        let page = format!("{layout}<p class=x>One</p>{foot}");
        for part in [
            "{{if .X}}<i class=\"i\">a</i>{{end}}",
            "{% for a in b %}<li class=\"i\">a</li>{% endfor %}",
            "{{#if x}}<i class=\"i\">a</i>{{/if}}",
            "<% if (x) { %><i class=\"i\">a</i><% } %>",
            "<?php if ($x): ?><i class=\"i\">a</i><?php endif ?>",
            "{% block c %}<i class=\"i\">a</i>{% endblock %}",
        ] {
            let source = template(&format!("{layout}{part}{{{{ body }}}}{foot}"));
            assert!(makes(&source, &page), "{part}");
        }
        let app = "<p class=\"1\"><p class=\"2\"><p class=\"3\"><p class=\"4\"><p class=\"5\">";
        let app = template(&format!("<header id=\"h\">{app}{foot}"));
        assert!(!makes(&app, &page));
    }
}
