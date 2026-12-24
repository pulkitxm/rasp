use std::ops::Range;

use serde_yaml_ng::Value;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FloatLiteralExprSyntax, IntegerLiteralExprSyntax, TokenSyntax};

pub const RULE: Rule = Rule::warning("number_separator", check).opt_in();

const MISSING: &str = "Underscores should be used as thousand separators";
const MISPLACED: &str =
    "Underscore(s) used as thousand separator(s) should be added after every 3 digits only";

struct Limits {
    integral: usize,
    fraction: Option<usize>,
    excluded: Vec<Range<f64>>,
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let limits = Limits {
        integral: options.usize("minimum_length").unwrap_or(0),
        fraction: options.usize("minimum_fraction_length"),
        excluded: excluded(options),
    };
    let integers = file
        .nodes::<IntegerLiteralExprSyntax<'_>>()
        .map(IntegerLiteralExprSyntax::literal);
    let floats = file
        .nodes::<FloatLiteralExprSyntax<'_>>()
        .map(FloatLiteralExprSyntax::literal);
    for literal in integers.chain(floats) {
        check_literal(literal, &limits, report);
    }
}

fn excluded(options: &Options) -> Vec<Range<f64>> {
    let Some(value) = options.get("exclude_ranges") else {
        return Vec::new();
    };
    let single = std::slice::from_ref(value);
    let ranges = value.as_sequence().map_or(single, Vec::as_slice);
    let bound = |range: &Value, name| {
        let bound = range.get(name)?;
        bound.is_f64().then(|| bound.as_f64())?
    };
    let ranges: Option<Vec<_>> = ranges
        .iter()
        .map(|range| Some(bound(range, "min")?..bound(range, "max")?))
        .collect();
    ranges.unwrap_or_else(|| {
        options.reject("exclude_ranges");
        Vec::new()
    })
}

fn check_literal(literal: TokenSyntax<'_>, limits: &Limits, report: &mut Report<'_, '_>) {
    let text = literal.text();
    if text.starts_with("0x") || text.starts_with("0o") || text.starts_with("0b") {
        return;
    }
    let digits = text.split(['e', 'E']).next().unwrap_or(text);
    let expected = limits.grouped(digits);
    if expected == digits || limits.excludes(text) {
        return;
    }
    let position = literal.start_position();
    let is_misplaced = text.contains('_');
    report.at(position, if is_misplaced { MISPLACED } else { MISSING });
    report.edit(position, position..position + digits.len(), expected);
}

impl Limits {
    fn excludes(&self, text: &str) -> bool {
        !self.excluded.is_empty()
            && text
                .replace('_', "")
                .parse()
                .is_ok_and(|number| self.excluded.iter().any(|range| range.contains(&number)))
    }

    fn grouped(&self, digits: &str) -> String {
        let (integral, fraction) = match digits.split_once('.') {
            Some((integral, fraction)) => (integral, Some(fraction)),
            None => (digits, None),
        };
        let mut number = integral.replace('_', "");
        if number.len() >= self.integral {
            number = group(&number, number.len() % 3);
        }
        if let Some(fraction) = fraction {
            let fraction = fraction.replace('_', "");
            number.push('.');
            if self.fraction.is_some_and(|limit| fraction.len() >= limit) {
                number.push_str(&group(&fraction, 0));
            } else {
                number.push_str(&fraction);
            }
        }
        number
    }
}

fn group(digits: &str, first: usize) -> String {
    let mut grouped = String::with_capacity(digits.len() + digits.len().div_euclid(3) + 1);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && index % 3 == first {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::{fixed, fixed_with};

    const RULE: &str = "number_separator";

    #[test]
    fn exponents_and_leading_zeros_keep_their_digits() {
        assert_eq!(
            fixed(RULE, "a(1000.12_34e5000, 0001, 12_34)"),
            "a(1_000.1234e5000, 0_001, 1_234)"
        );
    }

    #[test]
    fn short_numbers_have_no_separator() {
        let options = "{minimum_length: 5, minimum_fraction_length: 4}";
        assert_eq!(
            fixed_with(RULE, options, "a(1_234, 12345.678, 1.6_78, 1.6789)"),
            "a(1234, 12_345.678, 1.678, 1.678_9)"
        );
    }

    #[test]
    fn a_range_does_not_contain_its_end() {
        let options = "{exclude_ranges: [{min: 1000.0, max: 2000.0}]}";
        assert_marked(RULE, options, "a(1000, -1999, ↓2000, 1.5e3, 1500e0)");
    }

    #[test]
    fn a_range_of_integers_is_invalid() {
        let options = "{exclude_ranges: [{min: 1000, max: 2000.0}]}";
        assert_marked(RULE, options, "a(↓1000, ↓2000)");
    }
}
