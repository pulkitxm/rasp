use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use scraper::{ElementRef, Html, Node};

use super::styles::{Medium, Sheet, Styles};
use super::tags::{self, Tag};
use crate::audit::discover::Folder;
use crate::audit::serve::below;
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
    base: OnceCell<Option<String>>,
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
        let tags = tags::scan_page(&source);
        let document = Html::parse_document(&marked(&source, &tags));
        Self {
            display: display.to_owned(),
            lines: LineIndex::new(&source),
            base: OnceCell::new(),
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

    pub(crate) fn local(&self, folder: &Folder, path: &Path, reference: &str) -> Option<PathBuf> {
        let base = self.base.get_or_init(|| {
            self.named("base")
                .find_map(|base| base.attr("href"))
                .map(|base| base.trim().to_owned())
        });
        let Some(base) = base
            .as_deref()
            .filter(|_| !reference.trim().starts_with("//"))
        else {
            return local_target(folder, path, reference);
        };
        if has_scheme(base) || base.starts_with("//") {
            return None;
        }
        if has_scheme(reference) || reference.trim().starts_with('/') {
            return local_target(folder, path, reference);
        }
        let above = base.rfind('/').and_then(|end| base.get(..=end));
        let joined = format!("{}{}", above.unwrap_or_default(), reference.trim());
        local_target(folder, path, &joined)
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

    pub(crate) fn line_of_offset(&self, offset: usize) -> usize {
        self.lines.line_of(offset) + 1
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

pub(super) fn has_scheme(reference: &str) -> bool {
    reference
        .trim()
        .split_once(':')
        .is_some_and(|(scheme, _)| !scheme.is_empty() && !scheme.contains(['/', '?', '#', '.']))
}

fn without_dots(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if plain.file_name().is_some() => _ = plain.pop(),
            _ => plain.push(part),
        }
    }
    plain
}

pub(crate) fn google_styles(address: &str) -> Option<&str> {
    let address = address.trim();
    let rest = ["https:", "http:"]
        .iter()
        .find_map(|scheme| {
            let (start, rest) = address.split_at_checked(scheme.len())?;
            start.eq_ignore_ascii_case(scheme).then_some(rest)
        })
        .unwrap_or(address);
    rest.strip_prefix("//fonts.googleapis.com/css")
        .filter(|rest| rest.starts_with(['?', '2']))
}

pub(crate) fn asks_for_swap(address: &str) -> Option<&'static str> {
    let more = google_styles(address)?;
    if more.contains("display=") || more.contains('#') {
        return None;
    }
    Some(if more.contains('?') {
        "&display=swap"
    } else {
        "?display=swap"
    })
}

pub(crate) fn automatic_display(address: &str) -> Option<Range<usize>> {
    const ASKED: &str = "display=auto";
    _ = google_styles(address)?;
    address.match_indices(ASKED).find_map(|(at, _)| {
        let end = at + ASKED.len();
        let begins = address.get(..at)?.ends_with(['?', '&', ';']);
        let ends = address
            .get(end..)?
            .trim_end()
            .chars()
            .next()
            .is_none_or(|next| next == '&');
        (begins && ends).then_some(end - "auto".len()..end)
    })
}

pub(super) fn local_target(folder: &Folder, page: &Path, reference: &str) -> Option<PathBuf> {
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
    let target = without_dots(&if decoded.starts_with('/') {
        folder
            .dir
            .join(below(&folder.mount, &decoded)?.trim_start_matches('/'))
    } else {
        page.parent().unwrap_or(&folder.dir).join(&decoded)
    });
    target.is_file().then_some(target)
}

type Loaded = HashMap<(PathBuf, Medium), Option<Arc<Sheet>>>;

#[derive(Debug, Default)]
pub(crate) struct Sheets {
    loaded: Mutex<Loaded>,
}

const IMPORT_DEPTH: usize = 4;

impl Sheets {
    pub(crate) fn files(&self) -> BTreeSet<PathBuf> {
        self.loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|((_, medium), sheet)| *medium != Medium::Print && sheet.is_some())
            .map(|((path, _), _)| path.clone())
            .collect()
    }

    fn load(&self, path: &Path, medium: Medium) -> Option<Arc<Sheet>> {
        let key = (path.to_path_buf(), medium);
        let known = self
            .loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned();
        if let Some(sheet) = known {
            return sheet;
        }
        let sheet = rasp_write::read_disk(path).ok().map(|bytes| {
            let css = String::from_utf8_lossy(&bytes);
            Arc::new(Sheet::parse(&css, medium))
        });
        drop(
            self.loaded
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(key, sheet.clone()),
        );
        sheet
    }

    fn follow(
        &self,
        folder: &Folder,
        from: &Path,
        sheet: Arc<Sheet>,
        depth: usize,
        found: &mut Vec<Arc<Sheet>>,
    ) -> bool {
        let mut complete = !sheet.partly;
        for import in sheet.imports.iter().filter(|import| !only_fonts(import)) {
            let next = local_target(folder, from, import)
                .filter(|_| depth < IMPORT_DEPTH)
                .and_then(|path| self.load(&path, sheet.medium).map(|sheet| (path, sheet)));
            complete &= match next {
                Some((path, sheet)) => self.follow(folder, &path, sheet, depth + 1, found),
                None => false,
            };
        }
        found.push(sheet);
        complete
    }

    pub(crate) fn of(&self, folder: &Folder, path: &Path, page: &Page) -> Styles {
        let mut found = Vec::new();
        let mut complete = !(limits_styles(page)
            || has_sets(page)
            || page.has_templates && page.source.contains("shadowroot"));
        for element in page.elements() {
            let value = element.value();
            match value.name() {
                "style" if only_for_print(value.attr("media")) => {
                    let css: String = element.text().collect();
                    let sheet = Arc::new(Sheet::parse(&css, Medium::Print));
                    complete &= self.follow(folder, path, sheet, 0, &mut found);
                }
                "style" => {
                    complete &= is_plain_css(&element);
                    complete &= for_every_screen(value.attr("media"));
                    let css: String = element.text().collect();
                    let sheet = Arc::new(Sheet::parse(&css, medium_of(value.attr("media"))));
                    complete &= self.follow(folder, path, sheet, 0, &mut found);
                }
                "link" if loads_styles(&element) => {
                    complete &= (for_every_screen(value.attr("media"))
                        || value.attr("onload").is_some())
                        && is_always_on(&element)
                        && is_plain_css(&element);
                    let sheet = value
                        .attr("href")
                        .and_then(|href| page.local(folder, path, href))
                        .and_then(|file| {
                            let medium = medium_of(value.attr("media"));
                            self.load(&file, medium).map(|sheet| (file, sheet))
                        });
                    complete &= match sheet {
                        Some((file, sheet)) => self.follow(folder, &file, sheet, 0, &mut found),
                        None => value.attr("href").is_some_and(only_fonts),
                    };
                }
                "link" if is_stylesheet(&element) => {
                    let href = value.attr("href").unwrap_or_default();
                    complete &= page.local(folder, path, href).map_or_else(
                        || only_fonts(href),
                        |file| {
                            self.load(&file, Medium::Print).is_some_and(|sheet| {
                                self.follow(folder, &file, sheet, 0, &mut found)
                            })
                        },
                    );
                }
                _ => {}
            }
        }
        let quirks = page.document.quirks_mode != Html::new_document().quirks_mode;
        let names_differ = || {
            found.iter().any(|sheet| sheet.cased > 0)
                || page.elements().any(|element| {
                    element
                        .value()
                        .classes()
                        .chain(element.value().id())
                        .any(|name| name.contains(char::is_uppercase))
                })
        };
        complete &= !quirks || !names_differ();
        Styles::new(found, complete)
    }
}

fn only_fonts(address: &str) -> bool {
    google_styles(address).is_some()
}

pub(crate) fn has_a_print_sheet(page: &Page) -> bool {
    page.elements()
        .filter(|element| element.value().name() == "style" || is_stylesheet(element))
        .filter(|element| only_for_print(element.attr("media")))
        .any(|element| !loads_styles(&element) && !element.attr("href").is_some_and(only_fonts))
}

fn medium_of(media: Option<&str>) -> Medium {
    if media.is_some_and(|media| media.trim().eq_ignore_ascii_case("screen")) {
        Medium::Screen
    } else {
        Medium::All
    }
}

fn only_for_print(media: Option<&str>) -> bool {
    media.is_some_and(|media| media.trim().eq_ignore_ascii_case("print"))
}

fn is_plain_css(element: &ElementRef<'_>) -> bool {
    let kind = element.attr("type").unwrap_or_default().trim();
    kind.is_empty() || kind.eq_ignore_ascii_case("text/css")
}

fn has_sets(page: &Page) -> bool {
    let chosen = page.named("meta").any(|meta| {
        meta.attr("http-equiv")
            .is_some_and(|name| name.trim().eq_ignore_ascii_case("default-style"))
    });
    let titles: BTreeSet<&str> = page
        .elements()
        .filter(|element| element.value().name() == "style" || is_stylesheet(element))
        .filter_map(|element| element.attr("title"))
        .filter(|title| !title.is_empty())
        .collect();
    titles.len() > usize::from(!chosen)
}

fn limits_styles(page: &Page) -> bool {
    let policies = page
        .named("meta")
        .filter(|meta| {
            meta.attr("http-equiv")
                .is_some_and(|name| name.trim().eq_ignore_ascii_case("content-security-policy"))
        })
        .filter_map(|meta| meta.attr("content"));
    let has_inline = || {
        page.elements()
            .any(|element| element.value().name() == "style" || element.attr("style").is_some())
    };
    let has_sheets = || page.named("link").any(|link| is_stylesheet(&link));
    policies.into_iter().any(|policy| {
        let policy = policy.to_ascii_lowercase();
        if policy.contains("style-src-") {
            return true;
        }
        let rules = |name: &str| {
            policy.split(';').find_map(|rule| {
                let mut words = rule.split_whitespace();
                (words.next()? == name).then(|| words.collect::<Vec<_>>())
            })
        };
        let Some(allowed) = rules("style-src").or_else(|| rules("default-src")) else {
            return false;
        };
        let inline = allowed.contains(&"'unsafe-inline'")
            && !allowed
                .iter()
                .any(|word| word.starts_with("'nonce-") || word.starts_with("'sha"));
        let own = allowed.contains(&"'self'") || allowed.contains(&"*");
        (!inline && has_inline()) || (!own && has_sheets())
    })
}

fn for_every_screen(media: Option<&str>) -> bool {
    media.is_none_or(|media| {
        matches!(
            media.trim().to_ascii_lowercase().as_str(),
            "" | "all" | "screen"
        )
    })
}

pub(crate) fn is_always_on(link: &ElementRef<'_>) -> bool {
    link.attr("disabled").is_none()
        && !link.attr("rel").is_some_and(|rel| {
            rel.split_ascii_whitespace()
                .any(|rel| rel.eq_ignore_ascii_case("alternate"))
        })
}

fn loads_styles(link: &ElementRef<'_>) -> bool {
    let swapped = link.attr("onload").is_some();
    let preloaded = link.attr("as") == Some("style") && swapped;
    preloaded || (is_stylesheet(link) && (!only_for_print(link.attr("media")) || swapped))
}

pub(crate) fn is_stylesheet(link: &ElementRef<'_>) -> bool {
    link.attr("rel").is_some_and(|rel| {
        rel.split_ascii_whitespace()
            .any(|rel| rel.eq_ignore_ascii_case("stylesheet"))
    })
}

pub(crate) fn in_svg(element: &ElementRef<'_>) -> bool {
    element
        .ancestors()
        .filter_map(ElementRef::wrap)
        .any(|parent| parent.value().name() == "svg")
}

pub(crate) fn runs_as_script(script: &ElementRef<'_>) -> bool {
    script.attr("type").is_none_or(|kind| {
        let kind = kind.trim().to_ascii_lowercase();
        kind.is_empty() || kind.ends_with("javascript") || kind.ends_with("ecmascript")
    })
}

pub(crate) fn blocks_parsing(script: &ElementRef<'_>) -> bool {
    runs_as_script(script)
        && script.attr("async").is_none()
        && script.attr("defer").is_none()
        && script.attr("nomodule").is_none()
}

#[cfg(test)]
mod tests {
    use super::{Page, Sheets};
    use crate::audit::discover::Folder;

    #[test]
    fn elements_know_their_source_even_when_the_parser_moves_them() {
        let source = "<p>a<table><img id=moved><tr><td><img id=kept></table>\n<svg><title>x</title><img></svg><noscript><img id=raw></noscript>";
        let page = Page::parse("x.html", source.to_owned());
        let images: Vec<&str> = page
            .named("img")
            .filter_map(|image| page.tags.get(Page::tag_index(&image)?))
            .filter_map(|tag| page.source.get(tag.span.clone()))
            .collect();
        assert_eq!(images, ["<img id=moved>", "<img id=kept>", "<img>"]);
        let drawing = Page::tag_index(&page.named("svg").next().unwrap()).unwrap();
        assert_eq!(
            page.line_of_offset(page.tags[drawing].span.start),
            2,
            "line"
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
        let folder = Folder {
            dir: dir.path().to_path_buf(),
            mount: String::new(),
        };
        let sheets = Sheets::default();
        let page = Page::parse(
            "index.html",
            "<link rel=stylesheet href=/a.css><p>x</p>".to_owned(),
        );
        let styles = sheets.of(&folder, &path, &page);
        assert!(styles.complete, "complete");
        let paragraph = page.named("p").next().unwrap();
        assert_eq!(styles.values(&paragraph, "height"), ["2px"], "import");
        let remote = Page::parse(
            "index.html",
            "<link rel=stylesheet href=https://cdn.example/a.css>".to_owned(),
        );
        assert!(!sheets.of(&folder, &path, &remote).complete, "remote");
    }
}
