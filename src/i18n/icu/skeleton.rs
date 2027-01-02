use serde_json::{Map, Value, json};

type Options = Map<String, Value>;
type Read<T> = Result<T, String>;

const NUMERIC: [&str; 2] = ["numeric", "2-digit"];
const MONTHS: [&str; 5] = ["numeric", "2-digit", "short", "long", "narrow"];

pub(super) const fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r' | ' ' | '\u{85}' | '\u{200e}' | '\u{200f}' | '\u{2028}' | '\u{2029}'
    )
}

fn put(options: &mut Options, name: &str, value: impl Into<Value>) {
    drop(options.insert(name.to_owned(), value.into()));
}

fn put_all(options: &mut Options, pairs: &[(&str, &str)]) {
    for (name, value) in pairs {
        put(options, name, *value);
    }
}

fn is_made_of(text: &str, wanted: char) -> bool {
    !text.is_empty() && text.chars().all(|c| c == wanted)
}

fn field(c: char) -> Option<(&'static str, usize)> {
    [
        ("Eec", 6),
        ("G", 5),
        ("Qq", 5),
        ("yYru", usize::MAX),
        ("U", 5),
        ("ML", 5),
        ("d", 2),
        ("D", 3),
        ("F", 1),
        ("abB", 5),
        ("hkHK", 2),
        ("w", 2),
        ("W", 1),
        ("m", 2),
        ("s", 2),
        ("zZOvVxX", 4),
    ]
    .into_iter()
    .find(|(letters, _)| letters.contains(c))
}

const fn width(length: usize) -> &'static str {
    match length {
        4 => "long",
        5 => "narrow",
        _ => "short",
    }
}

pub(super) fn date(skeleton: &str) -> Read<Value> {
    let skeleton = skeleton.replace('J', "H");
    let mut options = Options::new();
    let hours = skeleton.matches('j').count();
    if hours > 0 {
        let length = if hours.is_multiple_of(2) {
            "2-digit"
        } else {
            "numeric"
        };
        put(&mut options, "hour", length);
    }
    let mut rest = skeleton.as_str();
    while let Some(first) = rest.chars().next() {
        let Some((letters, most)) = field(first) else {
            rest = rest.get(first.len_utf8()..).unwrap_or("");
            continue;
        };
        let same = rest.chars().take_while(|c| letters.contains(*c));
        let length = same.take(most).count();
        rest = rest.get(length..).unwrap_or("");
        if rest.matches('\'').count().is_multiple_of(2) {
            date_field(&mut options, first, length)?;
        }
    }
    Ok(Value::Object(options))
}

fn date_field(options: &mut Options, letter: char, length: usize) -> Read<()> {
    let digits = NUMERIC.get(length - 1).copied().unwrap_or("numeric");
    let (name, value) = match letter {
        'G' => ("era", width(length)),
        'y' => ("year", if length == 2 { "2-digit" } else { "numeric" }),
        'M' | 'L' => (
            "month",
            MONTHS.get(length - 1).copied().unwrap_or("numeric"),
        ),
        'd' => ("day", digits),
        'E' => ("weekday", width(length)),
        'e' | 'c' if length > 3 => ("weekday", width(length)),
        'a' => {
            put(options, "hour12", true);
            return Ok(());
        }
        'h' | 'H' | 'k' | 'K' => {
            let cycle = match letter {
                'h' => "h12",
                'H' => "h23",
                'K' => "h11",
                _ => "h24",
            };
            put(options, "hourCycle", cycle);
            ("hour", digits)
        }
        'm' => ("minute", digits),
        's' => ("second", digits),
        'z' => ("timeZoneName", if length < 4 { "short" } else { "long" }),
        _ => return Err(format!("`{letter}` is not supported in a date skeleton")),
    };
    put(options, name, value);
    Ok(())
}

pub(super) fn number(skeleton: &str) -> Read<Value> {
    let mut options = Options::new();
    let stems = skeleton.split(is_space).filter(|stem| !stem.is_empty());
    let mut is_empty = true;
    for stem in stems {
        is_empty = false;
        let mut parts = stem.split('/');
        let name = parts.next().unwrap_or("");
        let given: Vec<&str> = parts.collect();
        if given.contains(&"") {
            return Err(format!("`{stem}` has an empty option"));
        }
        number_stem(&mut options, name, &given)?;
    }
    if is_empty {
        Err("the number skeleton is empty".to_owned())
    } else {
        Ok(Value::Object(options))
    }
}

fn number_stem(options: &mut Options, stem: &str, given: &[&str]) -> Read<()> {
    let first = given.first().copied();
    let simple: &[(&str, &str)] = match stem {
        "percent" | "%" => &[("style", "percent")],
        "compact-short" | "K" => &[("notation", "compact"), ("compactDisplay", "short")],
        "compact-long" | "KK" => &[("notation", "compact"), ("compactDisplay", "long")],
        "notation-simple" => &[("notation", "standard")],
        "unit-width-narrow" => &[
            ("currencyDisplay", "narrowSymbol"),
            ("unitDisplay", "narrow"),
        ],
        "unit-width-short" => &[("currencyDisplay", "code"), ("unitDisplay", "short")],
        "unit-width-full-name" => &[("currencyDisplay", "name"), ("unitDisplay", "long")],
        "unit-width-iso-code" => &[("currencyDisplay", "symbol")],
        "rounding-mode-floor" => &[("roundingMode", "floor")],
        "rounding-mode-ceiling" => &[("roundingMode", "ceil")],
        "rounding-mode-down" => &[("roundingMode", "trunc")],
        "rounding-mode-up" => &[("roundingMode", "expand")],
        "rounding-mode-half-even" => &[("roundingMode", "halfEven")],
        "rounding-mode-half-down" => &[("roundingMode", "halfTrunc")],
        "rounding-mode-half-up" => &[("roundingMode", "halfExpand")],
        _ => &[],
    };
    if !simple.is_empty() {
        put_all(options, simple);
        return Ok(());
    }
    match stem {
        "%x100" => {
            put(options, "style", "percent");
            put(options, "scale", 100);
        }
        "currency" => {
            put(options, "style", "currency");
            put_given(options, "currency", first);
        }
        "group-off" | ",_" => put(options, "useGrouping", false),
        "precision-integer" | "." => put(options, "maximumFractionDigits", 0),
        "measure-unit" => {
            let unit = first.ok_or("`measure-unit` needs a unit")?;
            let unit = unit.split_once('-').map_or(unit, |(_, unit)| unit);
            put(options, "style", "unit");
            put(options, "unit", unit);
        }
        "unit" => {
            put(options, "style", "unit");
            put_given(options, "unit", first);
        }
        "scientific" | "engineering" => {
            put(options, "notation", stem);
            for option in given {
                put_all(options, sign(option).unwrap_or_default());
            }
        }
        "scale" => match first.and_then(scale) {
            Some(scale) => put(options, "scale", scale),
            None => drop(options.shift_remove("scale")),
        },
        "integer-width" => {
            let [width] = given else {
                return Err("`integer-width` takes one option".to_owned());
            };
            let mut rest = *width;
            while let Some(at) = rest.find('0') {
                let (before, zeros) = rest.split_at(at);
                if !before.ends_with('*') {
                    return Err(format!("`integer-width/{width}` is not supported"));
                }
                rest = zeros.trim_start_matches('0');
                put(
                    options,
                    "minimumIntegerDigits",
                    zeros.len().saturating_sub(rest.len()),
                );
            }
        }
        _ if is_made_of(stem, '0') => put(options, "minimumIntegerDigits", stem.len()),
        _ => return precision(options, stem, given),
    }
    Ok(())
}

fn put_given(options: &mut Options, name: &str, given: Option<&str>) {
    match given {
        Some(given) => put(options, name, given),
        None => drop(options.shift_remove(name)),
    }
}

fn scale(text: &str) -> Option<Value> {
    let is_digit = |c: char| c.is_ascii_digit() || "+-.eE".contains(c);
    let end = text.find(|c| !is_digit(c)).unwrap_or(text.len());
    (1..=end).rev().find_map(|end| {
        let text = text.get(..end)?;
        let written = serde_json::from_str(text).ok().filter(Value::is_number);
        written.or_else(|| {
            let number = text.parse::<f64>().ok()?;
            number.is_finite().then(|| json!(number))
        })
    })
}

fn precision(options: &mut Options, stem: &str, given: &[&str]) -> Read<()> {
    if let Some((least, most)) = stem.strip_prefix('.').and_then(fraction) {
        for (name, digits) in [
            ("minimumFractionDigits", least),
            ("maximumFractionDigits", most),
        ] {
            if let Some(digits) = digits {
                put(options, name, digits);
            }
        }
        return match given {
            [] => Ok(()),
            ["w"] => {
                put(options, "trailingZeroDisplay", "stripIfInteger");
                Ok(())
            }
            [option] => significant(options, option),
            _ => Err(format!("`{stem}` takes one option")),
        };
    }
    if significant_shape(stem).is_some() {
        return significant(options, stem);
    }
    put_all(options, sign(stem).unwrap_or_default());
    exponent(options, stem)
}

fn fraction(text: &str) -> Option<(Option<usize>, Option<usize>)> {
    let zeros = text.chars().take_while(|c| *c == '0').count();
    let after = text.get(zeros..)?;
    match (zeros, after) {
        (0, _) => is_made_of(after, '#').then_some((None, Some(after.len()))),
        (_, "") => Some((Some(zeros), Some(zeros))),
        (_, "*") => Some((Some(zeros), None)),
        _ => is_made_of(after, '#').then(|| (Some(zeros), Some(zeros + after.len()))),
    }
}

fn significant_shape(text: &str) -> Option<(usize, &str)> {
    let least = text.chars().take_while(|c| *c == '@').count();
    let after = text.get(least..)?;
    let after = after.strip_suffix(['r', 's']).unwrap_or(after);
    (after.is_empty() || after == "+" || is_made_of(after, '#')).then_some((least, after))
}

fn significant(options: &mut Options, text: &str) -> Read<()> {
    if text.ends_with('r') {
        put(options, "roundingPriority", "morePrecision");
    } else if text.ends_with('s') {
        put(options, "roundingPriority", "lessPrecision");
    }
    let Some((least, after)) = significant_shape(text) else {
        return Ok(());
    };
    if least == 0 {
        return Err(format!("`{text}` needs an `@`"));
    }
    put(options, "minimumSignificantDigits", least);
    if after != "+" {
        put(options, "maximumSignificantDigits", least + after.len());
    }
    Ok(())
}

fn sign(text: &str) -> Option<&'static [(&'static str, &'static str)]> {
    Some(match text {
        "sign-auto" => &[("signDisplay", "auto")],
        "sign-accounting" | "()" => &[("currencySign", "accounting")],
        "sign-always" | "+!" => &[("signDisplay", "always")],
        "sign-accounting-always" | "()!" => {
            &[("signDisplay", "always"), ("currencySign", "accounting")]
        }
        "sign-except-zero" | "+?" => &[("signDisplay", "exceptZero")],
        "sign-accounting-except-zero" | "()?" => &[
            ("signDisplay", "exceptZero"),
            ("currencySign", "accounting"),
        ],
        "sign-never" | "+_" => &[("signDisplay", "never")],
        _ => return None,
    })
}

fn exponent(options: &mut Options, stem: &str) -> Read<()> {
    let (notation, after) = if let Some(after) = stem.strip_prefix("EE") {
        ("engineering", after)
    } else if let Some(after) = stem.strip_prefix('E') {
        ("scientific", after)
    } else {
        return Ok(());
    };
    put(options, "notation", notation);
    let mut zeros = after;
    for (mark, shown) in [("+!", "always"), ("+?", "exceptZero")] {
        if let Some(after) = after.strip_prefix(mark) {
            put(options, "signDisplay", shown);
            zeros = after;
        }
    }
    if !is_made_of(zeros, '0') {
        return Err(format!("`{stem}` needs a `0` for each digit"));
    }
    put(options, "minimumIntegerDigits", zeros.len());
    Ok(())
}
