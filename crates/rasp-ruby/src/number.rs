use crate::ast::parse_int;
use crate::config::Value;

#[must_use]
pub const fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn fraction(digits: &str) -> Option<String> {
    let Some((whole, decimals)) = digits.split_once('.') else {
        return Some(format!("{}/1", parse_int(digits)?));
    };
    let decimals = decimals.replace('_', "");
    let numerator: i128 = format!("{}{decimals}", whole.replace('_', ""))
        .parse()
        .ok()?;
    let denominator = 10_i128.checked_pow(u32::try_from(decimals.len()).ok()?)?;
    let divisor = gcd(numerator, denominator);
    Some(format!("{}/{}", numerator / divisor, denominator / divisor))
}

fn split_sign(literal: &str) -> (&str, &str) {
    literal.strip_prefix('-').map_or_else(
        || ("", literal.strip_prefix('+').unwrap_or(literal)),
        |digits| ("-", digits),
    )
}

pub fn rational(literal: &str) -> String {
    let (sign, literal) = split_sign(literal);
    let digits = literal.strip_suffix('r').unwrap_or(literal);
    let value = fraction(digits).unwrap_or_else(|| digits.replace('_', ""));
    let sign = if value.starts_with("0/") { "" } else { sign };
    format!("({sign}{value})")
}

pub fn complex(literal: &str) -> String {
    let (sign, literal) = split_sign(literal);
    let digits = literal.strip_suffix('i').unwrap_or(literal);
    let value = if digits.ends_with('r') {
        format!("{}*", rational(digits))
    } else if let Some(number) = parse_int(digits) {
        number.to_string()
    } else {
        let digits = digits.replace('_', "");
        digits
            .parse()
            .map_or(digits, |number| Value::Float(number).to_string())
    };
    let sign = if sign.is_empty() || value == "0" {
        '+'
    } else {
        '-'
    };
    format!("(0{sign}{value}i)")
}
