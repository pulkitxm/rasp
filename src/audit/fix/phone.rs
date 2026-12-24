use std::ops::Deref;

use scraper::ElementRef;

use super::image_size::ImageSize;
use super::page::{Page, is_stylesheet};
use super::plain::{Given, Plain, UNKNOWN, declared};

const PHONE: f64 = 360.0;
const DEEPEST: usize = 100;

const SMALL: [&str; 34] = [
    "a", "abbr", "acronym", "b", "bdi", "bdo", "big", "cite", "code", "data", "del", "dfn", "em",
    "font", "i", "ins", "kbd", "label", "mark", "output", "picture", "s", "samp", "small", "span",
    "strike", "strong", "sub", "sup", "time", "tt", "u", "var", "wbr",
];

const BOXES: [&str; 38] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "button",
    "center",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "html",
    "legend",
    "li",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "ul",
];

const UNSEEN: [&str; 10] = [
    "base", "head", "link", "meta", "noscript", "script", "source", "style", "template", "title",
];

const WIDENING: [&str; 6] = [
    "border",
    "hspace",
    "leftmargin",
    "marginwidth",
    "nowrap",
    "rightmargin",
];

#[derive(Debug, Clone, Copy)]
struct Around {
    room: f64,
    block: f64,
    size: f64,
    least: f64,
    root: f64,
    least_root: f64,
    capitals: bool,
    kept: bool,
    depth: usize,
}

struct Seen<'a> {
    element: ElementRef<'a>,
    given: Vec<Given>,
}

impl<'a> Deref for Seen<'a> {
    type Target = ElementRef<'a>;

    fn deref(&self) -> &ElementRef<'a> {
        &self.element
    }
}

struct Walk<'a> {
    plain: &'a [&'a Plain],
    picture: &'a dyn Fn(&ElementRef<'_>) -> Option<ImageSize>,
    line: f64,
    last: char,
}

fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    text.strip_suffix("px")
        .unwrap_or(text)
        .parse()
        .ok()
        .filter(|number: &f64| number.is_finite() && *number >= 0.0)
}

fn largest(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(0.0, f64::max)
}

const fn is_a_syllable(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{30a1}'..='\u{30fa}' | '\u{4e00}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}')
}

const fn letter(c: char, capitals: bool) -> f64 {
    match c {
        'a'..='z' if !capitals && !matches!(c, 'm' | 'w') => 0.7,
        '0'..='9'
        | ' '
        | '\n'
        | '.'
        | ','
        | ':'
        | ';'
        | '\''
        | '!'
        | '|'
        | '('
        | ')'
        | '-'
        | '/' => 0.7,
        '\t' => 8.0,
        '\u{df}' => 2.0,
        '\u{21}'..='\u{24f}' | '\u{370}'..='\u{52f}' | '\u{2010}'..='\u{2026}' => 1.1,
        c if is_a_syllable(c) => 1.0,
        '\u{fb00}'..='\u{fdff}' | '\u{12000}'..='\u{12fff}' => f64::INFINITY,
        _ => 3.0,
    }
}

impl Around {
    fn letters(&self, text: &str) -> f64 {
        self.size * text.chars().map(|c| letter(c, self.capitals)).sum::<f64>()
    }

    fn pixels(&self, value: &str) -> Option<f64> {
        let units = [
            ("px", 1.0),
            ("%", self.block / 100.0),
            ("rem", self.root),
            ("em", self.size),
            ("pt", 96.0 / 72.0),
        ];
        if value == "0" {
            return Some(0.0);
        }
        if value.contains(".%") {
            return None;
        }
        units
            .iter()
            .find_map(|(unit, by)| Some(value.strip_suffix(unit)?.parse::<f64>().ok()? * by))
            .filter(|pixels| pixels.is_finite() && *pixels >= 0.0)
    }

    fn font(&self, value: &str) -> Option<f64> {
        let by = match value {
            "inherit" | "smaller" => return Some(self.size),
            "larger" => return Some(self.size * 1.25),
            "xx-small" | "x-small" | "small" | "medium" => 1.0,
            "large" => 1.2,
            "x-large" => 1.5,
            "xx-large" => 2.0,
            _ => {
                return value.strip_suffix('%').map_or_else(
                    || self.pixels(value),
                    |part| Some(number(part)? * self.size / 100.0),
                );
            }
        };
        Some(16.0 * by)
    }

    fn short_font(&self, value: &str) -> Option<f64> {
        if value == "inherit" {
            return Some(self.size);
        }
        let before = ["bold", "bolder", "italic", "lighter", "normal", "oblique"];
        let mut parts = value
            .split_whitespace()
            .skip_while(|part| before.contains(part) || part.parse::<f64>().is_ok());
        let size = parts.next()?;
        let family = parts.next()?;
        if family == "inherit" || family.starts_with('/') || size.ends_with('/') {
            return None;
        }
        self.font(size.split('/').next()?)
    }

    fn side(&self, value: &str) -> Option<f64> {
        if value == "auto" {
            Some(0.0)
        } else {
            self.pixels(value)
        }
    }

    const fn smallest(&self) -> Self {
        Self {
            size: self.least,
            root: self.least_root,
            ..*self
        }
    }

    fn sides(&self, value: &str) -> Option<f64> {
        let parts: Vec<&str> = value.split_whitespace().collect();
        match parts.as_slice() {
            [every] => Some(2.0 * self.side(every)?),
            [_, sides] | [_, sides, _] => Some(2.0 * self.side(sides)?),
            [_, right, _, left] => Some(self.side(right)? + self.side(left)?),
            _ => None,
        }
    }

    fn ends(&self, value: &str) -> Option<f64> {
        let parts: Vec<&str> = value.split_whitespace().collect();
        match parts.as_slice() {
            [both] => Some(2.0 * self.side(both)?),
            [start, end] => Some(self.side(start)? + self.side(end)?),
            _ => None,
        }
    }

    fn line(&self, value: &str) -> Option<f64> {
        const STYLES: [&str; 11] = [
            "dashed",
            "dotted",
            "double",
            "groove",
            "hidden",
            "inset",
            "none",
            "outset",
            "ridge",
            "solid",
            "transparent",
        ];
        let mut value = value.to_owned();
        while let Some((before, rest)) = value.split_once('(') {
            let (_, after) = rest.split_once(')')?;
            let kind = before.rsplit(' ').next()?;
            if !["hsl", "hsla", "rgb", "rgba"].contains(&kind) {
                return None;
            }
            value = format!("{} {after}", before.strip_suffix(kind)?);
        }
        let mut width = 5.0;
        for part in value.split_whitespace() {
            if part.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
                width = self.pixels(part)?;
            } else if !(STYLES.contains(&part)
                || part.starts_with('#')
                || part.chars().all(|c| c.is_ascii_alphabetic()))
            {
                return None;
            }
        }
        Some(width)
    }
}

impl Seen<'_> {
    fn values(&self, property: &str) -> impl Iterator<Item = &str> {
        self.given
            .iter()
            .filter(move |given| given.property == property)
            .map(|given| given.value.as_str())
    }

    fn kind(&self) -> String {
        self.attr("type")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
    }

    fn always(&self, property: &str) -> bool {
        self.given
            .iter()
            .any(|given| given.always && given.property == property)
    }

    fn most(&self, property: &str, read: impl Fn(&str) -> Option<f64>) -> Option<f64> {
        self.values(property)
            .map(read)
            .try_fold(0.0, |most, value| Some(f64::max(most, value?)))
    }

    fn is_plain(&self) -> bool {
        !self
            .given
            .iter()
            .any(|given| matches!(given.property, UNKNOWN | "content"))
            && self
                .values("display")
                .all(|value| matches!(value, "block" | "none"))
            && (self.value().name() != "img" || self.attr("align").is_none())
            && WIDENING
                .iter()
                .all(|name| self.attr(name).is_none_or(|value| value.trim() == "0"))
    }

    fn text(&self, around: &Around) -> Option<Around> {
        let mut own = *around;
        let name = self.value().name();
        let by = match name {
            "h1" => 2.0,
            "h2" => 1.5,
            "h3" | "big" => 1.2,
            _ => 1.0,
        };
        let is_a_field = matches!(name, "button" | "input" | "select" | "textarea");
        let given = if name == "font" && self.attr("size").is_some() {
            48.0
        } else if is_a_field {
            14.0
        } else {
            by * around.size
        };
        let settled = self.always("font-size") || self.always("font");
        let mut sizes = Vec::new();
        let mut least = Vec::new();
        for (around, sizes) in [(around, &mut sizes), (&around.smallest(), &mut least)] {
            for value in self.values("font-size") {
                sizes.push(around.font(value)?);
            }
            for value in self.values("font") {
                sizes.push(around.short_font(value)?);
            }
        }
        if !settled {
            sizes.push(given.max(around.size));
            least.push(around.least.min(13.0));
        }
        own.size = largest(sizes);
        own.least = least.into_iter().fold(own.size, f64::min);
        if name == "html" {
            own.root = own.size;
            own.least_root = own.least;
        }
        own.capitals |= self.values("text-transform").any(|value| value != "none");
        own.kept |= name == "pre";
        Some(own)
    }

    fn padding(&self, text: &Around) -> Option<f64> {
        let given = match self.value().name() {
            "ul" | "ol" | "menu" => 40.0,
            "button" => 16.0,
            "fieldset" => 1.5 * text.size,
            "input" | "legend" | "select" | "textarea" => 4.0,
            _ => 0.0,
        };
        let given = if self.always("padding") { 0.0 } else { given };
        let sum = self.most("padding", |value| {
            value
                .split_whitespace()
                .all(|part| part != "auto")
                .then(|| text.sides(value))?
        })? + self.most("padding-inline", |value| {
            text.ends(value).filter(|_| !value.contains("auto"))
        })? + self.most("padding-left", |value| text.pixels(value))?
            + self.most("padding-right", |value| text.pixels(value))?;
        Some(f64::max(sum, given) + self.border(text)?)
    }

    fn border(&self, text: &Around) -> Option<f64> {
        let both = |value: &str| Some(2.0 * text.line(value)?);
        let widths = |value: &str| {
            value
                .split_whitespace()
                .map(|part| text.line(part))
                .try_fold(0.0, |most, width| Some(f64::max(most, width?)))
                .map(|width| 2.0 * width)
        };
        let given = match self.value().name() {
            "button" | "fieldset" | "hr" | "input" | "select" | "textarea" => 4.0,
            _ => 0.0,
        };
        Some(f64::max(
            given,
            self.most("border", both)?
                + self.most("border-style", |_| Some(10.0))?
                + self.most("border-width", widths)?
                + self.most("border-inline-width", widths)?
                + self.most("border-left", |value| text.line(value))?
                + self.most("border-right", |value| text.line(value))?
                + self.most("border-left-width", |value| text.line(value))?
                + self.most("border-right-width", |value| text.line(value))?,
        ))
    }

    fn margin(&self, text: &Around) -> Option<f64> {
        let given = match self.value().name() {
            "blockquote" | "figure" => 80.0,
            "dd" => 40.0,
            "body" => 16.0,
            "fieldset" => 4.0,
            "input" if matches!(self.kind().as_str(), "checkbox" | "radio" | "range") => 8.0,
            _ => 0.0,
        };
        let given = if self.always("margin") { 0.0 } else { given };
        let sum = self.most("margin", |value| text.sides(value))?
            + self.most("margin-inline", |value| text.ends(value))?
            + self.most("margin-left", |value| text.side(value))?
            + self.most("margin-right", |value| text.side(value))?;
        Some(f64::max(sum, given))
    }

    fn widths(&self, text: &Around) -> Option<Vec<f64>> {
        self.values("width")
            .filter(|value| *value != "auto")
            .map(|value| text.pixels(value))
            .collect()
    }

    fn limits(&self, text: &Around) -> Option<Vec<f64>> {
        self.values("max-width")
            .filter(|value| *value != "none")
            .map(|value| text.pixels(value))
            .collect()
    }

    fn limit(&self, text: &Around) -> Option<f64> {
        let limits = self.limits(text)?;
        let limited =
            self.always("max-width") && self.values("max-width").all(|value| value != "none");
        Some(if limited {
            largest(limits)
        } else {
            f64::INFINITY
        })
    }

    fn holds_its_padding(&self) -> bool {
        self.always("box-sizing") && self.values("box-sizing").all(|value| value == "border-box")
    }

    fn attribute(&self, name: &str, around: &Around) -> Option<f64> {
        let value = self.attr(name)?.trim();
        value.strip_suffix('%').map_or_else(
            || number(value),
            |part| Some(number(part)? * around.block / 100.0),
        )
    }

    fn stands_in_line(&self) -> bool {
        self.attr("hidden").is_none()
            && self.kind() != "hidden"
            && self.values("display").next().is_none()
    }

    fn inner(&self, around: &Around, is_a_box: bool) -> Option<Around> {
        let own = self.text(around)?;
        let padding = self.padding(&own)?;
        let margin = self.margin(&own)?;
        let extra = if self.holds_its_padding() {
            0.0
        } else {
            padding
        };
        let widths = self.widths(&own)?;
        let attribute = match self.attr("width") {
            Some(_) => self.attribute("width", &own)?,
            None => 0.0,
        };
        let widest = largest(widths).min(self.limit(&own)?).max(attribute);
        if widest + extra + margin > around.room {
            return None;
        }
        let inside = if self.value().name() != "button"
            && self
                .values("box-sizing")
                .all(|value| value == "content-box")
        {
            0.0
        } else {
            padding
        };
        let smallest = own.smallest();
        let room = self
            .widths(&smallest)?
            .into_iter()
            .chain(self.limits(&smallest)?)
            .map(|width| width - inside)
            .fold(around.room - padding - margin, f64::min);
        Some(Around {
            room,
            block: if is_a_box { room } else { around.block },
            depth: around.depth + 1,
            ..own
        })
    }
}

impl Walk<'_> {
    fn image(&self, element: &Seen<'_>, around: &Around) -> Option<f64> {
        let picked = element.attr("srcset").is_some()
            || element
                .parent()
                .and_then(ElementRef::wrap)
                .is_some_and(|parent| parent.value().name() == "picture");
        let grows = element.values("height").any(|value| value != "auto")
            || element.values("min-height").next().is_some();
        if picked || grows {
            return None;
        }
        let file = || Some(f64::from((self.picture)(element)?.width));
        let loose = element.values("width").any(|value| value == "auto");
        let by_height = element.attr("height").is_some() && !element.always("height");
        match element.attr("width") {
            None if by_height => None,
            None => file(),
            Some(_) if loose && by_height => None,
            Some(_) if loose => Some(element.attribute("width", around)?.max(file()?)),
            Some(_) => element.attribute("width", around),
        }
    }

    fn drawing(element: &Seen<'_>, around: &Around) -> Option<f64> {
        let moves = element
            .descendants()
            .filter_map(ElementRef::wrap)
            .any(|part| matches!(part.value().name(), "animate" | "set"));
        let loose = element.values("width").any(|value| value == "auto");
        element
            .attribute("width", around)
            .filter(|_| !moves && !loose)
    }

    fn natural(&self, element: &Seen<'_>, text: &Around) -> Option<f64> {
        let count = |name: &str| {
            element
                .attr(name)
                .map_or(Some(20.0), number)
                .filter(|count| *count >= 1.0)
                .map(|count| (count + 4.0) * text.size)
        };
        match element.value().name() {
            "img" => self.image(element, text),
            "svg" => Self::drawing(element, text),
            "select" => Some(
                largest(
                    element
                        .descendants()
                        .filter_map(ElementRef::wrap)
                        .filter(|part| matches!(part.value().name(), "option" | "optgroup"))
                        .map(|option| {
                            text.letters(option.text().collect::<String>().trim())
                                + text.letters(option.attr("label").unwrap_or_default())
                        }),
                ) + 60.0,
            ),
            "textarea" => count("cols").map(|width| 0.65 * width),
            "input" => match element.kind().as_str() {
                "hidden" => Some(0.0),
                "checkbox" | "radio" => Some(30.0),
                "button" | "reset" | "submit" => {
                    Some(text.letters(element.attr("value").unwrap_or("Submit")) + 30.0)
                }
                "image" => None,
                "" | "email" | "password" | "search" | "tel" | "text" | "url" => {
                    count("size").map(|width| 0.65 * width)
                }
                _ => Some(280.0_f64.max(20.0 * text.size)),
            },
            _ => Some(10.0 * text.size),
        }
    }

    fn object(&self, element: &Seen<'_>, around: &Around) -> Option<bool> {
        let text = &element.text(around)?;
        let widths = element.widths(text)?;
        let settled =
            element.always("width") && element.values("width").all(|value| value != "auto");
        let limit = element.limit(text)?;
        let mut width = largest(widths);
        if !settled {
            let natural = self.natural(element, text);
            width = width.max(natural.or_else(|| limit.is_finite().then_some(limit))?);
        }
        let mut width = width.min(limit) + element.margin(text)?;
        if !(settled && element.holds_its_padding()) {
            width += element.padding(text)?;
        }
        Some(!around.kept && width <= around.room)
    }

    fn words(&mut self, text: &str, around: &Around) -> bool {
        text.chars().all(|c| {
            let ends = if around.kept {
                c == '\n'
            } else {
                matches!(c, ' ' | '\n' | '\t' | '\r')
            };
            if ends {
                self.line = 0.0;
                return true;
            }
            if is_a_syllable(c) && is_a_syllable(self.last) && !around.kept {
                self.line = 0.0;
            }
            self.last = c;
            self.line += around.letters(c.encode_utf8(&mut [0; 4]));
            self.line <= around.room
        })
    }

    fn fits(&mut self, element: ElementRef<'_>, around: &Around) -> Option<bool> {
        let name = element.value().name();
        let element = &Seen {
            given: self
                .plain
                .iter()
                .flat_map(|sheet| sheet.given(&element))
                .chain(declared(element.attr("style").unwrap_or_default(), true))
                .collect(),
            element,
        };
        if UNSEEN.contains(&name) {
            return Some(element.values("display").all(|value| value == "none"));
        }
        if around.depth > DEEPEST || !element.is_plain() {
            return None;
        }
        match name {
            "br" => {
                if element.stands_in_line() {
                    self.line = 0.0;
                }
                return Some(true);
            }
            "img" | "input" | "meter" | "progress" | "select" | "svg" | "textarea" => {
                if element.stands_in_line() {
                    self.line = 0.0;
                }
                return self.object(element, around);
            }
            _ => {}
        }
        let is_a_box = BOXES.contains(&name);
        if !is_a_box && !SMALL.contains(&name) {
            return None;
        }
        if around.kept && name == "button" {
            return None;
        }
        let inner = element.inner(around, is_a_box)?;
        let before = if element.stands_in_line() {
            0.0
        } else {
            self.line
        };
        if is_a_box {
            self.line = 0.0;
        } else {
            self.line += around.room - inner.room;
        }
        for child in element.children() {
            let fits = if let Some(text) = child.value().as_text() {
                self.words(text, &inner)
            } else if let Some(child) = ElementRef::wrap(child) {
                self.fits(child, &inner)?
            } else {
                true
            };
            if !fits {
                return None;
            }
        }
        if is_a_box {
            self.line = 0.0;
        }
        self.line = self.line.max(before);
        Some(self.line <= around.room && inner.room >= 0.0)
    }
}

pub(crate) fn fits_a_phone(
    page: &Page,
    picture: &dyn Fn(&ElementRef<'_>) -> Option<ImageSize>,
) -> bool {
    let parts = ["<!--#", "<%", "<?=", "<?php", "{%", "{{"];
    let Some(plain) = page.styles.plain() else {
        return false;
    };
    if parts.iter().any(|part| page.source.contains(part)) {
        return false;
    }
    let sheets = || page.named("link").filter(is_stylesheet);
    if sheets().any(|link| link.attr("integrity").is_some()) {
        return false;
    }
    let far = sheets().any(|link| {
        link.attr("href")
            .is_some_and(|address| address.contains("//"))
    });
    let around = Around {
        room: PHONE,
        block: PHONE,
        size: 16.0,
        least: 16.0,
        root: 16.0,
        least_root: 16.0,
        capitals: far || plain.iter().any(|sheet| sheet.brings_fonts),
        kept: false,
        depth: 0,
    };
    let mut walk = Walk {
        plain: &plain,
        picture,
        line: 0.0,
        last: ' ',
    };
    walk.fits(page.root(), &around) == Some(true)
}
