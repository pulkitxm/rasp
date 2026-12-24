use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex::Regex;
use scraper::ElementRef;
use serde::Serialize;

use super::aria;
use super::assets::names_icons;
use super::edit::{Change, Words};
use super::image_size::ImageSize;
use super::origin::UNNAMED;
use super::page::{Page, attributes, blocks_parsing, has_a_print_sheet, in_svg, is_stylesheet};
use super::phone::needs_more_room;
use super::scripts::{Script, Shape, data_key};
use super::site::{Code, Site, SitePage};
use super::sources::squeeze;
use super::styles::{ALIGNS, Styles, length};
use super::tags::Value;
use crate::audit::lighthouse::Origin;
use crate::audit::static_audit::{blocks_zoom, exempt_from_alt};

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

const LONGEST_ALT: usize = 250;
const LONGEST_TITLE: usize = 200;
const GOOGLE_FONTS: &str = "https://fonts.googleapis.com/css";
const GOOGLE_FILES: &str = "https://fonts.gstatic.com";
pub(crate) const HEADING: &str = "h1";

const VIEWPORT: &str = "width=device-width, initial-scale=1";

const WATCHED: &str = "a style or a script of the page depends on what it changes";
const WIDE: &str =
    "rasp cannot tell that the page fits a phone, which would then show only a part of it";

pub(crate) const FIXES: [(&str, Kind); 16] = [
    ("doctype", Kind::Unsafe),
    ("charset", Kind::Safe),
    ("meta-viewport", Kind::Safe),
    ("html-lang", Kind::Safe),
    ("document-title", Kind::Safe),
    ("meta-description", Kind::Safe),
    ("image-alt", Kind::Safe),
    ("image-dimensions", Kind::Safe),
    ("aria-attribute", Kind::Safe),
    ("aria-role", Kind::Unsafe),
    ("noopener", Kind::Safe),
    ("font-display", Kind::Safe),
    ("preconnect", Kind::Safe),
    ("minify", Kind::Unsafe),
    ("viewport-zoom", Kind::Unsafe),
    ("render-blocking-script", Kind::Unsafe),
];

fn why_unsafe(fix: &str) -> &'static str {
    match fix {
        "doctype" => "it ends quirks mode, which can move things",
        "aria-role" => "it changes what screen readers say",
        "viewport-zoom" => "it lets visitors zoom where the page forbids it",
        "render-blocking-script" => "the scripts run later than before",
        _ => "",
    }
}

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
    pub(crate) why: &'static str,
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
    pub(crate) origins: &'a [Origin],
    pub(crate) advice: Advice,
}

fn attr<'a>(element: &ElementRef<'a>, name: &str) -> Option<&'a str> {
    element.value().attr(name)
}

fn blank(value: Option<&str>) -> bool {
    value.is_none_or(|value| value.trim().is_empty())
}

impl<'a> Doctor<'a> {
    pub(crate) fn new(
        site: &'a Site,
        index: usize,
        entry: &'a SitePage,
        origins: &'a [Origin],
    ) -> Self {
        Self {
            site,
            index,
            entry,
            origins,
            advice: Advice::default(),
        }
    }

    fn kind(fix: &str) -> Kind {
        FIXES
            .iter()
            .find(|(id, _)| *id == fix)
            .map_or(Kind::Unsafe, |(_, kind)| *kind)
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
            measured: false,
            why: why_unsafe(fix),
        });
        self.advice.steps.last_mut()
    }

    pub(crate) const fn unsafe_when(step: Option<&mut Step>, risky: bool, why: &'static str) {
        if let Some(step) = step
            && risky
        {
            step.kind = Kind::Unsafe;
            step.why = why;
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
            self.words();
        }
        self.images();
        self.roles();
        self.links();
        self.scripts();
        self.fonts();
        self.origins();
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
        let home = self.site.home(self.index);
        if self.site.is_built(self.index)
            && home.is_some_and(|home| home.facts.has_translations(&home.folder.dir))
        {
            self.leave(
                "html-lang",
                html,
                "the project has more than one language, and its layout has to say which one a page is in",
            );
            return;
        }
        let stated = home.map_or(Err(UNNAMED), |home| home.facts.language_of(page));
        let (language, kind) = match stated {
            Ok(stated) => stated,
            Err(reason) => {
                self.leave("html-lang", html, reason);
                return;
            }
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
        Self::unsafe_when(
            step,
            shows,
            "a style or a script of the page depends on the language, the language changes quotes or fonts, or only other pages say which one it is",
        );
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
            } else if page.source.contains('\u{1b}') {
                self.leave("charset", &place, "the file may be in another encoding");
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
            let narrow = self.fits_a_phone();
            let step = self.step(
                "meta-viewport",
                &place,
                &after.unwrap_or(place),
                change,
                "add the viewport meta tag".to_owned(),
            );
            Self::unsafe_when(step, !narrow, WIDE);
            return;
        };
        let content = attr(&meta, "content").unwrap_or_default();
        let lower = content.to_ascii_lowercase();
        if !lower.contains("width") {
            let scale = lower.split([',', ';']).find_map(|part| {
                let (name, value) = part.split_once('=')?;
                (name.trim() == "initial-scale").then(|| value.trim().parse::<f64>().ok())
            });
            let narrow = self.fits_a_phone();
            let given = content.trim().trim_end_matches([',', ';', ' ']);
            let content = match scale {
                None if given.is_empty() => VIEWPORT.to_owned(),
                None => format!("{VIEWPORT}, {given}"),
                Some(Some(scale)) if (scale - 1.0).abs() < f64::EPSILON => {
                    format!("width=device-width, {given}")
                }
                Some(_) => {
                    self.leave(
                        "meta-viewport",
                        &meta,
                        "its initial-scale already sets the width",
                    );
                    return;
                }
            };
            let step = self.step(
                "meta-viewport",
                &meta,
                &meta,
                Change::Set("content", content),
                "give the viewport its width".to_owned(),
            );
            Self::unsafe_when(step, !narrow, WIDE);
        }
        let kept: Vec<&str> = content
            .split([',', ';'])
            .map(str::trim)
            .filter(|part| !blocks_zoom(&part.to_ascii_lowercase()))
            .filter(|part| !part.is_empty())
            .collect();
        if blocks_zoom(&lower) {
            _ = self.step(
                "viewport-zoom",
                &meta,
                &meta,
                Change::Set(
                    "content",
                    if kept.is_empty() {
                        "user-scalable=yes".to_owned()
                    } else {
                        kept.join(", ")
                    },
                ),
                "let visitors zoom".to_owned(),
            );
        }
    }

    fn fits_a_phone(&self) -> bool {
        const PHONE: f64 = 360.0;
        let styles = &self.entry.page.styles;
        let fluid = styles.are_fluid();
        if !fluid && !styles.are_none() {
            return false;
        }
        let pixels = |value: &str| {
            let value = value.split('!').next().unwrap_or_default().trim();
            value
                .parse::<f64>()
                .ok()
                .or_else(|| length(value))
                .is_some_and(|width| width > PHONE)
        };
        !self.entry.page.elements().any(|element| {
            let image = element.value().name() == "img";
            let says = |names: &[&str], wide: &dyn Fn(&str) -> bool| {
                names.iter().any(|property| {
                    styles
                        .on_a_phone(&element, property)
                        .iter()
                        .any(|value| wide(value))
                })
            };
            let limits = ["max-width", "max-inline-size"];
            let limited = says(&limits, &|value| !may_be_wide(value, PHONE))
                && !says(&limits, &|value| {
                    value == "none" || may_be_wide(value, PHONE)
                });
            let wide = |value: &str| may_be_wide(value, PHONE);
            let tracks = |value: &str| tracks(value).is_none_or(|width| width > PHONE);
            let inline = says(&["min-width", "min-inline-size"], &wide)
                || says(&["grid-template-columns", "grid-template"], &tracks)
                || (!limited && says(&["width", "inline-size", "flex", "flex-basis"], &wide));
            let video = element.value().name() == "video";
            let widths = styles.on_a_phone(&element, "width");
            let sized = !widths.is_empty()
                && widths
                    .iter()
                    .all(|value| length(value).is_some() || value.ends_with('%'));
            let natural = || {
                blank(attr(&element, "width")) && video
                    || image
                        && blank(attr(&element, "width"))
                        && attr(&element, "src")
                            .and_then(|src| self.site.picture(self.entry, src))
                            .is_some_and(|size| f64::from(size.width) > PHONE)
            };
            inline
                || (!limited && !sized && attr(&element, "width").is_some_and(pixels))
                || (!limited && !sized && natural())
                || (!limited && needs_more_room(styles, &element))
        })
    }

    fn images(&mut self) {
        for image in self.entry.page.named("img") {
            if in_svg(&image) {
                continue;
            }
            if attr(&image, "alt").is_none() && !exempt_from_alt(&image) {
                self.alternative(&image);
            }
            let missing = ["width", "height"]
                .into_iter()
                .filter(|name| blank(attr(&image, name)))
                .count();
            if missing > 0 && blank(attr(&image, "src")) {
                self.leave("image-dimensions", &image, "the image names no file in src");
            } else if missing > 0 {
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
                            Self::unsafe_when(
                                Some(step),
                                risky.is_some(),
                                risky.unwrap_or_default(),
                            );
                        }
                    }
                    Err(reason) => self.leave("image-dimensions", &image, reason),
                }
            }
        }
    }

    fn alternative(&mut self, image: &ElementRef<'a>) {
        let watched = self.entry.selected_by("alt");
        let title = attr(image, "title").filter(|title| {
            !title.trim().is_empty() && !is_placeholder(title) && !names_no_picture(title)
        });
        let (change, note) = if let Some(title) = title {
            (
                Change::Copy("title", "alt", title.to_owned()),
                "copy its title into alt".to_owned(),
            )
        } else {
            match caption(self.entry, image) {
                Ok(caption) => (
                    Change::Caption(caption),
                    "copy its caption into alt".to_owned(),
                ),
                Err(reason) => {
                    self.leave("image-alt", image, reason);
                    return;
                }
            }
        };
        let step = self.step("image-alt", image, image, change, note);
        Self::unsafe_when(step, watched, WATCHED);
    }

    fn dimensions(
        &self,
        image: &ElementRef<'_>,
    ) -> Result<(u64, u64, Option<&'static str>), String> {
        let styles = &self.entry.page.styles;
        let src = attr(image, "src").unwrap_or_default().trim();
        if src.starts_with("data:") {
            return Err("the image is inside the page".to_owned());
        }
        if loaded_by_script(image) {
            return Err("a script swaps this image for another one".to_owned());
        }
        let natural = self.site.picture(self.entry, src).ok_or_else(|| {
            if self.site.is_missing(self.entry, src) {
                "its image file is not in the folder"
            } else {
                "rasp cannot read the size of the image file"
            }
            .to_owned()
        })?;
        if natural.width <= 2 || natural.height <= 2 {
            return Err("the image file is only a placeholder".to_owned());
        }
        if self.entry.recall("styled by size", || {
            styles.react_to("width") || styles.react_to("height")
        }) {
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
        let touched = |properties: [&str; 2]| {
            properties
                .iter()
                .any(|property| !styles.values(image, property).is_empty())
        };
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
        let asleep = (!blank(width_attr) && touched(["width", "inline-size"]) && !height_fixed)
            || (!blank(height_attr) && touched(["height", "block-size"]) && !width_fixed);
        if asleep {
            return Err(
                "the CSS overrules the dimension it already has, so the other one would change its size"
                    .to_owned(),
            );
        }
        let follows =
            height_fixed && !heights && !set(&["min-width", "min-inline-size", "inline-size"]);
        if !(width_fixed && height_fixed) && may_stretch(self.entry, image, follows) {
            return Err(
                "it is a flex or grid item, where the attributes can change how it stretches"
                    .to_owned(),
            );
        }
        self.same_shape(image, natural)?;
        let (width, height) = filled(natural, width_attr, height_attr)?;
        let entry = self.entry;
        let risky = if is_resized(entry) {
            Some("a script of the page sets sizes or adds styles")
        } else if swaps_source(entry, image) {
            Some("a script of the page may show another image in its place")
        } else if entry.code == Code::Unseen {
            Some("the page loads a script or text that rasp cannot read")
        } else if entry.may_be_sized(image)
            || (width_fixed && entry.may_lose(image, "width"))
            || (height_fixed && entry.may_lose(image, "height"))
        {
            Some("a style that a script of the page may switch sizes the image")
        } else if entry.recall("rearranges", || {
            entry.scripts.iter().any(|script| rearranges(script))
        }) && styles.sizes_by_place(image, true)
        {
            Some(
                "the CSS sizes it by what stands next to it, and a script of the page may change that",
            )
        } else if is_moved(entry, image) && styles.sizes_by_place(image, false) {
            Some(
                "a script of the page may move it to a place where the CSS sizes it in another way",
            )
        } else if entry.code != Code::Nothing
            && !(width_fixed && height_fixed)
            && is_an_item(entry, image)
        {
            Some(
                "a script of the page may lay it out in a flex or grid box, or align it in another way",
            )
        } else if entry.code != Code::Nothing
            && !(width_fixed && height_fixed)
            && names_vertical(entry)
        {
            Some("a script of the page may turn the text around it")
        } else if styles.animates_size(image) {
            Some("an animation sizes the image")
        } else if is_unclear(styles) {
            Some("rasp cannot read every style that may size the image")
        } else {
            None
        };
        Ok((width, height, risky))
    }

    fn odd_box(&self, image: &ElementRef<'_>) -> Result<(), String> {
        let styles = &self.entry.page.styles;
        let entry = self.entry;
        let any = |property: &str, plain: &[&str]| {
            styles
                .values(image, property)
                .iter()
                .any(|value| !plain.contains(&value.as_str()))
        };
        if any("writing-mode", &["horizontal-tb"]) || is_turned(entry, image) {
            return Err("the text around it is vertical".to_owned());
        }
        if any("container-type", &["normal"])
            || any("container", &["none"])
            || any("content-visibility", &["visible"])
        {
            return Err("the CSS hides its size".to_owned());
        }
        let floats = any("position", &["relative", "static", "sticky"])
            && ["align-self", "justify-self", "place-self"]
                .iter()
                .any(|property| any(property, &["auto", "center", "end", "start"]));
        let stretches = |element: &ElementRef<'_>, properties: [&str; 2]| {
            properties
                .iter()
                .flat_map(|property| styles.values(element, property))
                .any(|value| value.contains("stretch") || value.contains("var("))
        };
        let around = image.ancestors().find_map(ElementRef::wrap);
        if floats
            || stretches(image, ["justify-self", "place-self"])
            || around.is_some_and(|parent| stretches(&parent, ["justify-items", "place-items"]))
        {
            return Err("the CSS stretches it over the box around it".to_owned());
        }
        if any("content", &["normal", "none", "initial", "unset"]) {
            return Err("the CSS shows another picture in its place".to_owned());
        }
        if any("aspect-ratio", &["auto", "initial", "unset"]) {
            return Err("the CSS gives it another shape".to_owned());
        }
        if any("image-orientation", &["from-image", "initial", "unset"]) {
            return Err("the CSS ignores how the photo was turned".to_owned());
        }
        if any("object-view-box", &["none", "initial", "unset"])
            || any(
                "contain",
                &[
                    "none", "layout", "paint", "style", "content", "initial", "unset",
                ],
            )
        {
            return Err("the CSS hides its size".to_owned());
        }
        let empty = |value: &String| {
            value
                .split_whitespace()
                .next()
                .is_some_and(|first| matches!(first, "0" | "0px" | "none"))
        };
        let bordered = styles
            .values(image, "border-style")
            .iter()
            .any(|value| value != "none")
            && !styles.always_sets(image, "border");
        let framed = ["padding", "border"]
            .iter()
            .flat_map(|property| styles.values(image, property))
            .any(|value| !empty(&value))
            || bordered
            || !matches!(attr(image, "border").map(str::trim), None | Some("" | "0"));
        let fixed = styles.always_sets(image, "width") && styles.always_sets(image, "height");
        if framed && !fixed && any("box-sizing", &["content-box", "initial", "unset"]) {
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
                        let watched = self.entry.selected_by(name)
                            || self.entry.selected_by(right)
                            || self.entry.names_in_scripts(name);
                        let step = self.step(
                            "aria-attribute",
                            &element,
                            &element,
                            Change::Rename(name.to_owned(), right),
                            format!("rename {name} to {right}"),
                        );
                        Self::unsafe_when(step, watched, WATCHED);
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
            if !aria::known_role(&role.to_ascii_lowercase()) {
                match aria::closest_role(role) {
                    Some(right) => {
                        let step = self.step(
                            "aria-role",
                            &element,
                            &element,
                            Change::Set("role", right.to_owned()),
                            format!("change role=\"{role}\" to role=\"{right}\""),
                        );
                        Self::unsafe_when(step, watched, WATCHED);
                    }
                    None => self.leave(
                        "aria-role",
                        &element,
                        format!("{role} does not exist and no ARIA role is close to it"),
                    ),
                }
            }
        }
    }

    fn links(&mut self) {
        let origin = self
            .site
            .home(self.index)
            .and_then(|home| home.facts.origin.clone());
        let host = origin
            .as_deref()
            .and_then(|origin| origin.strip_prefix("https://"));
        for element in self.entry.page.elements() {
            if matches!(element.value().name(), "a" | "area") {
                self.new_tab(&element, host);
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
        Self::unsafe_when(step, watched, WATCHED);
    }

    fn words(&mut self) {
        let page = &self.entry.page;
        let html = page.document.root_element();
        let head = page.named("head").next().unwrap_or(html);
        let title = page.named("title").find(|title| !in_svg(title));
        match title.map(|title| blank(Some(&title.text().collect::<String>()))) {
            Some(false) => {}
            Some(true) => self.leave("document-title", &head, "its <title> is empty"),
            None => {
                let mut headings = page.named("h1");
                let heading = headings
                    .next()
                    .filter(|_| headings.next().is_none())
                    .map(|heading| seen_text(self.entry, &heading));
                let heading = match heading {
                    Some(Ok(text))
                        if self.site.is_heading_elsewhere(&text)
                            && said(page, &["og:title", "twitter:title"]).is_none() =>
                    {
                        self.leave(
                            "document-title",
                            &head,
                            "its <h1> is also on other pages, so it does not name this one",
                        );
                        self.description(&head);
                        return;
                    }
                    Some(Ok(text)) => {
                        Some(text).filter(|text| text.chars().count() <= LONGEST_TITLE)
                    }
                    Some(Err(reason)) if said(page, &["og:title", "twitter:title"]).is_none() => {
                        self.leave("document-title", &head, reason);
                        self.description(&head);
                        return;
                    }
                    _ => None,
                };
                let (from, text) = said(page, &["og:title", "twitter:title"])
                    .or_else(|| Some((HEADING, heading?)))
                    .unzip();
                self.say(&head, true, from, text);
            }
        }
        self.description(&head);
    }

    fn description(&mut self, head: &ElementRef<'_>) {
        let page = &self.entry.page;
        let description = page.named("meta").find(|meta| {
            attr(meta, "name").is_some_and(|name| name.eq_ignore_ascii_case("description"))
        });
        match description.map(|meta| blank(attr(&meta, "content"))) {
            Some(false) => {}
            Some(true) => self.leave("meta-description", head, "its description is empty"),
            None => {
                let (from, text) = said(page, &["og:description", "twitter:description"]).unzip();
                self.say(head, false, from, text);
            }
        }
    }

    fn say(
        &mut self,
        head: &ElementRef<'_>,
        title: bool,
        from: Option<&'static str>,
        text: Option<String>,
    ) {
        let (rule, tag) = if title {
            ("document-title", "<title>")
        } else {
            ("meta-description", "<meta name=\"description\">")
        };
        let note = from.map_or_else(
            || format!("add {tag} from the layout"),
            |from| {
                format!(
                    "add {tag} from {}",
                    if from == HEADING { "the <h1>" } else { from }
                )
            },
        );
        _ = self.step(
            rule,
            head,
            head,
            Change::Head(Words {
                title,
                from,
                text: text.unwrap_or_default(),
            }),
            note,
        );
    }

    fn fonts(&mut self) {
        let page = &self.entry.page;
        for link in page.named("link") {
            let Some(href) = attr(&link, "href").map(str::trim) else {
                continue;
            };
            if !href.starts_with(GOOGLE_FONTS) || href.contains("display=") || href.contains('#') {
                continue;
            }
            if attr(&link, "integrity").is_some() {
                self.leave("font-display", &link, PINNED);
                continue;
            }
            let families = percent_encoding::percent_decode_str(href).decode_utf8_lossy();
            if names_icons(&families) {
                self.leave(
                    "font-display",
                    &link,
                    "an icon font would show its names while it loads",
                );
                continue;
            }
            let more = if href.contains('?') {
                "&display=swap"
            } else {
                "?display=swap"
            };
            _ = self.step(
                "font-display",
                &link,
                &link,
                Change::Extend("href", more.to_owned()),
                "ask Google Fonts for display=swap".to_owned(),
            );
        }
    }

    fn origins(&mut self) {
        const MOST: usize = 4;
        let page = &self.entry.page;
        let connected = |origin: &str| {
            page.named("link").any(|link| {
                attr(&link, "rel").is_some_and(|rel| {
                    rel.split_ascii_whitespace()
                        .any(|rel| rel.eq_ignore_ascii_case("preconnect"))
                }) && attr(&link, "href").is_some_and(|href| {
                    let href = href.trim().trim_end_matches('/');
                    let href = href
                        .strip_prefix("//")
                        .map_or_else(|| href.to_owned(), |rest| format!("https://{rest}"));
                    href.eq_ignore_ascii_case(origin)
                })
            })
        };
        let google = page
            .named("link")
            .find(|link| {
                is_stylesheet(link)
                    && attr(link, "href").is_some_and(|href| href.trim().starts_with(GOOGLE_FONTS))
            })
            .filter(|_| !connected(GOOGLE_FILES));
        if let Some(link) = google {
            _ = self.step(
                "preconnect",
                &link,
                &link,
                Change::Before(format!(
                    "<link rel=\"preconnect\" href=\"{GOOGLE_FILES}\" crossorigin>"
                )),
                format!("connect early to {GOOGLE_FILES}"),
            );
        }
        let mut room = MOST.saturating_sub(
            page.named("link")
                .filter(|link| attr(link, "rel") == Some("preconnect"))
                .count()
                + usize::from(google.is_some()),
        );
        let html = page.document.root_element();
        for origin in self.origins {
            let url = origin.url.as_str();
            if !url.starts_with("https://")
                || url.contains(['"', '<', '>', '{', '}'])
                || connected(url)
                || (google.is_some() && url == GOOGLE_FILES)
            {
                continue;
            }
            if room == 0 {
                self.leave(
                    "preconnect",
                    &html,
                    format!(
                        "the page already connects early to {MOST} sites, so {url} is left out"
                    ),
                );
                continue;
            }
            room -= 1;
            let cross = if origin.crossorigin {
                " crossorigin"
            } else {
                ""
            };
            self.add_to_head(
                "preconnect",
                &html,
                format!("<link rel=\"preconnect\" href=\"{url}\"{cross}>"),
                format!("connect early to {url}, which Lighthouse names"),
            );
        }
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
                self.leave("render-blocking-script", script, reason);
            }
            return;
        }
        for script in late {
            let step = self.step(
                "render-blocking-script",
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

    fn add_to_head(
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
            if let Some(step) = self.step(fix, about, &place, Change::Last(tag), note) {
                step.measured = true;
            }
            return;
        };
        if let Some(step) = self.step(fix, about, &first, Change::Before(tag), note) {
            step.measured = true;
        }
    }
}

fn said(page: &Page, names: &[&'static str]) -> Option<(&'static str, String)> {
    names.iter().find_map(|wanted| {
        let meta = page.named("meta").find(|meta| {
            ["property", "name"]
                .iter()
                .any(|key| attr(meta, key).is_some_and(|name| name.eq_ignore_ascii_case(wanted)))
        })?;
        let text = squeeze(attr(&meta, "content")?);
        (!text.is_empty() && !is_placeholder(&text)).then_some((*wanted, text))
    })
}

pub(crate) const PINNED: &str =
    "the page pins it by its hash, so the browser would refuse the changed file";

fn names_no_picture(text: &str) -> bool {
    static CREDIT: OnceLock<Option<Regex>> = OnceLock::new();
    CREDIT
        .get_or_init(|| {
            Regex::new(concat!(
                r"(?i)^\W*(?:photo(?:graph)?s?|pictures?|images?|fotos?|bild(?:er)?|credits?",
                r"|source|quelle|copyright)\s*(?:[:\u{a9}(]|by\b|credit|courtesy|von\b|$)",
                r"|^\W*[\w .()-]*\.(?:avif|bmp|gif|hei[cf]|jpe?g|png|svg|tiff?|webp)\W*$",
                r"|^\W*(?:dji|dsc[fn]?|img|mvi|p|pic|pxl|screenshot|wp)[ _-]?\d[\w -]*$",
                r"|\u{a9}|\(c\)|\bcourtesy of\b|\b(?:unsplash|pexels|getty|shutterstock|istock)\b",
                r"|\b(?:reuters|afp|ap photo|wikimedia|flickr|adobe stock|alamy|dpa)\b|\bcc[ -]?(?:by|0)\b",
                r"|\b(?:chart|drawing|graphics?|illustrations?|images?|maps?|photos?|photographs?|pictures?) (?:by|via)\b",
                r"|^\W*(?:by|via)\b|^\W*(?:data|sources?|artist|author|photographer|licen[cs]e|created|made)\s*(?::|by\b)",
                r"|^\W*(?:download|edit|enlarge|expand|scroll|swipe|zoom|share|submit|delete|remove|subscribe|sign (?:in|up)|log ?in)\b",
                r"|^\W*(?:view|see) (?:larger?|full|all|the (?:full|large|original)|original|details?|in|on|image|photo|gallery)\b",
                r"|^\W*(?:watch|play|visit|go to|get|buy|order|try|start|save|copy|print|join|follow) (?:the|this|a|an|our|now|it|on|video|here|to|us|your)\b",
                r"|^\W*(?:play|back|save|copy|print|menu|search|watch|start|stop|more|details|info|help)\W*$",
                r"|^\W*(?:figure|fig|abb(?:ildung)?|image|img|table|tab|plate|no)?\W*[\dIVXivx]*[a-z]?\W*$",
                r"|^\W*(?:(?:learn|read|see|show|view) more|close|home|next|open|previous)\W*$|\bopens? in (?:a )?new\b",
                r"|^\W*(?:click|tap|press|klick)|\b(?:to enlarge|to zoom|full size|vergr\u{f6}\u{df}ern)\b",
            ))
            .ok()
        })
        .as_ref()
        .is_none_or(|credit| credit.is_match(text))
}

fn may_be_wide(value: &str, limit: f64) -> bool {
    let value = value.split('!').next().unwrap_or_default().trim();
    if value.starts_with("fit-content") {
        return false;
    }
    if let Some(given) = value
        .strip_prefix("min(")
        .or_else(|| value.strip_prefix("clamp("))
        .and_then(|given| given.strip_suffix(')'))
        && !given.contains('(')
    {
        let mut given = given.split(',');
        return if value.starts_with("clamp(") {
            given.next().is_some_and(|least| may_be_wide(least, limit))
        } else {
            given.all(|width| may_be_wide(width, limit))
        };
    }
    value.contains("var(")
        || value
            .split(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '%')))
            .filter_map(length)
            .any(|width| width > limit)
}

fn tracks(value: &str) -> Option<f64> {
    static SMALLEST: OnceLock<Option<Regex>> = OnceLock::new();
    static REPEAT: OnceLock<Option<Regex>> = OnceLock::new();
    if value.contains("var(") {
        return None;
    }
    let columns = value.rsplit('/').next().unwrap_or(value);
    let sum = |text: &str| {
        text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '%')))
            .filter_map(length)
            .sum::<f64>()
    };
    let small = SMALLEST
        .get_or_init(|| Regex::new(r"minmax\(([^,()]*),[^()]*(?:\([^()]*\))?[^()]*\)").ok())
        .as_ref()?
        .replace_all(columns, "$1");
    let repeat = REPEAT
        .get_or_init(|| Regex::new(r"repeat\(\s*([\w-]+)\s*,([^()]*(?:\([^()]*\))?[^()]*)\)").ok())
        .as_ref()?;
    let repeated: f64 = repeat
        .captures_iter(&small)
        .map(|found| {
            let times = found.get(1).and_then(|times| times.as_str().parse().ok());
            times.unwrap_or(1.0) * found.get(2).map_or(0.0, |tracks| sum(tracks.as_str()))
        })
        .sum();
    Some(repeated + sum(&repeat.replace_all(&small, "")))
}

fn covers_the_page(element: &ElementRef<'_>) -> bool {
    const LAYERS: [&str; 9] = [
        "consent",
        "cookie",
        "dialog",
        "gdpr",
        "modal",
        "newsletter",
        "overlay",
        "popup",
        "toast",
    ];
    let value = element.value();
    value.name() == "dialog"
        || attr(element, "aria-modal").is_some()
        || attr(element, "role").is_some_and(|role| role.contains("dialog"))
        || value.id().into_iter().chain(value.classes()).any(|name| {
            let name = name.to_ascii_lowercase();
            LAYERS.iter().any(|layer| name.contains(layer))
        })
}

fn fills_text(script: &str) -> bool {
    [
        "textContent",
        "innerText",
        "innerHTML",
        "outerHTML",
        "nodeValue",
        "insertAdjacent",
        "replaceChildren",
        "replaceWith",
        ".append",
        ".data",
        ".text(",
        ".html(",
    ]
    .iter()
    .any(|way| script.contains(way))
}

fn is_left_out(element: &ElementRef<'_>) -> bool {
    attr(element, "hidden").is_some()
        || attr(element, "aria-hidden").is_some_and(|hidden| hidden.trim() == "true")
        || attr(element, "style").is_some_and(|style| {
            style
                .to_ascii_lowercase()
                .replace(' ', "")
                .contains("display:none")
        })
}

fn seen_text(entry: &SitePage, element: &ElementRef<'_>) -> Result<String, String> {
    let styles = &entry.page.styles;
    let hides = |element: &ElementRef<'_>| {
        attr(element, "hidden").is_some()
            || styles
                .values(element, "display")
                .iter()
                .any(|value| value == "none")
            || styles
                .values(element, "visibility")
                .iter()
                .any(|value| value == "hidden")
    };
    let above = || {
        std::iter::once(*element)
            .chain(element.ancestors().filter_map(ElementRef::wrap))
            .filter(|element| !matches!(element.value().name(), "html" | "body"))
    };
    if above().any(|element| hides(&element) || covers_the_page(&element)) {
        return Err("the text that could say it is not always on the page".to_owned());
    }
    let within: Vec<ElementRef<'_>> = element
        .descendants()
        .skip(1)
        .filter_map(ElementRef::wrap)
        .collect();
    let left_out = |part: &ElementRef<'_>| {
        std::iter::once(*part)
            .chain(part.ancestors().filter_map(ElementRef::wrap))
            .take_while(|above| above.id() != element.id())
            .any(|part| is_left_out(&part))
    };
    if within.iter().any(|part| hides(part) && !left_out(part)) {
        return Err("a part of the text that could say it is hidden".to_owned());
    }
    if within
        .iter()
        .any(|part| matches!(part.value().name(), "del" | "s" | "strike"))
    {
        return Err("a part of the text that could say it is struck out".to_owned());
    }
    if within.iter().any(|part| attr(part, "lang").is_some()) {
        return Err("the text that could say it is in more than one language".to_owned());
    }
    if within
        .iter()
        .any(|part| part.value().name() == "img" && !blank(attr(part, "alt")))
    {
        return Err("a part of the text that could say it is an image".to_owned());
    }
    let value = element.value();
    let marks: BTreeSet<&str> = within
        .iter()
        .map(ElementRef::value)
        .chain([value])
        .flat_map(|value| value.id().into_iter().chain(value.classes()))
        .collect();
    let tags: BTreeSet<&str> = within
        .iter()
        .chain([element])
        .map(|part| part.value().name())
        .collect();
    let data: BTreeSet<String> = within
        .iter()
        .chain([element])
        .flat_map(|part| part.value().attrs())
        .filter(|(name, _)| name.starts_with("data-"))
        .flat_map(|(name, _)| [name.to_owned(), data_key(name.trim_start_matches("data-"))])
        .collect();
    let around: BTreeSet<&str> = above()
        .flat_map(|element| {
            let value = element.value();
            value
                .id()
                .into_iter()
                .chain(value.classes())
                .collect::<Vec<_>>()
        })
        .collect();
    let named = |script: &str| {
        const GOES_ON: [&str; 6] = [
            "firstElementChild",
            "lastElementChild",
            "firstChild",
            "children",
            "childNodes",
            ".find(",
        ];
        let from_above = GOES_ON.iter().any(|way| script.contains(way))
            && around.iter().any(|name| says(script, name));
        let selected = ["querySelector", "$(", "getElementsByTagName", "closest"]
            .iter()
            .any(|way| script.contains(way));
        (selected && tags.iter().any(|tag| says(script, tag)))
            || from_above
            || data.iter().any(|name| says(script, name))
            || marks.iter().any(|name| says(script, name))
    };
    if entry
        .scripts
        .iter()
        .any(|script| fills_text(script) && named(script))
    {
        return Err("a script writes the text that could say it".to_owned());
    }
    Some(spoken(element))
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "nothing on the page says it".to_owned())
}

fn is_placeholder(text: &str) -> bool {
    let plain = text
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase();
    if plain.starts_with("lorem ipsum") {
        return true;
    }
    if [
        "loading",
        "please wait",
        "redirecting",
        "untitled",
        "untitled document",
        "document",
        "page title",
        "title",
    ]
    .contains(&plain.as_str())
    {
        return true;
    }
    ["{{", "{%", "{#", "<%", "<?", "${", "[["]
        .iter()
        .any(|mark| text.contains(mark))
}

fn is_filled_later(element: &ElementRef<'_>) -> bool {
    const BINDINGS: [&str; 9] = [
        "data-bind",
        "data-i18n",
        "data-text",
        "ng-bind",
        "th:text",
        "v-html",
        "v-text",
        "x-html",
        "x-text",
    ];
    BINDINGS.iter().any(|name| attr(element, name).is_some())
}

pub(super) fn spoken(element: &ElementRef<'_>) -> String {
    const UNSAID: [&str; 12] = [
        "button", "input", "noscript", "option", "rp", "rt", "script", "select", "style", "svg",
        "template", "textarea",
    ];
    const WITHIN_A_WORD: [&str; 31] = [
        "a", "abbr", "acronym", "b", "bdi", "bdo", "cite", "code", "data", "del", "dfn", "em",
        "font", "i", "ins", "kbd", "mark", "q", "rb", "rp", "rt", "ruby", "s", "small", "span",
        "strong", "sub", "sup", "time", "u", "wbr",
    ];
    let permalink = |element: &ElementRef<'_>| {
        element.value().name() == "a"
            && attr(element, "href").is_some_and(|href| href.starts_with('#'))
            && {
                let text = element.text().collect::<String>();
                let text = text.trim();
                (text.starts_with('[') && text.ends_with(']'))
                    || !text.contains(|c: char| c.is_alphanumeric())
            }
    };
    let unsaid = |element: &ElementRef<'_>| {
        UNSAID.contains(&element.value().name()) || is_left_out(element) || permalink(element)
    };
    let mut text = String::new();
    let mut left = vec![(**element, true)];
    while let Some((node, opens)) = left.pop() {
        if let Some(words) = node.value().as_text() {
            text.push_str(words);
        }
        let Some(inside) = ElementRef::wrap(node) else {
            continue;
        };
        if !WITHIN_A_WORD.contains(&inside.value().name()) {
            text.push(' ');
        }
        if is_filled_later(&inside) {
            return String::new();
        }
        if opens && !unsaid(&inside) {
            left.push((node, false));
            left.extend(node.children().rev().map(|child| (child, true)));
        }
    }
    Some(squeeze(&text))
        .filter(|text| !is_placeholder(text))
        .unwrap_or_default()
}

fn resizes(script: &str) -> bool {
    static SHAPE: OnceLock<Option<Regex>> = OnceLock::new();
    SHAPE
        .get_or_init(|| {
            Regex::new(concat!(
                r"\.(?:max|min)?(?:[wW]idth|[hH]eight)\s*=[^=]",
                r"|\.style\b\s*(?:[^.\s\w-]|$)|\{[^{}]{0,60}\bstyle\b[^{}]{0,60}\}\s*=[^=>]|\bassign\([^;]{0,80}?\bstyle\b",
                r"|\.(?:cssText|insertRule|adoptedStyleSheets|attributeStyleMap|setProperty|replaceSync)\b",
                r"|\.(?:css|width|height|animate)\(",
                r#"|\[\s*["'`](?:max|min)?(?:[wW]idth|[hH]eight)["'`]\s*\]\s*=[^=]"#,
                r#"|\b(?:createElement|jsxs?|jsxDEV)\)?\(\s*["'`](?i:style)"#,
                r"|<style|\bpreinit\b|::slotted|:host\b|\.innerHTML\b.*\bstyle=",
                r#"|setAttribute\(\s*["'`](?:style|width|height)"#,
            ))
            .ok()
        })
        .as_ref()
        .is_none_or(|shape| shape.is_match(script))
}

fn caption(entry: &SitePage, image: &ElementRef<'_>) -> Result<String, String> {
    let nothing = || "nothing on the page says what the image shows".to_owned();
    let figure = image
        .ancestors()
        .filter_map(ElementRef::wrap)
        .find(|parent| parent.value().name() == "figure")
        .ok_or_else(nothing)?;
    let inside = |names: &[&str]| -> Vec<ElementRef<'_>> {
        figure
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(|element| names.contains(&element.value().name()))
            .take(2)
            .collect()
    };
    if inside(&[
        "audio",
        "blockquote",
        "canvas",
        "code",
        "iframe",
        "img",
        "math",
        "object",
        "pre",
        "svg",
        "table",
        "ul",
        "ol",
        "video",
    ])
    .len()
        != 1
    {
        return Err("its caption describes more than one thing".to_owned());
    }
    let captions = inside(&["figcaption"]);
    let [caption] = captions.as_slice() else {
        return Err(nothing());
    };
    let text = seen_text(entry, caption)?;
    if names_no_picture(&text) {
        return Err("its caption does not say what the image shows".to_owned());
    }
    if text.chars().count() > LONGEST_ALT {
        return Err("its caption is too long for an alt".to_owned());
    }
    Ok(text)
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

fn names_a_box(script: &str) -> bool {
    static BOX: OnceLock<Option<Regex>> = OnceLock::new();
    BOX.get_or_init(|| Regex::new(r#"["'`:\s-](?:flex|grid)["'`;\s]"#).ok())
        .as_ref()
        .is_none_or(|shape| shape.is_match(script))
}

fn is_an_item(entry: &SitePage, image: &ElementRef<'_>) -> bool {
    let sets_boxes = || {
        entry.recall("sets boxes", || {
            let mut scripts = entry.scripts.iter();
            scripts.any(|script| script.recall("names a box", || names_a_box(script)))
        })
    };
    for parent in image.ancestors().filter_map(ElementRef::wrap) {
        let displays = entry.page.styles.values(&parent, "display");
        let has = |part: &str| displays.iter().any(|value| value.contains(part));
        if ["flex", "grid", "inherit", "var(", "\\"]
            .into_iter()
            .any(has)
            || entry.may_be_a_box(&parent)
        {
            return true;
        }
        if !has("contents") {
            break;
        }
    }
    sets_boxes()
        || is_moved(entry, image) && entry.recall("moves into a box", || names_a_place(entry))
}

fn names_a_place(entry: &SitePage) -> bool {
    let movers: Vec<_> = entry
        .scripts
        .iter()
        .filter(|script| moves(script))
        .collect();
    let named = |name: &str| movers.iter().any(|script| script.says(name));
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
    entry.page.styles.boxes().any(|selector| {
        selector
            .split(|c| !is_part(c))
            .any(|name| !name.is_empty() && named(name))
    }) || entry.page.elements().any(|element| {
        let value = element.value();
        element
            .attr("style")
            .is_some_and(|style| style.contains("flex") || style.contains("grid"))
            && value.id().into_iter().chain(value.classes()).any(named)
    })
}

fn may_stretch(entry: &SitePage, image: &ElementRef<'_>, follows: bool) -> bool {
    let styles = &entry.page.styles;
    for parent in image.ancestors().filter_map(ElementRef::wrap) {
        let displays = styles.values(&parent, "display");
        let has = |part: &str| displays.iter().any(|value| value.contains(part));
        if ["inherit", "var(", "\\"].into_iter().any(has) {
            return true;
        }
        if has("flex") || has("grid") {
            return !(follows && keeps_its_size(entry, image, &parent, (has("flex"), has("grid"))));
        }
        if !has("contents") {
            return false;
        }
    }
    false
}

fn keeps_its_size(
    entry: &SitePage,
    image: &ElementRef<'_>,
    parent: &ElementRef<'_>,
    (flex, grid): (bool, bool),
) -> bool {
    const LOOSE: [&str; 6] = [
        "baseline",
        "center",
        "end",
        "flex-end",
        "flex-start",
        "start",
    ];
    let styles = &entry.page.styles;
    let loose = |element: &ElementRef<'_>, property: &str| {
        styles
            .values(element, property)
            .iter()
            .all(|value| LOOSE.contains(&value.as_str()))
    };
    let unset = |properties: &[&str]| {
        properties
            .iter()
            .all(|property| styles.values(image, property).is_empty())
    };
    let visible = ["overflow", "overflow-x", "overflow-y"]
        .iter()
        .all(|property| {
            styles
                .values(image, property)
                .iter()
                .all(|value| value == "visible")
        });
    let aligned = visible
        && !styles.shifts()
        && styles.values(parent, "all").is_empty()
        && !styles.unclear(&ALIGNS)
        && loose(parent, "align-items")
        && loose(image, "align-self");
    let in_a_row = || {
        styles.sets_everywhere(parent, "align-items")
            && styles.values(parent, "place-items").is_empty()
            && unset(&[
                "place-self",
                "flex",
                "flex-basis",
                "flex-grow",
                "flex-shrink",
            ])
    };
    let in_a_grid = || {
        let widest = styles.values(image, "max-width");
        styles.sets_everywhere(image, "max-width")
            && widest.iter().all(|value| value.ends_with('%'))
            && loose(parent, "justify-items")
            && loose(parent, "place-items")
            && ["justify-self", "place-self"]
                .iter()
                .all(|property| loose(image, property))
    };
    aligned && (!flex || in_a_row()) && (!grid || in_a_grid())
}

fn is_unclear(styles: &Styles) -> bool {
    [&WIDTHS[..], &HEIGHTS]
        .iter()
        .any(|properties| styles.unclear(properties))
        || styles.unclear(&[
            "display",
            "all",
            "aspect-ratio",
            "box-sizing",
            "content",
            "writing-mode",
            "zoom",
        ])
}

fn is_turned(entry: &SitePage, image: &ElementRef<'_>) -> bool {
    names_vertical(entry)
        && image
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(|parent| {
                let modes = entry.page.styles.values(&parent, "writing-mode");
                modes.iter().any(|value| value != "horizontal-tb")
            })
}

fn names_vertical(entry: &SitePage) -> bool {
    entry.recall("vertical", || {
        entry.page.styles.mentions("writing-mode")
            || entry.page.source.contains("writing-mode")
            || entry
                .scripts
                .iter()
                .any(|script| script.contains("writingMode") || script.contains("writing-mode"))
    })
}

fn is_resized(entry: &SitePage) -> bool {
    entry.scripts_select("width")
        || entry.scripts_select("height")
        || entry.recall("resizes", || {
            entry.scripts.iter().any(|script| {
                script.recall("resizes", || {
                    script.contains("stylesheet") || resizes(script)
                })
            })
        })
        || entry.recall("changes a sheet", || {
            let sheets = entry.page.named("link").filter(is_stylesheet);
            let names: Vec<&str> = sheets
                .flat_map(|link| link.value().id().into_iter().chain(link.value().classes()))
                .collect();
            entry
                .scripts
                .iter()
                .any(|script| names.iter().any(|name| script.says(name)) && sets_address(script))
        })
        || entry.recall("shows the print sheet", || {
            has_a_print_sheet(&entry.page) && entry.scripts.iter().any(|script| sets_media(script))
        })
}

fn sets_address(script: &Script) -> bool {
    static SETS: Shape = OnceLock::new();
    script.matches(&SETS, r#"\.href\s*\+?=[^=]|["'`]href["'`]\s*,"#)
}

fn sets_media(script: &Script) -> bool {
    static SETS: Shape = OnceLock::new();
    script.matches(
        &SETS,
        r#"\.media\s*=[^=]|\.media\.mediaText\b|["'`]media["'`]\s*[,)\]]"#,
    )
}

fn rearranges(script: &Script) -> bool {
    static CHANGES: Shape = OnceLock::new();
    script.matches(
        &CHANGES,
        concat!(
            r"\b(?:appendChild|insertBefore|removeChild|replaceChild|replaceWith|replaceChildren)\b",
            r"|\b(?:insertAdjacent\w+|innerHTML|outerHTML|innerText|moveBefore|wrap|(?:ap|pre)pendTo)\b",
            r"|\.(?:append|prepend|before|after)\(|\.(?:remove|detach|empty)\(\s*\)|\btextContent\s*=[^=]",
            r"|\b(?:extract|surround)Contents\b",
        ),
    )
}

fn moves(script: &Script) -> bool {
    static MOVES: Shape = OnceLock::new();
    script.matches(
        &MOVES,
        concat!(
            r"\b(?:cloneNode|appendChild|prepend|insertBefore|replaceWith|replaceChildren|replaceChild)\b",
            r"|\b(?:insertAdjacent\w+|innerHTML|outerHTML|importNode|moveBefore|wrap|appendTo)\b",
            r"|\.(?:append|before|after)\(|\b(?:extract|surround)Contents\b",
        ),
    )
}

fn reaches_inside(script: &Script) -> bool {
    static INSIDES: Shape = OnceLock::new();
    script.matches(
        &INSIDES,
        concat!(
            r"\.(?:childNodes|(?:first|last)(?:Element)?Child|(?:next|previous)(?:Element)?Sibling)\b",
            r"|\b(?:extract|surround)Contents\b|\.children(?:\[|\.item\b)",
            r"|(?:\.\.\.|\b(?:from|call|apply)\()[\w$.]+\.children\b",
            r"|\.(?:append|prepend|before|after|appendChild)\([^()]*\.(?:parentElement|parentNode|offsetParent)\)",
            r"|\.(?:append|prepend|before|after|appendChild|insertBefore)\((?:this|[\w.]*\b(?:currentT|t)arget)\s*[,)]",
        ),
    )
}

fn selects_tag(script: &str, name: &str) -> bool {
    static SELECTS: Shape = OnceLock::new();
    SELECTS
        .get_or_init(|| {
            Regex::new(concat!(
                r"(?:\$|\b(?:querySelector(?:All)?|getElementsByTagName|closest|find|children|jQuery))",
                r#"\(\s*(?:"([^"\n]*)"|'([^'\n]*)'|`([^`\n]*)`)"#,
            ))
            .ok()
        })
        .as_ref()
        .is_none_or(|selects| {
            selects
                .captures_iter(script)
                .filter_map(|found| (1..=3).find_map(|at| found.get(at)))
                .flat_map(|selector| selector.as_str().split([' ', '>', '+', '~', ',', '(', ')']))
                .any(|part| {
                    let tag = part.split(['.', '#', ':', '[']).next().unwrap_or_default();
                    tag == "*" || tag.eq_ignore_ascii_case(name)
                })
        })
}

fn is_moved(entry: &SitePage, image: &ElementRef<'_>) -> bool {
    entry.recall("reaches inside", || {
        entry
            .scripts
            .iter()
            .any(|script| moves(script) && reaches_inside(script))
    }) || acts_on(entry, image, "moves", moves)
        || image
            .ancestors()
            .filter_map(ElementRef::wrap)
            .map(|parent| parent.value().name())
            .filter(|name| !matches!(*name, "html" | "body"))
            .any(|name| {
                entry.recall(&format!("moves <{name}"), || {
                    entry.scripts.iter().any(|script| {
                        moves(script)
                            && script
                                .recall(&format!("selects <{name}"), || selects_tag(script, name))
                    })
                })
            })
}

fn swaps_source(entry: &SitePage, image: &ElementRef<'_>) -> bool {
    acts_on(entry, image, "swaps", swaps)
        || entry.recall("swaps beside", || {
            entry.scripts.iter().any(|script| swaps_beside(script))
        })
}

fn swaps(script: &Script) -> bool {
    static SWAPS: Shape = OnceLock::new();
    script.matches(
        &SWAPS,
        concat!(
            r#"[(\[]["'`]src(?:set)?["'`]|\.src(?:set)?\s*(?:=[^=]|=$|(?:\|\||\?\?|\+)=)"#,
            r"|(?s)\bassign\(.*\bsrc(?:set)?\s*[:,}]",
        ),
    )
}

fn swaps_beside(script: &Script) -> bool {
    static BESIDE: Shape = OnceLock::new();
    script.matches(
        &BESIDE,
        concat!(
            r"\.(?:(?:first|last)(?:Element)?Child|(?:next|previous)(?:Element)?Sibling|child(?:ren|Nodes)\[[^\]]*\])",
            r"\??\.src(?:set)?\s*=[^=]",
        ),
    )
}

fn hands_over(code: &str) -> bool {
    static ITSELF: OnceLock<Option<Regex>> = OnceLock::new();
    says(code, "event")
        || ITSELF
            .get_or_init(|| Regex::new(r"\bthis\b\s*(?:\.\s*(\w+)\s*)?(.?)").ok())
            .as_ref()
            .is_none_or(|itself| {
                itself.captures_iter(code).any(|found| {
                    let part = |at| {
                        found
                            .get(at)
                            .map_or("", |part: regex::Match<'_>| part.as_str())
                    };
                    let read = [
                        "alt",
                        "currentSrc",
                        "dataset",
                        "href",
                        "src",
                        "title",
                        "value",
                    ];
                    !read.contains(&part(1)) || matches!(part(2), "=" | "+" | "?" | "|")
                })
            })
}

fn acts_on(
    entry: &SitePage,
    image: &ElementRef<'_>,
    question: &str,
    acts: impl Fn(&Script) -> bool,
) -> bool {
    let named = |name: &str| {
        entry.recall(&format!("{question}\n{name}"), || {
            entry
                .scripts
                .iter()
                .any(|script| acts(script) && script.says(name))
        })
    };
    let selected = |name: &str| {
        entry.recall(&format!("{question}\n[{name}"), || {
            entry
                .scripts
                .iter()
                .any(|script| acts(script) && script.selects(name))
        })
    };
    entry.recall(question, || {
        entry
            .scripts
            .iter()
            .any(|script| acts(script) && script.recall("images", || script.contains(".images")))
    }) || ["img", "IMG", "HTMLImageElement", "srcElement"]
        .into_iter()
        .any(named)
        || std::iter::once(*image)
            .chain(image.ancestors().filter_map(ElementRef::wrap))
            .any(|element| {
                let value = element.value();
                value.id().into_iter().chain(value.classes()).any(named)
                    || attributes(&element).any(|(name, code)| {
                        if name.starts_with("on") {
                            return hands_over(code);
                        }
                        if name == "name" && named(code) {
                            return true;
                        }
                        selected(name)
                            || name
                                .strip_prefix("data-")
                                .is_some_and(|key| named(&data_key(key)))
                    })
            })
}

pub(crate) fn candidates(srcset: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = srcset;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (url, after) = rest.split_at(end);
        if url.is_empty() {
            return found;
        }
        let bare = url.trim_end_matches(',');
        found.push(bare);
        rest = if bare == url {
            after.split_once(',').map_or("", |(_, next)| next)
        } else {
            after
        };
    }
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
        (Some(0), None) | (None, Some(0)) => {
            return Err("its other dimension is 0".to_owned());
        }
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

pub(crate) fn already(value: Option<&Value>, change: &Change) -> bool {
    match change {
        Change::Set(_, wanted) => value.and_then(Value::text) == Some(wanted.as_str()),
        Change::Flag(_) | Change::Copy(..) | Change::Caption(_) => value.is_some(),
        Change::Rename(..) => value.is_none(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FIXES, ImageSize, Kind, candidates, filled, has_doctype, may_be_wide, names_no_picture,
        resizes, says, tracks,
    };

    #[test]
    fn widths_that_do_not_fit_a_phone() {
        for (value, wide) in [
            ("900px", true),
            ("calc(900px + 20px)", true),
            ("max(100%,900px)", true),
            ("var(--w)", true),
            ("0 0 900px", true),
            ("min(100%, 900px)", false),
            ("min(900px,1200px)", true),
            ("clamp(800px,50vw,1200px)", true),
            ("clamp(200px,50vw,1200px)", false),
            ("100%", false),
            ("20rem", false),
        ] {
            assert_eq!(may_be_wide(value, 412.0), wide, "{value}");
        }
        for (value, width) in [
            ("repeat(4,240px)", 960.0),
            ("minmax(700px,1fr) 300px", 1000.0),
            ("auto / 500px 500px", 1000.0),
            ("repeat(auto-fill,minmax(200px,1fr))", 200.0),
            ("minmax(0,900px) 1fr", 0.0),
            ("1fr 2fr", 0.0),
        ] {
            assert_eq!(tracks(value), Some(width), "{value}");
        }
    }

    #[test]
    fn a_script_that_sizes_things_is_seen() {
        for script in [
            "a.style.maxWidth = '9px'",
            "a.height=b",
            "a.style.setProperty('width', x)",
            "s = document.createElement( 'style' )",
            "$(a).css('width', 1)",
            "document.adoptedStyleSheets = [s]",
            "a.setAttribute(\"height\", 2)",
            "a.style='width:2px'",
            "a.style['width']='2px'",
            "Object.assign(a.style,{maxWidth:'2px'})",
        ] {
            assert!(resizes(script), "{script}");
        }
        for script in [
            "if (a.width == 3) go()",
            "const w = a.width;",
            "a.strokeWidthy = 2",
            "document.createElement('p')",
        ] {
            assert!(!resizes(script), "{script}");
        }
    }

    #[test]
    fn credits_and_instructions_describe_no_picture() {
        for text in [
            "Photo: Jane Doe / Unsplash",
            "Photo by Jane Doe",
            "\u{a9} 2024 Jane Doe",
            "(c) Jane Doe",
            "Click to enlarge",
            "Image",
            "Fig. 1",
            "AP Photo/Jane Doe",
            "By Jane Doe",
            "Jane Doe / Reuters",
            "Illustration by Jane Doe",
            "via Wikimedia Commons",
            "CC BY-SA 4.0",
            "Data: World Bank",
            "Download image",
            "Watch the video",
            "Scroll to continue",
            "View larger",
            "Edit",
            "IMG_2031.JPG",
            "DSC_0012",
            "Read more",
            "Opens in a new window",
            "my photo1.jpg",
            "Abbildung 3b:",
            "12",
            "The harbour, courtesy of the city archive",
        ] {
            assert!(names_no_picture(text), "{text}");
        }
        for text in [
            "Photo of the old harbour",
            "Our new office",
            "Images from the lab",
            "The clicker on the desk",
        ] {
            assert!(!names_no_picture(text), "{text}");
        }
    }

    #[test]
    fn a_srcset_is_read_like_a_browser_does() {
        for (srcset, files) in [
            ("a.png 1x,b.png 2x", &["a.png", "b.png"][..]),
            ("a.png, b.png 2x", &["a.png", "b.png"]),
            ("a,b.png 1x,\n c.png 640w ", &["a,b.png", "c.png"]),
            (" , ", &[]),
        ] {
            assert_eq!(candidates(srcset), files, "{srcset}");
        }
    }

    #[test]
    fn the_docs_list_every_fix() {
        let docs = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("site/src/pages/docs/audit.astro"),
        )
        .unwrap();
        let flat: String = docs.split_whitespace().collect::<Vec<_>>().join(" ");
        for (id, kind) in FIXES {
            let kind = if kind == Kind::Safe { "safe" } else { "unsafe" };
            assert!(
                flat.contains(&format!("<td><code>{id}</code></td> <td>{kind}</td>"))
                    || flat.contains(&format!("<td> <code>{id}</code> </td> <td>{kind}</td>")),
                "{id} is a {kind} fix and the docs do not say so"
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
    }

    #[test]
    fn srcset_files() {
        assert_eq!(
            candidates("a.png 1x, b.png 2x,\n c.png 300w"),
            ["a.png", "b.png", "c.png"]
        );
    }
}
