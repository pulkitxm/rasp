use std::ops::Range;

use crate::options::CssVariant;

const LONGEST_LIST: usize = 2_000;
const MATH_FUNCTIONS: [&str; 22] = [
    "calc",
    "min",
    "max",
    "clamp",
    "round",
    "mod",
    "rem",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "atan2",
    "pow",
    "sqrt",
    "hypot",
    "log",
    "exp",
    "abs",
    "sign",
    "calc-size",
];

pub fn mask_unread_words(source: &str, variant: CssVariant) -> Option<String> {
    let words: Vec<Range<usize>> = match variant {
        CssVariant::Scss => source
            .match_indices(['(', '%', '$'])
            .filter_map(|(at, found)| match found {
                "(" => interpolated_call(source, at),
                "%" => listed_step(source, at),
                _ => signed_variable(source, at),
            })
            .collect(),
        CssVariant::Less => source
            .match_indices(['[', '%', '~'])
            .filter_map(|(at, found)| match found {
                "[" => numbered_lookup(source, at),
                "%" => interpolated_step(source, at),
                _ => escaped_query(source, at),
            })
            .collect(),
        CssVariant::Css => Vec::new(),
    };
    if words.is_empty() {
        return None;
    }
    let mut masked = source.to_owned();
    for word in words {
        let name = "_".repeat(word.len());
        let is_escaped_string = source[word.start..].starts_with('~');
        masked.replace_range(word.clone(), &name);
        if is_escaped_string {
            masked.replace_range(word.start..=word.start, "@");
        }
    }
    Some(masked)
}

fn interpolated_call(source: &str, open: usize) -> Option<Range<usize>> {
    if !source[..open].ends_with('}') {
        return None;
    }
    let mut depth = 0_usize;
    let mut close = None;
    for (offset, byte) in source[open..].bytes().enumerate().take(LONGEST_LIST) {
        match byte {
            b'(' => depth += 1,
            b')' => {
                let outer = depth.checked_sub(1)?;
                depth = outer;
                if outer == 0 && close.is_none() {
                    close = Some(open + offset + 1);
                }
            }
            b'\n' if close.is_none() => return None,
            b';' | b'}' if depth == 0 && !is_in_interpolation(&source[open..open + offset]) => {
                return None;
            }
            b'{' if !source[..open + offset].ends_with('#') => break,
            _ => {}
        }
    }
    close.map(|close| open..close)
}

fn signed_variable(source: &str, dollar: usize) -> Option<Range<usize>> {
    let before = source[..dollar].strip_suffix(['-', '+'])?;
    let follows_name = !before.ends_with(|c: char| c.is_ascii_whitespace() || "(,*/".contains(c));
    if follows_name {
        return None;
    }
    let mut depth = 0_usize;
    for (offset, byte) in before.bytes().rev().enumerate().take(LONGEST_LIST) {
        match byte {
            b')' => depth += 1,
            b'(' if depth > 0 => depth -= 1,
            b'(' => {
                let outer = &before[..before.len() - offset - 1];
                let name = outer
                    .trim_end_matches(|c: char| c.is_ascii_alphanumeric() || "-_.$".contains(c));
                let name = &outer[name.len()..];
                if MATH_FUNCTIONS.iter().any(|math| math.eq_ignore_ascii_case(name)) {
                    return Some(dollar - 1..dollar + 1);
                }
                if !name.is_empty() {
                    return None;
                }
            }
            b';' | b'{' | b'}' => return None,
            _ => {}
        }
    }
    None
}

fn is_in_interpolation(before: &str) -> bool {
    before.rfind("#{").is_some_and(|open| !before[open..].contains('}'))
}

fn listed_step(source: &str, percent: usize) -> Option<Range<usize>> {
    if source[..percent].ends_with('`') {
        let after = &source[percent + 1..];
        return after
            .starts_with(|c: char| c.is_ascii_whitespace() || ",){;}/!".contains(c))
            .then_some(percent..percent + 1);
    }
    let number = number_start(source, percent);
    let start = source[..number].trim_ascii_end();
    let start = &start[start.floor_char_boundary(start.len().saturating_sub(LONGEST_LIST))..];
    let list = &start[start.rfind(['{', '}', ';', '/', '(', '"', '\'']).map_or(0, |at| at + 1)..];
    let first = list.trim_ascii_start().split([',', ' ', '\n', '\r', '\t']).next()?;
    (start.ends_with(',')
        && ["from", "to"].iter().any(|step| first.eq_ignore_ascii_case(step))
        && ends_step(source, percent))
    .then_some(number..percent + 1)
}

fn interpolated_step(source: &str, percent: usize) -> Option<Range<usize>> {
    let before = source[..percent].strip_suffix('}')?;
    let name = before.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || "-_".contains(c));
    (name.ends_with("@{") && ends_step(source, percent)).then_some(percent..percent + 1)
}

fn numbered_lookup(source: &str, open: usize) -> Option<Range<usize>> {
    let key = &source[open + 1..];
    let digits = key.bytes().take_while(u8::is_ascii_digit).count();
    let follows_value = source[..open]
        .ends_with(|c: char| c == ')' || c == '-' || c == '_' || c.is_ascii_alphanumeric());
    (digits > 0 && follows_value && key[digits..].starts_with(']'))
        .then_some(open + 1..open + 1 + digits)
}

fn escaped_query(source: &str, tilde: usize) -> Option<Range<usize>> {
    let before = &source[source.floor_char_boundary(tilde.saturating_sub(LONGEST_LIST))..tilde];
    let line = &before[before.rfind('\n').map_or(0, |at| at + 1)..];
    let string = &source[tilde + 1..];
    let quote = string.chars().next().filter(|quote| matches!(quote, '"' | '\''))?;
    let len =
        string[1..].find([quote, '\n']).filter(|&end| string[1 + end..].starts_with(quote))?;
    let rule = line.rfind("@media ").or_else(|| line.rfind("@container "))?;
    let is_in_block =
        line[rule..].match_indices('{').any(|(at, _)| !line[..rule + at].ends_with('@'));
    (!is_in_block).then_some(tilde..tilde + len + 3)
}

fn number_start(source: &str, end: usize) -> usize {
    source[..end].trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').len()
}

fn ends_step(source: &str, percent: usize) -> bool {
    source[percent + 1..].trim_ascii_start().starts_with([',', '{'])
}
