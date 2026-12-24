use scraper::ElementRef;

use super::styles::Styles;

const LETTER: f64 = 8.0;
const ROOM: f64 = 360.0;
const PADDING: f64 = 10.0;
const FIELD: f64 = 170.0;
const CONTROLS: f64 = 40.0;
const MOST_PARTS: usize = 2_000;

const fn is_wide(c: char) -> bool {
    c >= '\u{2e80}'
}

fn letters(text: &str) -> f64 {
    text.chars()
        .map(|c| match c {
            '\t' => 8.0 * LETTER,
            c if is_wide(c) => 2.0 * LETTER,
            _ => LETTER,
        })
        .sum()
}

fn longest_word(text: &str) -> f64 {
    text.split(|c: char| c.is_whitespace() || c == '-' || is_wide(c))
        .map(letters)
        .fold(0.0, f64::max)
}

fn has(styles: &Styles, element: &ElementRef<'_>, property: &str, known: &[&str]) -> bool {
    styles
        .on_a_phone(element, property)
        .iter()
        .any(|value| value.split([' ', '!']).any(|part| known.contains(&part)))
}

fn is_unseen(element: &ElementRef<'_>) -> bool {
    matches!(
        element.value().name(),
        "datalist" | "head" | "noscript" | "script" | "style" | "template" | "title"
    ) || element.attr("hidden").is_some()
        || element
            .attr("type")
            .is_some_and(|kind| kind.eq_ignore_ascii_case("hidden"))
}

fn is_a_field(element: &ElementRef<'_>) -> bool {
    match element.value().name() {
        "select" | "textarea" => true,
        "input" => !element.attr("type").is_some_and(|kind| {
            let small = [
                "button", "checkbox", "hidden", "image", "radio", "reset", "submit",
            ];
            small
                .iter()
                .any(|known| kind.trim().eq_ignore_ascii_case(known))
        }),
        _ => false,
    }
}

fn text(element: &ElementRef<'_>) -> String {
    element.text().take(MOST_PARTS).collect()
}

fn narrowest(styles: &Styles, element: &ElementRef<'_>) -> f64 {
    if is_unseen(element) || has(styles, element, "display", &["none"]) {
        return 0.0;
    }
    let inside = if has(styles, element, "white-space", &["nowrap"]) {
        letters(text(element).trim())
    } else {
        element
            .descendants()
            .take(MOST_PARTS)
            .map(|part| {
                part.value()
                    .as_text()
                    .filter(|_| {
                        let around = part.parent().and_then(ElementRef::wrap);
                        !around.is_some_and(|around| is_unseen(&around))
                    })
                    .map(|text| longest_word(text))
                    .or_else(|| {
                        ElementRef::wrap(part)
                            .filter(is_a_field)
                            .filter(|field| styles.on_a_phone(field, "width").is_empty())
                            .map(|_| FIELD)
                    })
                    .unwrap_or_default()
            })
            .fold(0.0, f64::max)
    };
    element
        .attr("width")
        .and_then(|width| width.trim_end_matches("px").parse().ok())
        .map_or(inside, |width: f64| width.max(inside))
}

fn row(styles: &Styles, element: &ElementRef<'_>) -> f64 {
    element
        .children()
        .filter_map(ElementRef::wrap)
        .map(|part| narrowest(styles, &part))
        .filter(|width| *width > 0.0)
        .map(|width| width + PADDING)
        .sum()
}

fn is_a_row(styles: &Styles, element: &ElementRef<'_>) -> bool {
    has(styles, element, "display", &["flex", "inline-flex"])
        && !["flex-wrap", "flex-direction", "flex-flow"]
            .iter()
            .any(|property| {
                let other = ["wrap", "wrap-reverse", "column", "column-reverse"];
                has(styles, element, property, &other)
            })
}

fn field_width(element: &ElementRef<'_>) -> f64 {
    let count = |name: &str| {
        element
            .attr(name)
            .and_then(|count| count.trim().parse::<u32>().ok())
            .map_or(0.0, |count| LETTER * f64::from(count))
    };
    match element.value().name() {
        "input" => count("size"),
        "textarea" => count("cols"),
        _ => element
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(|part| part.value().name() == "option")
            .map(|option| letters(text(&option).trim()) + CONTROLS)
            .fold(0.0, f64::max),
    }
}

fn breaks_words(styles: &Styles, element: &ElementRef<'_>) -> bool {
    std::iter::once(*element)
        .chain(element.ancestors().filter_map(ElementRef::wrap))
        .any(|around| {
            ["overflow-wrap", "word-break", "word-wrap"]
                .iter()
                .any(|property| {
                    let anywhere = ["anywhere", "break-all", "break-word"];
                    has(styles, &around, property, &anywhere)
                })
        })
}

fn own_width(styles: &Styles, element: &ElementRef<'_>) -> f64 {
    let is_a_block = |element: &ElementRef<'_>| {
        let blocks = ["block", "contents", "flex", "grid", "inline-block"];
        has(styles, element, "display", &blocks)
    };
    match element.value().name() {
        "option" => 0.0,
        "tr" => {
            let mut cells = element.children().filter_map(ElementRef::wrap);
            if is_a_block(element) || cells.any(|cell| is_a_block(&cell)) {
                0.0
            } else {
                row(styles, element)
            }
        }
        "pre" => {
            let wraps = |element: &ElementRef<'_>| {
                let known = ["break-spaces", "normal", "pre-line", "pre-wrap"];
                has(styles, element, "white-space", &known)
            };
            let mut code = element.children().filter_map(ElementRef::wrap);
            if wraps(element) || code.any(|code| wraps(&code) || is_cut(styles, &code)) {
                0.0
            } else {
                text(element).lines().map(letters).fold(0.0, f64::max)
            }
        }
        _ if is_a_field(element) => {
            if styles.on_a_phone(element, "width").is_empty() {
                field_width(element)
            } else {
                0.0
            }
        }
        _ if has(styles, element, "white-space", &["nowrap"]) => narrowest(styles, element),
        _ if is_a_row(styles, element) => row(styles, element),
        name => {
            let own = element
                .children()
                .filter_map(|child| child.value().as_text().map(|text| longest_word(text)))
                .fold(0.0, f64::max);
            let own = match name {
                "h1" => own * 2.0,
                "h2" => own * 1.5,
                _ => own,
            };
            if own > ROOM && breaks_words(styles, element) {
                0.0
            } else {
                own
            }
        }
    }
}

fn is_cut(styles: &Styles, element: &ElementRef<'_>) -> bool {
    ["overflow", "overflow-x"].iter().any(|property| {
        let cut = ["auto", "clip", "hidden", "scroll"];
        has(styles, element, property, &cut)
    })
}

pub(crate) fn needs_more_room(styles: &Styles, element: &ElementRef<'_>) -> bool {
    own_width(styles, element) > ROOM
        && !std::iter::once(*element)
            .chain(element.ancestors().filter_map(ElementRef::wrap))
            .any(|around| {
                is_unseen(&around)
                    || is_cut(styles, &around)
                    || has(styles, &around, "display", &["none"])
            })
}
