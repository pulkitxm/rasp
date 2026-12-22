use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use scraper::{ElementRef, Html, Node};

use super::markup::{self, Tag};
use super::styles::{Sheet, Styles};
use crate::diagnostic::LineIndex;

const MARKER: &str = "rasp-tag";

#[derive(Debug)]
pub(crate) struct Page {
    pub(crate) display: String,
    pub(crate) source: String,
    pub(crate) tags: Vec<Tag>,
    pub(crate) document: Html,
    pub(crate) styles: Styles,
    has_templates: bool,
    lines: LineIndex,
}

fn marked(source: &str, tags: &[Tag]) -> String {
    let mut out = String::with_capacity(source.len() + tags.len() * 16);
    let mut from = 0;
    for (index, tag) in tags.iter().enumerate() {
        out.push_str(source.get(from..tag.name_end).unwrap_or_default());
        _ = write!(out, " {MARKER}=\"{index}\"");
        from = tag.name_end;
    }
    out.push_str(source.get(from..).unwrap_or_default());
    out
}

pub(crate) fn attributes<'a>(element: &ElementRef<'a>) -> impl Iterator<Item = (&'a str, &'a str)> {
    element.value().attrs().filter(|(name, _)| *name != MARKER)
}

impl Page {
    pub(crate) fn parse(display: &str, source: String) -> Self {
        let tags = markup::scan_page(&source);
        let document = Html::parse_document(&marked(&source, &tags));
        Self {
            display: display.to_owned(),
            lines: LineIndex::new(&source),
            has_templates: tags.iter().any(|tag| tag.name == "template"),
            source,
            tags,
            document,
            styles: Styles::default(),
        }
    }

    pub(crate) fn is_document(&self) -> bool {
        self.tags
            .iter()
            .any(|tag| tag.name == "html" || tag.name == "head")
            || self
                .source
                .trim_start_matches('\u{feff}')
                .trim_start()
                .get(..9)
                .is_some_and(|start| start.eq_ignore_ascii_case("<!doctype"))
    }

    pub(crate) fn leads_to(&self, tag: usize) -> bool {
        let mut from = 0;
        for (index, found) in self.tags.iter().enumerate().take(tag + 1) {
            let gap = self.source.get(from..found.span.start).unwrap_or_default();
            if !only_prologue(gap) || (index < tag && found.name != "html") {
                return false;
            }
            from = found.span.end;
        }
        true
    }

    pub(crate) fn local(&self, site: &Path, path: &Path, reference: &str) -> Option<PathBuf> {
        let base = self
            .named("base")
            .find_map(|base| base.attr("href"))
            .map(str::trim);
        let Some(base) = base.filter(|_| !reference.trim().starts_with("//")) else {
            return local_target(site, path, reference);
        };
        if has_scheme(base) || base.starts_with("//") {
            return None;
        }
        if has_scheme(reference) || reference.trim().starts_with('/') {
            return local_target(site, path, reference);
        }
        let folder = base.rfind('/').and_then(|end| base.get(..=end));
        let joined = format!("{}{}", folder.unwrap_or_default(), reference.trim());
        local_target(site, path, &joined)
    }

    pub(crate) fn elements(&self) -> impl Iterator<Item = ElementRef<'_>> {
        self.document
            .root_element()
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(|element| {
                !self.has_templates
                    || !element
                        .ancestors()
                        .any(|parent| matches!(parent.value(), Node::Fragment))
            })
    }

    pub(crate) fn named(&self, name: &str) -> impl Iterator<Item = ElementRef<'_>> {
        self.elements()
            .filter(move |element| element.value().name() == name)
    }

    pub(crate) fn tag_index(element: &ElementRef<'_>) -> Option<usize> {
        element.attr(MARKER)?.parse().ok()
    }

    pub(crate) fn tag(&self, element: &ElementRef<'_>) -> Option<&Tag> {
        self.tags.get(Self::tag_index(element)?)
    }

    pub(crate) fn line_of_offset(&self, offset: usize) -> usize {
        self.lines.line_of(offset) + 1
    }

    pub(crate) fn line(&self, element: &ElementRef<'_>) -> usize {
        self.tag(element)
            .map_or(1, |tag| self.line_of_offset(tag.span.start))
    }

    pub(crate) fn snippet(&self, element: &ElementRef<'_>) -> String {
        self.tag(element)
            .and_then(|tag| self.source.get(tag.span.clone()))
            .map_or_else(|| format!("<{}>", element.value().name()), shorten)
    }

    pub(crate) fn styled(mut self, styles: Styles) -> Self {
        self.styles = styles;
        self
    }
}

fn only_prologue(gap: &str) -> bool {
    let mut rest = gap;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        let close = if rest.starts_with("<!--") {
            "-->"
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            ">"
        } else {
            return rest.is_empty();
        };
        rest = rest.split_once(close).map_or("", |(_, rest)| rest);
    }
}

pub(crate) fn shorten(text: &str) -> String {
    const LIMIT: usize = 200;
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= LIMIT {
        return flat;
    }
    let mut short: String = flat.chars().take(LIMIT).collect();
    short.push_str("...");
    short
}

fn selector_part(element: &ElementRef<'_>) -> String {
    let value = element.value();
    let name = value.name().to_ascii_lowercase();
    if let Some(id) = value.id().filter(|id| !id.is_empty()) {
        return format!("{name}#{id}");
    }
    value
        .classes()
        .next()
        .map_or_else(|| name.clone(), |class| format!("{name}.{class}"))
}

pub(crate) fn selector(element: &ElementRef<'_>) -> String {
    let mut parts = vec![selector_part(element)];
    for parent in element.ancestors().filter_map(ElementRef::wrap) {
        if parts.len() >= 4 || parent.value().name() == "html" {
            break;
        }
        parts.push(selector_part(&parent));
    }
    parts.reverse();
    parts.join(" > ")
}

pub(crate) fn at_path<'a>(document: &'a Html, path: &str) -> Option<ElementRef<'a>> {
    let mut steps = path.split(',');
    let mut node = document.tree.root();
    while let Some(index) = steps.next() {
        let index: usize = index.parse().ok()?;
        let name = steps.next()?;
        node = node
            .children()
            .filter(|child| match child.value() {
                Node::Text(text) => !text.trim().is_empty(),
                _ => true,
            })
            .nth(index)?;
        if !node
            .value()
            .as_element()
            .is_some_and(|element| element.name().eq_ignore_ascii_case(name))
        {
            return None;
        }
    }
    ElementRef::wrap(node)
}

fn has_scheme(reference: &str) -> bool {
    reference
        .trim()
        .split_once(':')
        .is_some_and(|(scheme, _)| !scheme.is_empty() && !scheme.contains(['/', '?', '#', '.']))
}

fn local_target(site: &Path, page: &Path, reference: &str) -> Option<PathBuf> {
    let reference = reference.trim();
    if has_scheme(reference) || reference.starts_with("//") {
        return None;
    }
    let clean = reference.split(['?', '#']).next().unwrap_or_default();
    if clean.is_empty() {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(clean)
        .decode_utf8_lossy()
        .into_owned();
    let target = decoded.strip_prefix('/').map_or_else(
        || page.parent().unwrap_or(site).join(&decoded),
        |absolute| site.join(absolute),
    );
    target.is_file().then_some(target)
}

#[derive(Debug, Default)]
pub(crate) struct Sheets {
    loaded: Mutex<HashMap<PathBuf, Option<Arc<Sheet>>>>,
}

const IMPORT_DEPTH: usize = 4;

impl Sheets {
    pub(crate) fn files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = self
            .loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, sheet)| sheet.is_some())
            .map(|(path, _)| path.clone())
            .collect();
        files.sort();
        files
    }

    fn load(&self, path: &Path) -> Option<Arc<Sheet>> {
        let known = self
            .loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(path)
            .cloned();
        if let Some(sheet) = known {
            return sheet;
        }
        let sheet = std::fs::read(path)
            .ok()
            .map(|bytes| Arc::new(Sheet::parse(&String::from_utf8_lossy(&bytes))));
        drop(
            self.loaded
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(path.to_path_buf(), sheet.clone()),
        );
        sheet
    }

    fn follow(
        &self,
        site: &Path,
        from: &Path,
        sheet: Arc<Sheet>,
        depth: usize,
        found: &mut Vec<Arc<Sheet>>,
    ) -> bool {
        let mut complete = true;
        for import in &sheet.imports {
            let next = local_target(site, from, import)
                .filter(|_| depth < IMPORT_DEPTH)
                .and_then(|path| self.load(&path).map(|sheet| (path, sheet)));
            complete &= match next {
                Some((path, sheet)) => self.follow(site, &path, sheet, depth + 1, found),
                None => false,
            };
        }
        found.push(sheet);
        complete
    }

    pub(crate) fn of(&self, site: &Path, path: &Path, page: &Page) -> Styles {
        let mut found = Vec::new();
        let mut complete = true;
        for element in page.elements() {
            let value = element.value();
            match value.name() {
                "style" if value.attr("media") != Some("print") => {
                    complete &= for_every_screen(value.attr("media"));
                    let css: String = element.text().collect();
                    let sheet = Arc::new(Sheet::parse(&css));
                    complete &= self.follow(site, path, sheet, 0, &mut found);
                }
                "link" if loads_styles(&element) => {
                    complete &= for_every_screen(value.attr("media"));
                    let sheet = value
                        .attr("href")
                        .and_then(|href| page.local(site, path, href))
                        .and_then(|file| self.load(&file).map(|sheet| (file, sheet)));
                    complete &= match sheet {
                        Some((file, sheet)) => self.follow(site, &file, sheet, 0, &mut found),
                        None => false,
                    };
                }
                _ => {}
            }
        }
        Styles::new(found, complete)
    }
}

fn for_every_screen(media: Option<&str>) -> bool {
    media.is_none_or(|media| {
        matches!(
            media.trim().to_ascii_lowercase().as_str(),
            "" | "all" | "screen" | "print"
        )
    })
}

fn loads_styles(link: &ElementRef<'_>) -> bool {
    let swapped = link.attr("onload").is_some();
    let preloaded = link.attr("as") == Some("style") && swapped;
    preloaded || (is_stylesheet(link) && (link.attr("media") != Some("print") || swapped))
}

pub(crate) fn is_stylesheet(link: &ElementRef<'_>) -> bool {
    link.attr("rel").is_some_and(|rel| {
        rel.split_ascii_whitespace()
            .any(|rel| rel.eq_ignore_ascii_case("stylesheet"))
    })
}

#[cfg(test)]
mod tests {
    use super::{Page, Sheets, at_path, selector};

    #[test]
    fn elements_know_their_source_even_when_the_parser_moves_them() {
        let source = "<p>a<table><img id=moved><tr><td><img id=kept></table>\n<svg><title>x</title><img></svg><noscript><img id=raw></noscript>";
        let page = Page::parse("x.html", source.to_owned());
        let images: Vec<&str> = page
            .named("img")
            .filter_map(|image| page.tag(&image))
            .filter_map(|tag| page.source.get(tag.span.clone()))
            .collect();
        assert_eq!(images, ["<img id=moved>", "<img id=kept>", "<img>"]);
        assert_eq!(page.line(&page.named("svg").next().unwrap()), 2, "line");
    }

    #[test]
    fn selectors_and_paths_are_the_ones_lighthouse_prints() {
        let page = Page::parse(
            "x.html",
            "<!doctype html>\n<html lang=en><head><title>x</title></head>\n<body id=top>\n<!-- c --> <div class=\"a b\"><ul><li><a href=x class=link>x</a></li></ul></div></body></html>"
                .to_owned(),
        );
        let link = page.named("a").next().unwrap();
        assert_eq!(selector(&link), "div.a > ul > li > a.link", "selector");
        let found = at_path(&page.document, "1,HTML,1,BODY,1,DIV,0,UL,0,LI,0,A").unwrap();
        assert_eq!(Page::tag_index(&found), Page::tag_index(&link), "path");
        assert!(
            at_path(&page.document, "1,HTML,1,BODY,0,DIV").is_none(),
            "wrong"
        );
    }

    #[test]
    fn stylesheets_follow_imports_and_know_when_one_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("a.css"),
            "@import \"b.css\"; p { width: 1px; }",
        )
        .unwrap();
        std::fs::write(dir.path().join("b.css"), "p{height:2px}").unwrap();
        let path = dir.path().join("index.html");
        let sheets = Sheets::default();
        let page = Page::parse(
            "index.html",
            "<link rel=stylesheet href=/a.css><p>x</p>".to_owned(),
        );
        let styles = sheets.of(dir.path(), &path, &page);
        assert!(styles.complete, "complete");
        let paragraph = page.named("p").next().unwrap();
        assert_eq!(styles.values(&paragraph, "height"), ["2px"], "import");
        let remote = Page::parse(
            "index.html",
            "<link rel=stylesheet href=https://cdn.example/a.css>".to_owned(),
        );
        assert!(!sheets.of(dir.path(), &path, &remote).complete, "remote");
    }
}
