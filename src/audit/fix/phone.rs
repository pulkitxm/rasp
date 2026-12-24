use std::ops::Deref;

use scraper::ElementRef;

use super::image_size::ImageSize;
use super::styles::{Given, Styles, length};

const PHONE: f64 = 360.0;
const LETTER: f64 = 0.65;
const CAPITAL: f64 = 0.8;
const DEEPEST: usize = 100;

const SMALL: [&str; 34] = [
    "a", "abbr", "acronym", "b", "bdi", "bdo", "big", "cite", "code", "del", "dfn", "em", "font",
    "i", "ins", "kbd", "label", "mark", "nobr", "output", "picture", "q", "ruby", "rt", "rp", "s",
    "samp", "small", "span", "strike", "strong", "sub", "sup", "time",
];

const SMALLER: [&str; 4] = ["data", "tt", "u", "var"];

const BOXES: [&str; 39] = [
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
    "search",
    "section",
    "summary",
    "ul",
];

const UNSEEN: [&str; 13] = [
    "area", "base", "datalist", "head", "link", "meta", "noscript", "param", "script", "source",
    "style", "template", "title",
];

const MOVES: [&str; 12] = [
    "all",
    "animation",
    "animation-name",
    "column-count",
    "columns",
    "left",
    "right",
    "scale",
    "transform",
    "translate",
    "writing-mode",
    "zoom",
];

const READ: [&str; 33] = [
    "all",
    "animation",
    "animation-name",
    "border",
    "box-sizing",
    "column-count",
    "columns",
    "display",
    "font",
    "font-size",
    "height",
    "inline-size",
    "left",
    "letter-spacing",
    "margin",
    "margin-inline",
    "margin-left",
    "margin-right",
    "min-inline-size",
    "min-width",
    "padding",
    "position",
    "right",
    "scale",
    "text-indent",
    "text-transform",
    "text-wrap",
    "transform",
    "translate",
    "white-space",
    "width",
    "writing-mode",
    "zoom",
];

const DRAWN: [&str; 9] = [
    "inline-size",
    "margin",
    "margin-left",
    "margin-right",
    "min-width",
    "padding",
    "position",
    "white-space",
    "width",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lines {
    Wrap,
    Kept,
    One,
}

#[derive(Debug, Clone, Copy)]
struct Around {
    room: f64,
    block: f64,
    size: f64,
    root: f64,
    spacing: f64,
    lines: Lines,
    breaks: bool,
    capitals: bool,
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

impl Seen<'_> {
    fn values(&self, property: &str) -> impl Iterator<Item = &str> {
        self.given
            .iter()
            .filter(move |given| given.property == property)
            .map(|given| given.value.as_str())
    }

    fn always(&self, property: &str) -> bool {
        self.given
            .iter()
            .any(|given| given.always && given.property == property)
    }
}

struct Walk<'a> {
    styles: &'a Styles,
    picture: &'a dyn Fn(&ElementRef<'_>) -> Option<ImageSize>,
    line: f64,
}

fn number(text: &str) -> Option<f64> {
    text.trim()
        .trim_end_matches("px")
        .parse()
        .ok()
        .filter(|number: &f64| number.is_finite() && *number >= 0.0)
}

const fn is_wide(c: char) -> bool {
    c >= '\u{2e80}'
}

const fn is_a_gap(c: char) -> bool {
    c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}')
}

fn largest(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(0.0, f64::max)
}

impl Around {
    fn letter(&self, c: char) -> f64 {
        let part = match c {
            '\t' => 8.0 * LETTER,
            c if is_wide(c) => 1.0,
            '%' | '@' | 'M' | 'W' => 1.0,
            'm' | 'w' if self.capitals => 1.0,
            'm' | 'w' => CAPITAL,
            c if c.is_ascii_lowercase() && !self.capitals => LETTER,
            c if c.is_ascii_digit() || c == ' ' => LETTER,
            _ => CAPITAL,
        };
        self.size.mul_add(part, self.spacing)
    }

    fn letters(&self, text: &str) -> f64 {
        text.trim().chars().map(|c| self.letter(c)).sum()
    }

    fn pixels(&self, value: &str) -> Option<f64> {
        let value = value.trim();
        if value.parse() == Ok(0.0) {
            return Some(0.0);
        }
        let times = |unit: &str, by: f64| Some(value.strip_suffix(unit)?.parse::<f64>().ok()? * by);
        times("%", self.block / 100.0)
            .or_else(|| times("rem", self.root))
            .or_else(|| times("em", self.size))
            .or_else(|| times("ch", self.size))
            .or_else(|| length(value))
            .filter(|pixels| *pixels >= 0.0)
    }

    fn font(&self, value: &str) -> Option<f64> {
        let by = match value {
            "inherit" => 1.0,
            "larger" => 1.25,
            "smaller" => 0.9,
            _ => return self.fixed_font(value),
        };
        Some(self.size * by)
    }

    fn fixed_font(&self, value: &str) -> Option<f64> {
        let by = match value {
            "initial" | "medium" | "unset" => 1.0,
            "xx-small" | "x-small" | "small" => 0.9,
            "large" => 1.2,
            "x-large" => 1.5,
            "xx-large" => 2.0,
            "xxx-large" => 3.0,
            _ => {
                return value.strip_suffix('%').map_or_else(
                    || self.pixels(value),
                    |part| Some(part.parse::<f64>().ok()? * self.size / 100.0),
                );
            }
        };
        Some(16.0 * by)
    }

    fn both_sides(&self, value: &str) -> Option<f64> {
        let part = |part: &str| {
            if matches!(part, "auto" | "initial" | "unset") {
                Some(0.0)
            } else {
                self.pixels(part)
            }
        };
        let parts: Vec<&str> = value.split_whitespace().collect();
        match parts.as_slice() {
            [every] => Some(2.0 * part(every)?),
            [_, sides] | [_, sides, _] => Some(2.0 * part(sides)?),
            [_, right, _, left] => Some(part(right)? + part(left)?),
            _ => None,
        }
    }
}

impl Seen<'_> {
    fn read(&self, property: &str, value: impl Fn(&str) -> Option<f64>) -> Option<Vec<f64>> {
        self.values(property).map(value).collect()
    }

    fn stays(&self) -> bool {
        let says = |property: &str, plain: &[&str]| {
            self.values(property).all(|value| plain.contains(&value))
        };
        MOVES
            .iter()
            .all(|property| says(property, &["none", "auto", "0", "normal", "1"]))
            && says("position", &["static", "relative", "sticky"])
            && says(
                "display",
                &[
                    "block",
                    "contents",
                    "flow-root",
                    "inline",
                    "inline-block",
                    "list-item",
                    "none",
                ],
            )
            && says(
                "word-break",
                &["normal", "break-all", "break-word", "auto-phrase"],
            )
    }

    fn text_size(&self, around: &Around) -> Option<f64> {
        let given = match self.value().name() {
            "h1" => 2.0,
            "h2" => 1.5,
            "h3" | "big" => 1.2,
            "font" if self.attr("size").is_some() => 3.0,
            _ => 1.0,
        } * around.size;
        let mut sizes = self.read("font-size", |value| around.font(value))?;
        sizes.extend(self.read("font", |value| {
            if value == "inherit" {
                return Some(around.size);
            }
            value
                .split_whitespace()
                .filter(|part| !part.parse::<f64>().is_ok_and(|weight| weight >= 1.0))
                .find_map(|part| around.font(part.split('/').next().unwrap_or(part)))
        })?);
        if !["font", "font-size"]
            .iter()
            .any(|property| self.always(property))
        {
            sizes.push(given);
        }
        Some(largest(sizes))
    }

    fn lines(&self, around: &Around) -> Lines {
        let own = match self.value().name() {
            "pre" => Lines::Kept,
            "nobr" => Lines::One,
            _ if self.attr("nowrap").is_some() => Lines::One,
            _ => around.lines,
        };
        let given: Vec<&str> = self.values("white-space").collect();
        let wraps =
            |value: &&str| ["break-spaces", "normal", "pre-line", "pre-wrap"].contains(value);
        let wrapped: Vec<&str> = self.values("text-wrap").collect();
        if given
            .iter()
            .chain(&wrapped)
            .any(|value| value.contains("nowrap"))
        {
            Lines::One
        } else if given.iter().any(|value| !wraps(value)) {
            Lines::Kept
        } else if self.always("white-space") {
            Lines::Wrap
        } else {
            own
        }
    }

    fn breaks(&self, around: &Around) -> bool {
        ["overflow-wrap", "word-break", "word-wrap"]
            .iter()
            .any(|property| {
                self.always(property)
                    && self
                        .values(property)
                        .all(|value| ["anywhere", "break-all", "break-word"].contains(&value))
            })
            || around.breaks
                && ["overflow-wrap", "word-break", "word-wrap"]
                    .iter()
                    .all(|property| self.values(property).next().is_none())
    }

    fn padding(&self, around: &Around) -> Option<f64> {
        let given = match self.value().name() {
            "ul" | "ol" | "menu" => 40.0,
            "button" | "fieldset" => 30.0,
            "input" | "select" | "textarea" => 8.0,
            _ => 0.0,
        };
        let own = self.read("padding", |value| around.both_sides(value))?;
        let border = self.read("border", |value| {
            Some(if matches!(value, "0" | "none") {
                0.0
            } else {
                2.0 * value
                    .split_whitespace()
                    .find_map(|part| around.pixels(part))
                    .unwrap_or(5.0)
            })
        })?;
        Some(largest(own).max(given) + largest(border))
    }

    fn margin(&self, around: &Around) -> Option<f64> {
        let given = match self.value().name() {
            "blockquote" | "figure" => 80.0,
            "dd" => 40.0,
            "body" => 16.0,
            _ => 0.0,
        };
        let one = |property: &str| {
            self.read(property, |value| {
                if value == "auto" {
                    Some(0.0)
                } else {
                    around.pixels(value)
                }
            })
            .map(largest)
        };
        let both = |property: &str| {
            self.read(property, |value| around.both_sides(value))
                .map(largest)
        };
        let inline = self.read("margin-inline", |value| {
            value
                .split_whitespace()
                .map(|part| around.both_sides(part))
                .sum()
        })?;
        let indent = self.read("text-indent", |value| {
            Some(around.pixels(value).unwrap_or_default())
        })?;
        let own = both("margin")?
            + one("margin-left")?
            + one("margin-right")?
            + one("margin-inline-start")?
            + one("margin-inline-end")?
            + largest(inline)
            + largest(indent);
        Some(own.max(given))
    }

    fn holds_its_padding(&self) -> bool {
        self.always("box-sizing") && self.values("box-sizing").all(|value| value == "border-box")
    }

    fn sizes(&self, properties: [&str; 2], around: &Around) -> Option<Vec<f64>> {
        let mut found = Vec::new();
        for property in properties {
            for value in self.values(property) {
                if !["auto", "none", "initial", "unset"].contains(&value) {
                    found.push(around.pixels(value)?);
                }
            }
        }
        Some(found)
    }

    fn limit(&self, around: &Around) -> Option<f64> {
        let limits = ["max-width", "max-inline-size"];
        let given = |property: &&str| {
            self.always(property) && self.values(property).all(|value| value != "none")
        };
        if !limits.iter().any(given) {
            return Some(f64::INFINITY);
        }
        self.sizes(limits, around).map(largest)
    }

    fn text(&self, around: &Around) -> Option<Around> {
        let mut own = Around {
            size: self.text_size(around)?,
            lines: self.lines(around),
            breaks: self.breaks(around),
            ..*around
        };
        own.capitals |= self.values("text-transform").any(|value| value != "none");
        let spacing = self.read("letter-spacing", |value| {
            Some(if value == "normal" || value.starts_with('-') {
                0.0
            } else {
                own.pixels(value)?
            })
        })?;
        own.spacing = largest(spacing).max(around.spacing);
        Some(own)
    }

    fn inner(&self, around: &Around, small: bool) -> Option<Around> {
        let mut own = self.text(around)?;
        if self.value().name() == "html" {
            own.root = own.size.max(16.0);
        }
        let mut inner = own;
        inner.depth += 1;
        let padding = self.padding(&own)?;
        let margin = self.margin(&own)?;
        if small {
            inner.room -= padding + margin;
            return Some(inner);
        }
        let extra = if self.holds_its_padding() {
            0.0
        } else {
            padding
        };
        let limit = self.limit(&own)?;
        let widths = self.sizes(["width", "inline-size"], &own)?;
        let least = self.sizes(["min-width", "min-inline-size"], &own)?;
        let widest = largest(widths.iter().copied()).min(limit);
        let widest = widest.max(largest(least));
        let given = self.attr("width").map(|width| match width.trim() {
            width if width.ends_with('%') => width
                .trim_end_matches('%')
                .parse::<f64>()
                .is_ok_and(|part| part <= 100.0),
            width => number(width).is_some_and(|width| width <= around.room),
        });
        if widest > 0.0 && widest + extra + margin > around.room || given == Some(false) {
            return None;
        }
        let limits = self.sizes(["max-width", "max-inline-size"], &own)?;
        inner.room = widths
            .into_iter()
            .chain(limits)
            .map(|width| width - (padding - extra))
            .fold(around.room - padding - margin, f64::min);
        inner.block = inner.room;
        Some(inner)
    }
}

impl Walk<'_> {
    fn natural(&self, element: &Seen<'_>, around: &Around) -> Option<f64> {
        let given = |name: &str| {
            element
                .attr(name)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| {
                    value.strip_suffix('%').map_or_else(
                        || number(value),
                        |part| Some(number(part)? * around.block / 100.0),
                    )
                })
        };
        let count = |name: &str| {
            element
                .attr(name)
                .map_or(Some(20.0), number)
                .map(|count| (count + 4.0) * around.letter('x'))
        };
        match element.value().name() {
            "img" => {
                let picked = element.attr("srcset").is_some()
                    || element
                        .parent()
                        .and_then(ElementRef::wrap)
                        .is_some_and(|parent| parent.value().name() == "picture");
                let size = (self.picture)(element).filter(|_| !picked);
                let own = match given("width") {
                    Some(width) => width?,
                    None => f64::from(size?.width),
                };
                let mut heights = element.sizes(["height", "block-size"], around)?;
                heights.extend(given("height").flatten());
                let grown = heights
                    .into_iter()
                    .filter(|_| given("width").is_none())
                    .map(|height| {
                        size.map_or(f64::INFINITY, |size| {
                            height * f64::from(size.width) / f64::from(size.height)
                        })
                    });
                Some(largest(grown).max(own))
            }
            "svg" => given("width").unwrap_or_else(|| Some(around.block.max(300.0))),
            "select" => Some(
                largest(
                    element
                        .descendants()
                        .filter_map(ElementRef::wrap)
                        .filter(|part| matches!(part.value().name(), "option" | "optgroup"))
                        .map(|option| {
                            around.letters(&option.text().collect::<String>())
                                + around.letters(option.attr("label").unwrap_or_default())
                        }),
                ) + 60.0,
            ),
            "textarea" => count("cols"),
            "input" => match element
                .attr("type")
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
                .as_str()
            {
                "hidden" => Some(0.0),
                "checkbox" | "radio" => Some(30.0),
                "button" | "reset" | "submit" => {
                    Some(around.letters(element.attr("value").unwrap_or("Submit")) + 30.0)
                }
                "image" => None,
                _ => count("size"),
            },
            "meter" | "progress" => Some(10.0 * around.size),
            _ => None,
        }
    }

    fn object(&mut self, element: &Seen<'_>, around: &Around) -> Option<bool> {
        let text = &element.text(around)?;
        let mut extra = element.margin(text)?;
        let mut widths = element.sizes(["width", "inline-size"], text)?;
        let settled = ["width", "inline-size"].iter().any(|property| {
            element.always(property) && element.values(property).all(|value| value != "auto")
        });
        if !(settled && element.holds_its_padding()) {
            extra += element.padding(text)?;
        }
        if !settled {
            widths.push(match element.limit(text)? {
                limit if limit <= text.room => {
                    self.natural(element, text).unwrap_or(limit).min(limit)
                }
                _ => self.natural(element, text)?,
            });
        }
        let least = largest(element.sizes(["min-width", "min-inline-size"], text)?);
        let own = largest(widths).min(element.limit(text)?).max(least) + extra;
        if around.lines == Lines::Wrap {
            self.line = 0.0;
            return Some(own <= around.room);
        }
        self.line += own;
        Some(self.line <= around.room)
    }

    fn words(&mut self, text: &str, around: &Around) -> bool {
        let mut spaced = false;
        text.chars().all(|c| {
            let gap = is_a_gap(c);
            let again = gap && spaced;
            spaced = gap;
            match around.lines {
                Lines::Wrap if gap => self.line = 0.0,
                Lines::Wrap if is_wide(c) => self.line = around.letter(c),
                Lines::Kept if c == '\n' => self.line = 0.0,
                Lines::One if again => {}
                _ => self.line += around.letter(if gap && c != '\t' { ' ' } else { c }),
            }
            self.line <= around.room || around.breaks && around.lines == Lines::Wrap
        })
    }

    fn fits(&mut self, element: ElementRef<'_>, around: &Around) -> Option<bool> {
        let element = &Seen {
            given: self.styles.given_on_a_phone(&element),
            element,
        };
        let name = element.value().name();
        if UNSEEN.contains(&name) {
            return Some(true);
        }
        if around.depth > DEEPEST || !element.stays() {
            return Some(false);
        }
        match name {
            "br" => {
                self.line = 0.0;
                return Some(true);
            }
            "wbr" => {
                if around.lines == Lines::Wrap {
                    self.line = 0.0;
                }
                return Some(true);
            }
            "img" | "input" | "meter" | "progress" | "select" | "svg" | "textarea" => {
                return self.object(element, around);
            }
            _ => {}
        }
        let small = SMALL.contains(&name) || SMALLER.contains(&name);
        if !small && !BOXES.contains(&name) {
            return Some(false);
        }
        let display: Vec<&str> = element.values("display").collect();
        let flows = |value: &&str| matches!(*value, "inline" | "contents");
        let small = if display.is_empty() {
            small
        } else {
            display.iter().any(flows) || small && !element.always("display")
        };
        let boxed = display.contains(&"inline-block") || name == "button";
        let apart = !(small || boxed && around.lines != Lines::Wrap);
        let inner = element.inner(around, small)?;
        if apart {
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
                return Some(false);
            }
        }
        if apart {
            self.line = 0.0;
        }
        Some(inner.room >= 0.0)
    }
}

pub(crate) fn fits_a_phone(
    styles: &Styles,
    page: ElementRef<'_>,
    picture: &dyn Fn(&ElementRef<'_>) -> Option<ImageSize>,
) -> bool {
    let around = Around {
        room: PHONE,
        block: PHONE,
        size: 16.0,
        root: 16.0,
        spacing: 0.0,
        lines: Lines::Wrap,
        breaks: false,
        capitals: false,
        depth: 0,
    };
    let mut walk = Walk {
        styles,
        picture,
        line: 0.0,
    };
    !styles.unclear(&READ) && !styles.draws(&DRAWN) && walk.fits(page, &around) == Some(true)
}
