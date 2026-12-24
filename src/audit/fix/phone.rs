use scraper::ElementRef;

use super::styles::Styles;

const LETTER: f64 = 8.0;
const ROOM: f64 = 360.0;
const PADDING: f64 = 10.0;
const FIELD: f64 = 170.0;
const CONTROLS: f64 = 40.0;

fn letters(text: &str) -> f64 {
    let count: usize = text.chars().map(|c| if c == '\t' { 8 } else { 1 }).sum();
    u32::try_from(count).map_or(f64::INFINITY, |count| LETTER * f64::from(count))
}

fn longest<'a>(parts: impl Iterator<Item = &'a str>) -> f64 {
    parts.map(letters).fold(0.0, f64::max)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || c == '-' || !c.is_ascii())
}

fn has(styles: &Styles, element: &ElementRef<'_>, property: &str, known: &[&str]) -> bool {
    styles
        .on_a_phone(element, property)
        .iter()
        .any(|value| value.split([' ', '!']).any(|part| known.contains(&part)))
}

fn narrowest(styles: &Styles, element: &ElementRef<'_>) -> f64 {
    if has(styles, element, "display", &["none"]) {
        return 0.0;
    }
    let field = matches!(element.value().name(), "input" | "select" | "textarea");
    let text = if field {
        FIELD
    } else if has(styles, element, "white-space", &["nowrap"]) {
        let text: String = element.text().collect();
        letters(text.trim())
    } else {
        element
            .text()
            .map(|text| longest(words(text)))
            .fold(0.0, f64::max)
    };
    element
        .attr("width")
        .and_then(|width| width.trim_end_matches("px").parse().ok())
        .map_or(text, |width: f64| width.max(text))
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

fn own_width(styles: &Styles, element: &ElementRef<'_>) -> f64 {
    let count = |name: &str| {
        element
            .attr(name)
            .and_then(|count| count.trim().parse::<u32>().ok())
            .map_or(0.0, |count| LETTER * f64::from(count))
    };
    match element.value().name() {
        "head" | "script" | "style" | "template" | "title" | "noscript" => 0.0,
        "tr" => row(styles, element),
        "input" => count("size"),
        "textarea" => count("cols"),
        "option" => {
            let text: String = element.text().collect();
            letters(text.trim()) + CONTROLS
        }
        "pre"
            if !has(
                styles,
                element,
                "white-space",
                &["break-spaces", "normal", "pre-line", "pre-wrap"],
            ) =>
        {
            let text: String = element.text().collect();
            longest(text.lines())
        }
        _ if has(styles, element, "white-space", &["nowrap"]) => narrowest(styles, element),
        _ if is_a_row(styles, element) => row(styles, element),
        _ => {
            let breaks = ["overflow-wrap", "word-break", "word-wrap"]
                .iter()
                .any(|property| {
                    let anywhere = ["anywhere", "break-all", "break-word"];
                    element
                        .ancestors()
                        .filter_map(ElementRef::wrap)
                        .chain([*element])
                        .any(|around| has(styles, &around, property, &anywhere))
                });
            let own = element
                .children()
                .filter_map(|child| child.value().as_text().map(|text| longest(words(text))))
                .fold(0.0, f64::max);
            if breaks { 0.0 } else { own }
        }
    }
}

pub(crate) fn needs_more_room(styles: &Styles, element: &ElementRef<'_>) -> bool {
    own_width(styles, element) > ROOM
        && !std::iter::once(*element)
            .chain(element.ancestors().filter_map(ElementRef::wrap))
            .any(|around| {
                has(styles, &around, "display", &["none"])
                    || ["overflow", "overflow-x"].iter().any(|property| {
                        let cut = ["auto", "clip", "hidden", "scroll"];
                        has(styles, &around, property, &cut)
                    })
            })
}
