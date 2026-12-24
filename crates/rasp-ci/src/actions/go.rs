use std::fmt::Write as _;
use std::sync::LazyLock;

pub(crate) fn sub(text: &str, start: usize, end: usize) -> &str {
    text.get(start..end).unwrap_or_default()
}

pub(crate) fn from(text: &str, start: usize) -> &str {
    text.get(start..).unwrap_or_default()
}

static PRINTABLE_CHANGES: LazyLock<Vec<u32>> = LazyLock::new(|| {
    include_str!("data/printable.txt")
        .lines()
        .filter_map(|line| u32::from_str_radix(line, 16).ok())
        .collect()
});

pub(crate) fn is_printable(c: char) -> bool {
    let code = u32::from(c);
    PRINTABLE_CHANGES.partition_point(|change| *change <= code) % 2 == 1
}

fn push_escaped(out: &mut String, c: char, delimiter: char) {
    match c {
        '\\' => out.push_str("\\\\"),
        _ if c == delimiter => {
            out.push('\\');
            out.push(c);
        }
        _ if is_printable(c) => out.push(c),
        '\u{7}' => out.push_str("\\a"),
        '\u{8}' => out.push_str("\\b"),
        '\u{c}' => out.push_str("\\f"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '\u{b}' => out.push_str("\\v"),
        _ => {
            let code = u32::from(c);
            let written = if code < 0x80 {
                write!(out, "\\x{code:02x}")
            } else if code < 0x1_0000 {
                write!(out, "\\u{code:04x}")
            } else {
                write!(out, "\\U{code:08x}")
            };
            debug_assert!(written.is_ok(), "writing to a string cannot fail");
        }
    }
}

pub(crate) fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        push_escaped(&mut out, c, '"');
    }
    out.push('"');
    out
}

pub(crate) fn quote_char(c: char) -> String {
    let mut out = String::from("'");
    push_escaped(&mut out, c, '\'');
    out.push('\'');
    out
}

pub(crate) fn quotes<S: AsRef<str>>(items: impl IntoIterator<Item = S>) -> String {
    let quoted: Vec<String> = items.into_iter().map(|s| quote(s.as_ref())).collect();
    quoted.join(", ")
}

pub(crate) fn sorted_quotes<S: AsRef<str> + Ord>(items: impl IntoIterator<Item = S>) -> String {
    let mut items: Vec<S> = items.into_iter().collect();
    items.sort();
    quotes(items)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumberFault {
    Syntax,
    Range,
}

impl NumberFault {
    pub(crate) fn describe(self, function: &str, text: &str) -> String {
        let reason = match self {
            Self::Syntax => "invalid syntax",
            Self::Range => "value out of range",
        };
        format!("strconv.{function}: parsing {}: {reason}", quote(text))
    }
}

fn underscores_ok(text: &str) -> bool {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let lower = digits.to_ascii_lowercase();
    let (rest, hex, mut previous) = ["0b", "0o", "0x"]
        .iter()
        .find_map(|prefix| {
            lower
                .strip_prefix(prefix)
                .map(|r| (r, *prefix == "0x", '0'))
        })
        .unwrap_or((&lower, false, '^'));
    for c in rest.chars() {
        let digit = c.is_ascii_digit() || (hex && c.is_ascii_hexdigit());
        previous = match (digit, c, previous) {
            (true, ..) => '0',
            (false, '_', '0') => '_',
            (false, '_', _) | (false, _, '_') => return false,
            _ => '!',
        };
    }
    previous != '_'
}

pub(crate) fn parse_unsigned(text: &str) -> Result<u64, NumberFault> {
    if text.is_empty() {
        return Err(NumberFault::Syntax);
    }
    let lower = text.to_ascii_lowercase();
    let prefixed = [("0x", 16), ("0b", 2), ("0o", 8)]
        .into_iter()
        .find_map(|(prefix, radix)| Some((lower.strip_prefix(prefix)?, radix)));
    let (digits, radix) = match prefixed {
        Some(found) => found,
        None if lower.len() > 1 && lower.starts_with('0') => (from(&lower, 1), 8),
        None => (lower.as_str(), 10),
    };
    if digits.contains('_') && !underscores_ok(text) {
        return Err(NumberFault::Syntax);
    }
    let digits: String = digits.chars().filter(|c| *c != '_').collect();
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return Err(NumberFault::Syntax);
    }
    u64::from_str_radix(&digits, radix).map_err(|_| NumberFault::Range)
}

pub(crate) fn parse_signed(text: &str, limit: u64) -> Result<i64, NumberFault> {
    let (negative, digits) = text.strip_prefix('-').map_or_else(
        || (false, text.strip_prefix('+').unwrap_or(text)),
        |rest| (true, rest),
    );
    let value = parse_unsigned(digits)?;
    let limit = if negative {
        limit
    } else {
        limit.saturating_sub(1)
    };
    if value > limit {
        return Err(NumberFault::Range);
    }
    let value = i64::try_from(value).unwrap_or(i64::MAX);
    Ok(if negative { -value } else { value })
}

pub(crate) fn atoi(text: &str) -> Result<i64, NumberFault> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(NumberFault::Syntax);
    }
    text.parse().map_err(|_| NumberFault::Range)
}

fn parse_hex_float(text: &str) -> Result<f64, NumberFault> {
    let lower = text.to_ascii_lowercase();
    let negative = lower.starts_with('-');
    let body = lower.strip_prefix(['+', '-']).unwrap_or(&lower);
    let body = body.strip_prefix("0x").ok_or(NumberFault::Syntax)?;
    if body.contains('_') && !underscores_ok(text) {
        return Err(NumberFault::Syntax);
    }
    let body = body.replace('_', "");
    let (mantissa, exponent) = body.split_once('p').ok_or(NumberFault::Syntax)?;
    let mut exponent = f64::from(exponent.parse::<i32>().map_err(|_| NumberFault::Syntax)?);
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty() && fraction.is_empty() {
        return Err(NumberFault::Syntax);
    }
    let mut value = 0.0_f64;
    for c in whole.chars().chain(fraction.chars()) {
        let digit = c.to_digit(16).ok_or(NumberFault::Syntax)?;
        value = value.mul_add(16.0, f64::from(digit));
    }
    for _ in fraction.chars() {
        exponent -= 4.0;
    }
    let value = value * exponent.exp2();
    if value.is_infinite() {
        return Err(NumberFault::Range);
    }
    Ok(if negative { -value } else { value })
}

pub(crate) fn parse_float(text: &str) -> Result<f64, NumberFault> {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if unsigned.starts_with("0x") || unsigned.starts_with("0X") {
        return parse_hex_float(text);
    }
    if text.contains('_') && !underscores_ok(text) {
        return Err(NumberFault::Syntax);
    }
    let digits = text.replace('_', "");
    let value: f64 = digits.parse().map_err(|_| NumberFault::Syntax)?;
    if unsigned.eq_ignore_ascii_case("nan") && unsigned.len() != text.len() {
        return Err(NumberFault::Syntax);
    }
    if value.is_infinite() && unsigned.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return Err(NumberFault::Range);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_follows_go() {
        assert_eq!(
            quote("a\"b\\\n\u{1b}é\u{200b}"),
            "\"a\\\"b\\\\\\n\\x1bé\\u200b\""
        );
        assert_eq!(quote("⚠\u{fe0f}"), "\"⚠\u{fe0f}\"");
        assert_eq!(quote_char('"'), "'\"'");
        assert_eq!(quote_char('\''), "'\\''");
    }

    #[test]
    fn floats_follow_go() {
        for text in [
            "1_000", "1.5_0", "1_0e1_0", "0x1_0p1", "0_1", "Inf", "nan", ".5", "5.",
        ] {
            assert!(parse_float(text).is_ok(), "{text}");
        }
        for text in [
            "1__0", "_1", "1_", "1._5", "1e_1", "0x1", "+nan", ".", "1e", "",
        ] {
            assert_eq!(parse_float(text), Err(NumberFault::Syntax), "{text}");
        }
        assert_eq!(parse_float("1e400"), Err(NumberFault::Range));
    }

    #[test]
    fn numbers_follow_go() {
        assert_eq!(parse_unsigned("0x1F"), Ok(31));
        assert_eq!(parse_unsigned("017"), Ok(15));
        assert_eq!(parse_unsigned("089"), Err(NumberFault::Syntax));
        assert_eq!(parse_signed("-5", 1 << 31), Ok(-5));
        assert_eq!(parse_signed("2147483648", 1 << 31), Err(NumberFault::Range));
        assert_eq!(parse_float("0x1p-2"), Ok(0.25));
        assert_eq!(parse_float("1e999"), Err(NumberFault::Range));
        assert_eq!(parse_float("3.10.1"), Err(NumberFault::Syntax));
        assert_eq!(atoi("1_000"), Err(NumberFault::Syntax));
    }
}
