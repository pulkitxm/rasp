use std::path::{Path, PathBuf};

use super::page::{Page, attributes};
use super::sources::SIZE_LIMIT;
use super::tags::{self, Dialect, Tag, Value};
use crate::audit::discover::{Folder, relative};

const PAGES: usize = 12;
const PLACES: [&str; 5] = ["{{", "{%", "<%", "<?php", "<?="];
const COMMON: [&str; 5] = ["html", "head", "body", "meta", "title"];

fn fixed(tag: &Tag) -> impl Iterator<Item = (&str, &str)> {
    tag.attrs.iter().filter_map(|attr| match &attr.value {
        Value::Static(value) => Some((attr.name.as_str(), value.as_str())),
        Value::Empty => Some((attr.name.as_str(), "")),
        Value::Dynamic => None,
    })
}

fn is_on(tag: &Tag, page: &Page) -> bool {
    page.named(&tag.name).any(|element| {
        fixed(tag).all(|(name, value)| {
            attributes(&element).any(|(known, has)| known == name && has.trim() == value.trim())
        })
    })
}

fn makes(source: &str, pages: &[&Page]) -> bool {
    let whole = source.to_ascii_lowercase().contains("<html");
    if !whole || !PLACES.iter().any(|place| source.contains(place)) {
        return false;
    }
    let tags: Vec<Tag> = tags::scan(source, Dialect::Template)
        .into_iter()
        .filter(|tag| !tag.conditional)
        .collect();
    let telling = tags
        .iter()
        .any(|tag| !COMMON.contains(&tag.name.as_str()) && fixed(tag).next().is_some());
    telling
        && pages
            .iter()
            .take(PAGES)
            .all(|page| tags.iter().all(|tag| is_on(tag, page)))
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
        .find(|path| std::fs::read_to_string(path).is_ok_and(|source| makes(&source, pages)))
        .map(|path| relative(&path, root))
}

#[cfg(test)]
mod tests {
    use super::makes;
    use crate::audit::fix::page::Page;

    #[test]
    fn a_template_makes_the_pages_that_have_all_its_tags() {
        let page = |body: &str| {
            Page::parse(
                "a.html",
                format!("<html lang=en><head><title>a</title></head><body>{body}</body></html>"),
            )
        };
        let one = page("<nav class=top><a href=/>Home</a></nav><p>One</p>");
        let two = page("<nav class=top><a href=/>Home</a></nav><p>Two</p>");
        let other = page("<p>Else</p>");
        let layout = "<html lang=\"en\"><title>{{ t }}</title><nav class=\"top\"><a href=\"/\">Home</a></nav>{{ b }}</html>";
        assert!(makes(layout, &[&one, &two]));
        assert!(!makes(layout, &[&one, &other]));
        assert!(!makes(
            "<html><title>{{ t }}</title><p>x</p></html>",
            &[&one]
        ));
        assert!(!makes(
            &layout.replace("{{ t }}", "x").replace("{{ b }}", ""),
            &[&one]
        ));
        assert!(!makes("<nav class=\"top\">{{ b }}</nav>", &[&one]));
    }
}
