use std::collections::{BTreeMap, BTreeSet};

use scraper::ElementRef;
use serde::Serialize;

use super::aria;
use super::edit::Change;
use super::image_size::ImageSize;
use super::markup::Value;
use super::page::{Page, attributes, is_stylesheet};
use super::site::{Site, SitePage};
use super::static_audit::{blocks_parsing, hidden_from_readers, in_svg};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Safe,
    Unsafe,
}

const WIDTHS: [&str; 6] = [
    "width",
    "max-width",
    "min-width",
    "inline-size",
    "max-inline-size",
    "min-inline-size",
];

const HEIGHTS: [&str; 6] = [
    "height",
    "max-height",
    "min-height",
    "block-size",
    "max-block-size",
    "min-block-size",
];

const PLAIN_ROLES: [&str; 12] = [
    "article",
    "banner",
    "button",
    "checkbox",
    "complementary",
    "contentinfo",
    "heading",
    "link",
    "main",
    "navigation",
    "radio",
    "textbox",
];

const VIEWPORT: &str = "width=device-width, initial-scale=1";

pub(crate) const FIXES: [(&str, Kind, &str); 21] = [
    ("doctype", Kind::Safe, "Add a missing <!doctype html>"),
    (
        "charset",
        Kind::Safe,
        "Declare UTF-8 on a page that is UTF-8 and does not say so",
    ),
    (
        "meta-viewport",
        Kind::Safe,
        "Add the viewport meta tag, or the width it lacks",
    ),
    (
        "html-lang",
        Kind::Safe,
        "Set lang on <html> when the project states its language",
    ),
    (
        "image-dimensions",
        Kind::Safe,
        "Set width and height from the image file",
    ),
    (
        "decorative-alt",
        Kind::Safe,
        "Add alt=\"\" to an image that is already marked as decoration",
    ),
    (
        "aria-attribute",
        Kind::Safe,
        "Correct a misspelled ARIA attribute",
    ),
    ("aria-role", Kind::Safe, "Correct a misspelled ARIA role"),
    (
        "redundant-role",
        Kind::Safe,
        "Remove a role the element already has",
    ),
    (
        "duplicate-id",
        Kind::Safe,
        "Remove a repeated id that nothing refers to",
    ),
    (
        "button-type",
        Kind::Safe,
        "Add type=\"button\" to a button outside a form",
    ),
    (
        "noopener",
        Kind::Safe,
        "Add rel=\"noopener\" to a link that opens another site in a new tab",
    ),
    (
        "https-link",
        Kind::Safe,
        "Use https in links to the site's own address",
    ),
    (
        "viewport-zoom",
        Kind::Unsafe,
        "Remove what stops visitors from zooming",
    ),
    (
        "defer-script",
        Kind::Unsafe,
        "Add defer to the scripts that hold up the page",
    ),
    (
        "font-display",
        Kind::Unsafe,
        "Show text in a fallback font while the web font loads",
    ),
    (
        "lazy-image",
        Kind::Unsafe,
        "Load an image late when it starts off screen on a phone and on a desktop",
    ),
    (
        "fetchpriority",
        Kind::Unsafe,
        "Load the largest image of the first screen first",
    ),
    (
        "preconnect",
        Kind::Unsafe,
        "Connect early to the origins Lighthouse names",
    ),
    (
        "preload-font",
        Kind::Unsafe,
        "Preload the font used before the largest paint",
    ),
    (
        "image-size",
        Kind::Unsafe,
        "Shrink or recompress a PNG or JPEG that is far larger than shown",
    ),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) fix: &'static str,
    pub(crate) kind: Kind,
    pub(crate) page: usize,
    pub(crate) about: Option<usize>,
    pub(crate) on: usize,
    pub(crate) changes: Vec<Change>,
    pub(crate) note: String,
    pub(crate) group: bool,
    pub(crate) measured: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Left {
    pub(crate) fix: &'static str,
    pub(crate) page: usize,
    pub(crate) about: Option<usize>,
    pub(crate) reason: String,
}

#[derive(Debug, Default)]
pub(crate) struct Advice {
    pub(crate) steps: Vec<Step>,
    pub(crate) left: Vec<Left>,
}

pub(crate) struct Doctor<'a> {
    pub(crate) site: &'a Site,
    pub(crate) index: usize,
    pub(crate) entry: &'a SitePage,
    pub(crate) measured: bool,
    pub(crate) advice: Advice,
}

fn attr<'a>(element: &ElementRef<'a>, name: &str) -> Option<&'a str> {
    element.value().attr(name)
}

fn blank(value: Option<&str>) -> bool {
    value.is_none_or(|value| value.trim().is_empty())
}

impl<'a> Doctor<'a> {
    pub(crate) fn new(site: &'a Site, index: usize, entry: &'a SitePage, measured: bool) -> Self {
        Self {
            site,
            index,
            entry,
            measured,
            advice: Advice::default(),
        }
    }

    fn kind(fix: &str) -> Kind {
        FIXES
            .iter()
            .find(|(id, _, _)| *id == fix)
            .map_or(Kind::Unsafe, |(_, kind, _)| *kind)
    }

    pub(crate) fn step(
        &mut self,
        fix: &'static str,
        about: &ElementRef<'_>,
        on: &ElementRef<'_>,
        change: Change,
        note: String,
    ) -> Option<&mut Step> {
        let Some(tag) = Page::tag_index(on) else {
            self.leave(
                fix,
                about,
                format!("the page does not write its <{}> tag", on.value().name()),
            );
            return None;
        };
        self.advice.steps.push(Step {
            fix,
            kind: Self::kind(fix),
            page: self.index,
            about: Page::tag_index(about),
            on: tag,
            changes: vec![change],
            note,
            group: false,
            measured: self.measured,
        });
        self.advice.steps.last_mut()
    }

    pub(crate) const fn unsafe_when(step: Option<&mut Step>, risky: bool) {
        if let Some(step) = step
            && risky
        {
            step.kind = Kind::Unsafe;
        }
    }

    pub(crate) fn leave(
        &mut self,
        fix: &'static str,
        about: &ElementRef<'_>,
        reason: impl Into<String>,
    ) {
        self.advice.left.push(Left {
            fix,
            page: self.index,
            about: Page::tag_index(about),
            reason: reason.into(),
        });
    }

    pub(crate) fn examine(&mut self) {
        if self.entry.page.is_document() {
            self.document();
            self.head();
        }
        self.images();
        self.roles();
        self.ids();
        self.buttons();
        self.links();
        self.scripts();
    }

    fn document(&mut self) {
        let page = &self.entry.page;
        let html = page.document.root_element();
        if !has_doctype(&page.source) && page.named("frameset").next().is_none() {
            if Page::tag_index(&html).is_some_and(|tag| tag == 0 && page.leads_to(tag)) {
                _ = self.step(
                    "doctype",
                    &html,
                    &html,
                    Change::Before("<!doctype html>".to_owned()),
                    "add <!doctype html>".to_owned(),
                );
            } else {
                self.leave("doctype", &html, "something comes before <html>");
            }
        }
        if blank(attr(&html, "lang")) {
            self.language(&html);
        }
    }

    fn language(&mut self, html: &ElementRef<'_>) {
        let page = &self.entry.page;
        let stated = attr(html, "xml:lang")
            .filter(|lang| !lang.trim().is_empty())
            .map(|lang| (lang.to_owned(), Kind::Safe))
            .or_else(|| self.site.facts.language_of(page));
        let Some((language, kind)) = stated else {
            self.leave(
                "html-lang",
                html,
                "nothing in the project says which language the page is in",
            );
            return;
        };
        let inline = |text: &str| {
            page.elements()
                .filter_map(|element| attr(&element, "style"))
                .any(|style| style.contains(text))
        };
        let shows = kind == Kind::Unsafe
            || page.named("q").next().is_some()
            || page.styles.mentions("hyphens")
            || inline("hyphens")
            || page.styles.mentions("open-quote")
            || (["az", "el", "lt", "nl", "tr"]
                .iter()
                .any(|cased| language.starts_with(cased))
                && (page.styles.mentions("text-transform") || inline("text-transform")))
            || page.styles.mentions(":lang(")
            || self.entry.selected_by("lang")
            || ["zh", "ja", "ko"]
                .iter()
                .any(|cjk| language.starts_with(cjk));
        let step = self.step(
            "html-lang",
            html,
            html,
            Change::Set("lang", language.clone()),
            format!("set lang=\"{language}\""),
        );
        Self::unsafe_when(step, shows);
    }

    fn head(&mut self) {
        let page = &self.entry.page;
        let html = page.document.root_element();
        let head = page.named("head").next();
        let place = head
            .filter(|head| Page::tag_index(head).is_some())
            .unwrap_or(html);
        let charset = page.named("meta").find(|meta| {
            attr(meta, "charset").is_some()
                || attr(meta, "http-equiv")
                    .is_some_and(|name| name.eq_ignore_ascii_case("content-type"))
        });
        let opens = Page::tag_index(&place).is_none_or(|tag| page.leads_to(tag));
        if charset.is_none() && !page.source.starts_with('\u{feff}') {
            if !opens {
                self.leave("charset", &place, "something comes before <head>");
            } else if self.entry.has_other_encoding() {
                self.leave(
                    "charset",
                    &place,
                    "a script or stylesheet of the page is not valid UTF-8",
                );
            } else if page.source.contains('\u{fffd}') {
                self.leave("charset", &place, "the file is not valid UTF-8");
            } else {
                _ = self.step(
                    "charset",
                    &place,
                    &place,
                    Change::First("<meta charset=\"utf-8\">".to_owned()),
                    "add <meta charset=\"utf-8\">".to_owned(),
                );
            }
        }
        let viewport = page.named("meta").find(|meta| {
            attr(meta, "name").is_some_and(|name| name.eq_ignore_ascii_case("viewport"))
        });
        let Some(meta) = viewport else {
            let tag = format!("<meta name=\"viewport\" content=\"{VIEWPORT}\">");
            let after = charset.filter(|meta| Page::tag_index(meta).is_some());
            if after.is_none() && !opens {
                self.leave("meta-viewport", &place, "something comes before <head>");
                return;
            }
            let change = if after.is_some() {
                Change::After(tag)
            } else {
                Change::First(tag)
            };
            _ = self.step(
                "meta-viewport",
                &place,
                &after.unwrap_or(place),
                change,
                "add the viewport meta tag".to_owned(),
            );
            return;
        };
        let content = attr(&meta, "content").unwrap_or_default();
        let lower = content.to_ascii_lowercase();
        if !lower.contains("width") && !lower.contains("initial-scale") {
            let content = if content.trim().is_empty() {
                VIEWPORT.to_owned()
            } else {
                format!("{VIEWPORT}, {}", content.trim())
            };
            _ = self.step(
                "meta-viewport",
                &meta,
                &meta,
                Change::Set("content", content),
                "give the viewport its width".to_owned(),
            );
            return;
        }
        let kept: Vec<&str> = content
            .split([',', ';'])
            .map(str::trim)
            .filter(|part| !super::static_audit::blocks_zoom(&part.to_ascii_lowercase()))
            .filter(|part| !part.is_empty())
            .collect();
        if super::static_audit::blocks_zoom(&lower) {
            _ = self.step(
                "viewport-zoom",
                &meta,
                &meta,
                Change::Set("content", kept.join(", ")),
                "let visitors zoom".to_owned(),
            );
        }
    }

    fn images(&mut self) {
        for image in self.entry.page.named("img") {
            if in_svg(&image) {
                continue;
            }
            let decoration = matches!(attr(&image, "role"), Some("presentation" | "none"))
                || hidden_from_readers(&image);
            if attr(&image, "alt").is_none() && decoration {
                let watched = self.entry.selected_by("alt");
                let step = self.step(
                    "decorative-alt",
                    &image,
                    &image,
                    Change::Set("alt", String::new()),
                    "add alt=\"\"".to_owned(),
                );
                Self::unsafe_when(step, watched);
            }
            let missing = ["width", "height"]
                .into_iter()
                .filter(|name| blank(attr(&image, name)))
                .count();
            if missing > 0 && !blank(attr(&image, "src")) {
                match self.dimensions(&image) {
                    Ok((width, height, risky)) => {
                        let changes = [("width", width), ("height", height)]
                            .into_iter()
                            .filter(|(name, _)| blank(attr(&image, name)))
                            .map(|(name, value)| Change::Set(name, value.to_string()))
                            .collect();
                        let step = self.step(
                            "image-dimensions",
                            &image,
                            &image,
                            Change::Flag(""),
                            format!("set width=\"{width}\" height=\"{height}\" from the file"),
                        );
                        if let Some(step) = step {
                            step.changes = changes;
                            Self::unsafe_when(Some(step), risky);
                        }
                    }
                    Err(reason) => self.leave("image-dimensions", &image, reason),
                }
            }
        }
    }

    fn dimensions(&self, image: &ElementRef<'_>) -> Result<(u64, u64, bool), String> {
        let styles = &self.entry.page.styles;
        let src = attr(image, "src").unwrap_or_default().trim();
        if src.starts_with("data:") {
            return Err("the image is inside the page".to_owned());
        }
        if loaded_by_script(image) {
            return Err("a script swaps this image for another one".to_owned());
        }
        let natural = self
            .site
            .picture(self.entry, src)
            .ok_or_else(|| "rasp cannot read the size of the image file".to_owned())?;
        if natural.width <= 2 || natural.height <= 2 {
            return Err("the image file is only a placeholder".to_owned());
        }
        if styles.react_to("width") || styles.react_to("height") {
            return Err("the CSS styles images by their width or height attribute".to_owned());
        }
        let set = |properties: &[&str]| {
            properties
                .iter()
                .flat_map(|property| styles.values(image, property))
                .any(|value| !matches!(value.as_str(), "auto" | "none" | "initial" | "unset"))
        };
        if !styles.values(image, "all").is_empty() || !styles.values(image, "zoom").is_empty() {
            return Err("the CSS resets or zooms this image".to_owned());
        }
        let (width_attr, height_attr) = (attr(image, "width"), attr(image, "height"));
        self.odd_box(image)?;
        let widths = set(&WIDTHS);
        let heights = set(&HEIGHTS);
        let width_fixed = styles.always_sets(image, "width");
        let height_fixed = styles.always_sets(image, "height");
        if !width_fixed && blank(width_attr) && heights {
            return Err(
                "the CSS sets its height and not its width, so a width attribute would stretch it"
                    .to_owned(),
            );
        }
        if !height_fixed && blank(height_attr) && widths {
            return Err("the CSS limits its width without height: auto, so a height attribute would stretch it; add height: auto".to_owned());
        }
        if may_stretch(self.entry, image) && !(width_fixed && height_fixed) {
            return Err(
                "it is a flex or grid item, where the attributes can change how it stretches"
                    .to_owned(),
            );
        }
        self.same_shape(image, natural)?;
        let (width, height) = filled(natural, width_attr, height_attr)?;
        let risky = self.entry.scripts_select("width")
            || self.entry.scripts_select("height")
            || self
                .entry
                .scripts
                .iter()
                .any(|script| script.contains("stylesheet") || swaps_source(script, image))
            || styles.unclear(&WIDTHS)
            || styles.unclear(&HEIGHTS)
            || styles.unclear(&["display", "all", "aspect-ratio", "box-sizing"]);
        Ok((width, height, risky))
    }

    fn odd_box(&self, image: &ElementRef<'_>) -> Result<(), String> {
        let styles = &self.entry.page.styles;
        let any = |property: &str, plain: &[&str]| {
            styles
                .values(image, property)
                .iter()
                .any(|value| !plain.contains(&value.as_str()))
        };
        if any("aspect-ratio", &["auto", "initial", "unset"]) {
            return Err("the CSS gives it another shape".to_owned());
        }
        if any("image-orientation", &["from-image", "initial", "unset"]) {
            return Err("the CSS ignores how the photo was turned".to_owned());
        }
        let empty = |value: &String| {
            value
                .split_whitespace()
                .next()
                .is_some_and(|first| matches!(first, "0" | "0px" | "none"))
        };
        let framed = ["padding", "border"]
            .iter()
            .flat_map(|property| styles.values(image, property))
            .any(|value| !empty(&value));
        if framed && any("box-sizing", &["content-box", "initial", "unset"]) {
            return Err("its padding or border counts into its size".to_owned());
        }
        Ok(())
    }

    fn same_shape(&self, image: &ElementRef<'_>, natural: ImageSize) -> Result<(), String> {
        let mut sets: Vec<String> = attr(image, "srcset")
            .map(str::to_owned)
            .into_iter()
            .collect();
        let picture = image
            .parent()
            .and_then(ElementRef::wrap)
            .filter(|parent| parent.value().name() == "picture");
        if let Some(picture) = picture {
            sets.extend(
                picture
                    .child_elements()
                    .filter(|child| child.value().name() == "source")
                    .filter_map(|source| attr(&source, "srcset").map(str::to_owned)),
            );
        }
        if sets.is_empty() {
            return Ok(());
        }
        if !self.entry.page.styles.always_sets(image, "width") {
            return Err("the browser picks its file and size from srcset".to_owned());
        }
        let ratio = f64::from(natural.width) / f64::from(natural.height);
        let same = sets.iter().flat_map(|set| candidates(set)).all(|url| {
            self.site.picture(self.entry, url).is_some_and(|size| {
                let other = f64::from(size.width) / f64::from(size.height);
                (other / ratio - 1.0).abs() < 0.01
            })
        });
        if same {
            Ok(())
        } else {
            Err("the files in srcset have different shapes".to_owned())
        }
    }

    fn roles(&mut self) {
        for element in self.entry.page.elements() {
            for (name, _) in attributes(&element) {
                if !name.starts_with("aria-") || aria::known_attribute(name) {
                    continue;
                }
                match aria::closest_attribute(name) {
                    Some(right) if attr(&element, right).is_none() => {
                        let watched = self.entry.selected_by(name) || self.entry.selected_by(right);
                        let step = self.step(
                            "aria-attribute",
                            &element,
                            &element,
                            Change::Rename(name.to_owned(), right),
                            format!("rename {name} to {right}"),
                        );
                        Self::unsafe_when(step, watched);
                    }
                    _ => self.leave(
                        "aria-attribute",
                        &element,
                        format!("{name} does not exist and no ARIA attribute is close to it"),
                    ),
                }
            }
            let Some(role) = attr(&element, "role").map(str::trim) else {
                continue;
            };
            let watched = self.entry.selected_by("role");
            if role.is_empty() || role.contains(char::is_whitespace) {
                continue;
            }
            if !aria::known_role(role) {
                match aria::closest_role(role) {
                    Some(right) => {
                        let step = self.step(
                            "aria-role",
                            &element,
                            &element,
                            Change::Set("role", right.to_owned()),
                            format!("change role=\"{role}\" to role=\"{right}\""),
                        );
                        Self::unsafe_when(step, watched);
                    }
                    None => self.leave(
                        "aria-role",
                        &element,
                        format!("{role} does not exist and no ARIA role is close to it"),
                    ),
                }
            } else if PLAIN_ROLES.contains(&role) && aria::implied_role(&element) == Some(role) {
                let step = self.step(
                    "redundant-role",
                    &element,
                    &element,
                    Change::Remove("role"),
                    format!(
                        "remove role=\"{role}\", which <{}> already has",
                        element.value().name()
                    ),
                );
                Self::unsafe_when(step, watched);
            }
        }
    }

    fn ids(&mut self) {
        let mut seen: BTreeMap<&str, Vec<ElementRef<'a>>> = BTreeMap::new();
        for element in self.entry.page.elements() {
            if let Some(id) = attr(&element, "id").filter(|id| !id.trim().is_empty()) {
                let same = seen.entry(id).or_default();
                let tag = Page::tag_index(&element);
                if tag.is_none() || same.iter().all(|other| Page::tag_index(other) != tag) {
                    same.push(element);
                }
            }
        }
        seen.retain(|_, elements| elements.len() > 1);
        if seen.is_empty() {
            return;
        }
        let page = &self.entry.page;
        let mut words: BTreeSet<&str> = page
            .elements()
            .flat_map(|element| {
                attributes(&element)
                    .filter(|(name, _)| *name != "id")
                    .flat_map(|(_, value)| words_of(value))
                    .collect::<Vec<_>>()
            })
            .collect();
        words.extend(
            self.site
                .pages
                .iter()
                .flat_map(|other| other.page.named("a"))
                .filter_map(|link| attr(&link, "href")?.split_once('#').map(|(_, id)| id)),
        );
        let read =
            page.styles.react_to("id") || self.entry.scripts.iter().any(|text| says(text, "id"));
        for (id, elements) in seen {
            let odd = id.starts_with(|c: char| c.is_ascii_digit())
                || id.contains(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-')));
            let parts: Vec<&str> = id
                .match_indices(['-', '_'])
                .filter_map(|(at, _)| id.get(..=at))
                .collect();
            let stem = id.trim_end_matches(|c: char| c.is_ascii_digit());
            let used = words.contains(id)
                || page.styles.mentions(&format!("#{id}"))
                || page.styles.mentions(&format!("\"{id}\""))
                || self.entry.scripts.iter().any(|text| {
                    says(text, id)
                        || (stem.len() < id.len() && builds(text, stem))
                        || parts.iter().any(|part| builds(text, part))
                });
            let reason = if used {
                Some(format!("a link, script, style or label refers to #{id}"))
            } else if read || (odd && page.styles.mentions("\\")) {
                Some(format!(
                    "the scripts or styles work with ids, perhaps with #{id}"
                ))
            } else if self.entry.unread_scripts || !page.styles.complete {
                Some(format!(
                    "a script or stylesheet from another site may refer to #{id}"
                ))
            } else {
                None
            };
            for element in elements.iter().skip(1) {
                if let Some(reason) = &reason {
                    self.leave("duplicate-id", element, reason.clone());
                    continue;
                }
                _ = self.step(
                    "duplicate-id",
                    element,
                    element,
                    Change::Remove("id"),
                    format!("remove the repeated id=\"{id}\""),
                );
            }
        }
    }

    fn buttons(&mut self) {
        let watched = self.entry.selected_by("type");
        for button in self.entry.page.named("button") {
            let in_form =
                button
                    .ancestors()
                    .filter_map(ElementRef::wrap)
                    .any(|parent| parent.value().name() == "form")
                    || self.entry.page.tag(&button).is_some_and(|tag| {
                        after_open_form(&self.entry.page.source, tag.span.start)
                    });
            let special = [
                "form",
                "popovertarget",
                "command",
                "commandfor",
                "formaction",
            ]
            .iter()
            .any(|name| attr(&button, name).is_some());
            if attr(&button, "type").is_some() || in_form || special {
                continue;
            }
            let step = self.step(
                "button-type",
                &button,
                &button,
                Change::Set("type", "button".to_owned()),
                "add type=\"button\"".to_owned(),
            );
            Self::unsafe_when(step, watched);
        }
    }

    fn links(&mut self) {
        let origin = self.site.facts.origin.clone();
        let host = origin
            .as_deref()
            .and_then(|origin| origin.strip_prefix("https://"));
        for element in self.entry.page.elements() {
            let name = element.value().name();
            if matches!(name, "a" | "area") {
                self.new_tab(&element, host);
            }
            let Some(host) = host else {
                continue;
            };
            for attribute in ["href", "src", "action"] {
                let Some(url) = attr(&element, attribute) else {
                    continue;
                };
                let rest = url
                    .trim()
                    .strip_prefix("http://")
                    .and_then(|rest| rest.strip_prefix(host));
                if let Some(rest) =
                    rest.filter(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
                {
                    let watched = ["=\"http:", "='http:", "=http:"]
                        .iter()
                        .any(|value| self.entry.page.styles.mentions(value))
                        || self.entry.scripts.iter().any(|text| {
                            super::styles::selects_attribute(text, attribute)
                                && text.contains("http:")
                                || text.contains(&format!("http://{host}"))
                        });
                    let step = self.step(
                        "https-link",
                        &element,
                        &element,
                        Change::Set(attribute, format!("https://{host}{rest}")),
                        format!("use https in {attribute}"),
                    );
                    Self::unsafe_when(
                        step,
                        watched || matches!(name, "script" | "iframe" | "form" | "base"),
                    );
                }
            }
        }
    }

    fn new_tab(&mut self, link: &ElementRef<'_>, own_host: Option<&str>) {
        let opens =
            attr(link, "target").is_some_and(|target| target.eq_ignore_ascii_case("_blank"));
        let href = attr(link, "href").unwrap_or_default().trim();
        let Some(rest) = href
            .strip_prefix("https://")
            .or_else(|| href.strip_prefix("http://"))
            .or_else(|| href.strip_prefix("//"))
        else {
            return;
        };
        let rel = attr(link, "rel").unwrap_or_default().trim();
        let said = rel.split_ascii_whitespace().any(|word| {
            ["noopener", "noreferrer", "opener"]
                .iter()
                .any(|known| word.eq_ignore_ascii_case(known))
        });
        let own = own_host.is_some_and(|host| rest.split(['/', '?', '#']).next() == Some(host));
        if !opens || said || own {
            return;
        }
        let watched = self.entry.selected_by("rel");
        let value = if rel.is_empty() {
            "noopener".to_owned()
        } else {
            format!("{rel} noopener")
        };
        let step = self.step(
            "noopener",
            link,
            link,
            Change::Set("rel", value.clone()),
            format!("set rel=\"{value}\""),
        );
        Self::unsafe_when(step, watched);
    }

    fn scripts(&mut self) {
        let scripts: Vec<ElementRef<'a>> = self.entry.classic_scripts().collect();
        let in_head = |script: &ElementRef<'_>| {
            script
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(|parent| parent.value().name() == "head")
        };
        let blocking =
            |script: &ElementRef<'_>| attr(script, "src").is_some() && blocks_parsing(script);
        let Some(start) = scripts
            .iter()
            .position(|script| blocking(script) && in_head(script))
        else {
            return;
        };
        let rest = scripts.get(start..).unwrap_or_default();
        let late: Vec<&ElementRef<'a>> = rest.iter().filter(|script| blocking(script)).collect();
        let reason = if rest.iter().any(|script| attr(script, "src").is_none()) {
            Some("an inline script after it may need what it sets up")
        } else {
            late.iter().find_map(|script| {
                let text = attr(script, "src")
                    .and_then(|src| self.site.local(self.entry, src))
                    .and_then(|path| std::fs::read(path).ok());
                let Some(text) = text else {
                    return Some("rasp cannot read one of the scripts that would run late");
                };
                let text = String::from_utf8_lossy(&text);
                ["document.write", "currentScript", "document.open"]
                    .iter()
                    .any(|call| text.contains(call))
                    .then_some("one of the scripts writes into the page while it loads")
            })
        };
        if let Some(reason) = reason {
            for script in late.into_iter().filter(|script| in_head(script)) {
                self.leave("defer-script", script, reason);
            }
            return;
        }
        for script in late {
            let step = self.step(
                "defer-script",
                script,
                script,
                Change::Flag("defer"),
                "add defer".to_owned(),
            );
            if let Some(step) = step {
                step.group = true;
            }
        }
    }

    pub(crate) fn add_to_head(
        &mut self,
        fix: &'static str,
        about: &ElementRef<'_>,
        tag: String,
        note: String,
    ) {
        let page = &self.entry.page;
        let first = page.named("head").next().and_then(|head| {
            head.child_elements().find(|child| {
                is_stylesheet(child) || matches!(child.value().name(), "script" | "style")
            })
        });
        let Some(first) = first else {
            let place = page
                .named("head")
                .next()
                .unwrap_or_else(|| page.document.root_element());
            _ = self.step(fix, about, &place, Change::Last(tag), note);
            return;
        };
        _ = self.step(fix, about, &first, Change::Before(tag), note);
    }
}

pub(crate) fn has_doctype(source: &str) -> bool {
    let mut rest = source.trim_start_matches('\u{feff}').trim_start();
    loop {
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after
                .split_once("-->")
                .map_or("", |(_, rest)| rest.trim_start());
        } else if let Some(after) = rest.strip_prefix("<?") {
            rest = after
                .split_once('>')
                .map_or("", |(_, rest)| rest.trim_start());
        } else {
            return rest
                .get(..9)
                .is_some_and(|start| start.eq_ignore_ascii_case("<!doctype"));
        }
    }
}

fn loaded_by_script(image: &ElementRef<'_>) -> bool {
    attributes(image).any(|(name, _)| {
        name.starts_with("data-") && (name.contains("src") || name.contains("lazy"))
    }) || image.value().classes().any(|class| class.contains("lazy"))
}

fn may_stretch(entry: &SitePage, image: &ElementRef<'_>) -> bool {
    for parent in image.ancestors().filter_map(ElementRef::wrap) {
        let displays = entry.page.styles.values(&parent, "display");
        if displays.iter().any(|value| {
            ["flex", "grid", "var("]
                .iter()
                .any(|part| value.contains(part))
        }) {
            return true;
        }
        if !displays.iter().any(|value| value == "contents") {
            return false;
        }
    }
    false
}

fn swaps_source(script: &str, image: &ElementRef<'_>) -> bool {
    let assigns = script.contains("(\"src\"")
        || script.contains("('src'")
        || script.split(".src").skip(1).any(|rest| {
            let rest = rest.trim_start();
            rest.starts_with('=') && !rest.starts_with("==")
        });
    assigns
        && (says(script, "img")
            || script.contains(".images")
            || std::iter::once(*image)
                .chain(image.ancestors().filter_map(ElementRef::wrap))
                .any(|element| {
                    let value = element.value();
                    value
                        .id()
                        .into_iter()
                        .chain(value.classes())
                        .any(|name| says(script, name))
                }))
}

fn after_open_form(source: &str, at: usize) -> bool {
    let before = source.get(..at).unwrap_or_default().to_ascii_lowercase();
    match (before.rfind("<form"), before.rfind("</form")) {
        (Some(open), Some(close)) => open > close,
        (open, _) => open.is_some(),
    }
}

pub(crate) fn candidates(srcset: &str) -> Vec<&str> {
    srcset
        .split(", ")
        .flat_map(|part| part.split(",\n"))
        .filter_map(|part| part.split_whitespace().next())
        .map(|url| url.trim_matches(','))
        .filter(|url| !url.is_empty())
        .collect()
}

fn scaled(length: u32, by: u32, over: u32) -> u64 {
    let (length, by, over) = (u64::from(length), u64::from(by), u64::from(over));
    (length * by + over.div_euclid(2)).div_euclid(over).max(1)
}

fn filled(
    natural: ImageSize,
    width: Option<&str>,
    height: Option<&str>,
) -> Result<(u64, u64), String> {
    let number = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                value.trim_end_matches("px").parse::<u32>().map_err(|_| {
                    format!("its other dimension is `{value}`, not a number of pixels")
                })
            })
            .transpose()
    };
    Ok(match (number(width)?, number(height)?) {
        (Some(width), None) => (
            u64::from(width),
            scaled(width, natural.height, natural.width),
        ),
        (None, Some(height)) => (
            scaled(height, natural.width, natural.height),
            u64::from(height),
        ),
        _ => (u64::from(natural.width), u64::from(natural.height)),
    })
}

fn words_of(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')))
        .filter(|word| !word.is_empty())
}

fn says(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-');
    text.match_indices(word).any(|(at, _)| {
        let before = text.get(..at).and_then(|text| text.chars().next_back());
        let after = text
            .get(at + word.len()..)
            .and_then(|text| text.chars().next());
        !before.is_some_and(part) && !after.is_some_and(part)
    })
}

fn builds(text: &str, stem: &str) -> bool {
    !stem.is_empty()
        && ["\"", "'", "`", "${"]
            .iter()
            .any(|end| text.contains(&format!("{stem}{end}")))
}

pub(crate) fn already(value: Option<&Value>, change: &Change) -> bool {
    match change {
        Change::Set(_, wanted) => value.and_then(Value::text) == Some(wanted.as_str()),
        Change::Flag(_) => value.is_some(),
        Change::Remove(_) | Change::Rename(..) => value.is_none(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{FIXES, ImageSize, Kind, builds, candidates, filled, has_doctype, says};

    #[test]
    fn the_docs_list_every_fix() {
        let docs = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("site/src/pages/docs/audit.astro"),
        )
        .unwrap();
        let flat: String = docs.split_whitespace().collect::<Vec<_>>().join(" ");
        for (id, kind, _) in FIXES {
            let kind = if kind == Kind::Safe { "safe" } else { "unsafe" };
            assert!(
                flat.contains(&format!("<td><code>{id}</code></td> <td>{kind}</td>"))
                    || flat.contains(&format!("<td> <code>{id}</code> </td> <td>{kind}</td>")),
                "{id} is a {kind} fix and the docs do not say so"
            );
        }
        for (rule, _, _) in crate::audit::checks::RULES {
            assert!(
                flat.contains(&format!("<td> <code>{rule}</code> </td>")),
                "the docs do not list {rule}"
            );
        }
    }

    #[test]
    fn a_missing_side_follows_the_shape_of_the_file() {
        let natural = ImageSize {
            width: 300,
            height: 200,
        };
        assert_eq!(filled(natural, None, None), Ok((300, 200)), "both");
        assert_eq!(filled(natural, Some("151"), None), Ok((151, 101)), "width");
        assert_eq!(filled(natural, None, Some("20")), Ok((30, 20)), "height");
        assert!(filled(natural, Some("50%"), None).is_err(), "percent");
    }

    #[test]
    fn doctypes_after_comments_and_declarations() {
        for page in [
            "<!DOCTYPE html>",
            "\u{feff}\n<!-- a --> <!doctype html>",
            "<?xml version=\"1.0\"?><!DOCTYPE html PUBLIC \"x\">",
        ] {
            assert!(has_doctype(page), "{page}");
        }
        assert!(!has_doctype("<html><!-- <!doctype html> -->"), "comment");
    }

    #[test]
    fn ids_in_scripts() {
        assert!(says("find('#menu')", "menu"), "whole word");
        assert!(!says("find('#menus')", "menu"), "part of a word");
        assert!(builds("'tab' + n", "tab"), "built from a prefix");
        assert!(!builds("table", "tab"), "another word");
    }

    #[test]
    fn srcset_files() {
        assert_eq!(
            candidates("a.png 1x, b.png 2x,\n c.png 300w"),
            ["a.png", "b.png", "c.png"]
        );
    }
}
