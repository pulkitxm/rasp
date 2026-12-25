/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Number {
    pub base: u32,
    pub is_float: bool,
    pub has_separators: bool,
    pub exponent_base: u32,
    pub prefix: usize,
    pub suffix: usize,
    pub(super) exponent: usize,
    pub(super) problem: Option<Problem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Problem {
    MissingDigits,
    ExtraPoint(usize),
    FractionalExponent(usize),
    BadDigit(usize),
    Unexpected,
}

struct Shape<'a> {
    digits: &'a str,
    base: u32,
    prefix: usize,
    legacy_octal: bool,
}

impl Number {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.problem.is_none()
    }

    #[must_use]
    pub fn parse(text: &str) -> Self {
        let Shape {
            digits,
            base,
            prefix,
            legacy_octal,
        } = split_prefix(text);
        let (exponent_base, letter) = exponent(digits);
        let (suffix_base, tail) = match letter {
            Some(at) => (10, digits.get(at + 1..).unwrap_or_default()),
            None => (base, digits),
        };
        let suffix = tail
            .find(|c: char| !matches!(c, '_' | '.' | '+' | '-') && !c.is_digit(suffix_base))
            .and_then(|at| tail.get(at..))
            .filter(|suffix| matches!(*suffix, "u" | "U"))
            .map_or(0, str::len);
        let digits = digits
            .get(..digits.len().saturating_sub(suffix))
            .unwrap_or_default();
        let mut number = Self {
            base,
            is_float: false,
            has_separators: digits.contains('_'),
            exponent_base,
            prefix,
            suffix,
            exponent: letter.map_or(0, |at| digits.len().saturating_sub(at + suffix)),
            problem: None,
        };
        if prefix != 0 && digits.is_empty() {
            number.problem = Some(Problem::MissingDigits);
            return number;
        }
        if digits.chars().all(|c| c == '_' || c.is_digit(base)) {
            return number;
        }
        if legacy_octal && !is_octal_like(digits) {
            number.base = 10;
            number.prefix = 0;
        }
        number.is_float = digits.contains(['.', '-']) || (number.base == 16 && exponent_base == 2);
        let valid = match number.base {
            10 => is_real(digits, 10, &['e', 'E', 'p', 'P']),
            16 => is_real(digits, 16, &['p', 'P']),
            _ => false,
        };
        if !valid {
            number.problem = Some(number.explain(text));
        }
        number
    }

    fn explain(&self, text: &str) -> Problem {
        let mantissa_end = text.len().saturating_sub(self.suffix + self.exponent);
        let mantissa = text.get(self.prefix..mantissa_end).unwrap_or_default();
        if self.prefix != 0 && mantissa.is_empty() {
            return Problem::MissingDigits;
        }
        let mut points = mantissa.match_indices('.').map(|(at, _)| at);
        if let (Some(_), Some(second)) = (points.next(), points.next()) {
            return Problem::ExtraPoint(self.prefix + second);
        }
        let exponent_end = text.len().saturating_sub(self.suffix);
        let exponent_start = if self.exponent == 0 {
            exponent_end
        } else {
            exponent_end.saturating_sub(self.exponent) + 1
        };
        let exponent = text.get(exponent_start..exponent_end).unwrap_or_default();
        if let Some(point) = exponent.find('.') {
            let after = usize::from(point + 1 < exponent.len());
            return Problem::FractionalExponent(exponent_start + point + after);
        }
        let bad = |digits: &str| {
            digits.find(|c: char| !matches!(c, '_' | '-' | '+' | '.') && !c.is_digit(self.base))
        };
        bad(mantissa)
            .map(|at| self.prefix + at)
            .or_else(|| bad(exponent).map(|at| exponent_start + at))
            .map_or(Problem::Unexpected, Problem::BadDigit)
    }
}

fn split_prefix(text: &str) -> Shape<'_> {
    let base = match text.get(..2) {
        Some("0b" | "0B") => 2,
        Some("0o" | "0O") => 8,
        Some("0x" | "0X") => 16,
        _ => 10,
    };
    if base != 10 {
        return Shape {
            digits: text.get(2..).unwrap_or_default(),
            base,
            prefix: 2,
            legacy_octal: false,
        };
    }
    let legacy_octal = text.len() >= 2 && text.starts_with('0') && is_octal_like(text);
    Shape {
        digits: text,
        base: if legacy_octal { 8 } else { 10 },
        prefix: usize::from(legacy_octal),
        legacy_octal,
    }
}

fn is_octal_like(digits: &str) -> bool {
    !digits.is_empty()
        && digits
            .bytes()
            .all(|b| b == b'_' || (b.is_ascii_hexdigit() && !matches!(b, b'e' | b'E')))
}

fn exponent(digits: &str) -> (u32, Option<usize>) {
    if let Some(at) = digits.find(['p', 'P']) {
        return (2, Some(at));
    }
    if let Some(at) = digits.find(['e', 'E']) {
        return (10, Some(at));
    }
    (1, None)
}

fn is_block(digits: &str, base: u32) -> bool {
    let digit = |c: char| c.is_digit(base);
    !digits.is_empty()
        && digits.starts_with(digit)
        && digits.ends_with(digit)
        && digits.chars().all(|c| c == '_' || digit(c))
}

fn is_real(digits: &str, base: u32, letters: &[char]) -> bool {
    let (mantissa, exponent) = match digits.find(letters) {
        Some(at) => (digits.get(..at).unwrap_or_default(), digits.get(at + 1..)),
        None => (digits, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let part = |part: &str| part.is_empty() || is_block(part, base);
    let signed = |exponent: &str| {
        let unsigned = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        is_block(unsigned, 10) && (unsigned.len() == exponent.len() || !unsigned.contains('_'))
    };
    !(whole.is_empty() && fraction.is_empty())
        && part(whole)
        && part(fraction)
        && exponent.is_none_or(signed)
}
