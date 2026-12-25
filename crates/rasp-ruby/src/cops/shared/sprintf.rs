use crate::config::Value;
use crate::number::gcd;

crate::regexes! {
    INTEGER = r"\A\s*(?<sign>[+-]?)(?<digits>0[xX]\h+(?:_\h+)*|0[bB][01]+(?:_[01]+)*|0[oO][0-7]+(?:_[0-7]+)*|0[dD]\d+(?:_\d+)*|0(?:_?[0-7]+)*|[1-9]\d*(?:_\d+)*)\s*\z";
    FLOAT = r"\A\s*(?<number>[+-]?(?:\d+(?:_\d+)*)?(?:(?<=\d)|\.\d+(?:_\d+)*)(?:[eE][+-]?\d+(?:_\d+)*)?)\s*\z";
    HEX_FLOAT = r"\A\s*(?<sign>[+-]?)0[xX](?<whole>\h+)(?:(?:\.(?<decimals>\h+))?[pP](?<exponent>[+-]?\d+))?\s*\z";
    RATIONAL = r"\A(?<sign>[+-]?)(?<num>\d+(?:_\d+)*(?:\.\d+(?:_\d+)*)?)(?:/(?<den>\d+(?:_\d+)*(?:\.\d+(?:_\d+)*)?))?";
    COMPLEX = r"\A(?:(?<negative>-?)\+?(?<real>\d+(?:_\d+)*)(?=[+-]))?(?<sign>[+-]?)(?<imag>\d+(?:_\d+)*(?:\.\d+(?:_\d+)*)?(?:[eE][+-]?\d+(?:_\d+)*)?)i\z";
}

#[derive(Clone, Debug)]
pub enum Argument {
    Nil,
    Str(String),
    Sym(String),
    Int(String),
    Float(f64),
    Rational(i128, i128),
    Complex {
        text: String,
        integer: Option<String>,
    },
    Hash(Vec<(Option<String>, Self)>),
    Unprintable,
}

fn decimal(is_negative: bool, digits: &str) -> String {
    let digits = digits.replace('_', "");
    match digits.trim_start_matches('0') {
        "" => "0".to_owned(),
        digits if is_negative => format!("-{digits}"),
        digits => digits.to_owned(),
    }
}

fn ratio(text: &str) -> Option<(i128, i128)> {
    let text = text.replace('_', "");
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    let scale = 10_i128.checked_pow(u32::try_from(decimals.len()).ok()?)?;
    Some((format!("{whole}{decimals}").parse().ok()?, scale))
}

fn parse_integer(text: &str) -> Option<String> {
    let found = INTEGER.captures(text)?;
    Some(crate::ast::int_text(&format!(
        "{}{}",
        &found["sign"], &found["digits"]
    )))
}

fn parse_hex_float(text: &str) -> Option<f64> {
    let found = HEX_FLOAT.captures(text)?;
    let group = |name: &str| found.name(name).map_or("", |m| m.as_str());
    let decimals = group("decimals");
    let digits = format!("{}{decimals}", group("whole"));
    let mantissa = digits
        .chars()
        .filter_map(|c| c.to_digit(16))
        .fold(0.0, |value: f64, digit| value * 16.0 + f64::from(digit));
    let exponent: i32 = Some(group("exponent"))
        .filter(|text| !text.is_empty())
        .map_or(Some(0), |text| text.parse().ok())?;
    let shift = i32::try_from(decimals.len()).ok()?.checked_mul(4)?;
    let value = mantissa * 2_f64.powi(exponent.checked_sub(shift)?);
    Some(if &found["sign"] == "-" { -value } else { value })
}

fn parse_float(text: &str) -> Option<f64> {
    match FLOAT.captures(text) {
        Some(found) => found["number"].replace('_', "").parse().ok(),
        None => parse_hex_float(text),
    }
}

impl Argument {
    #[must_use]
    pub fn rational(source: &str) -> Option<Self> {
        let Some(found) = RATIONAL.captures(source) else {
            return Some(Self::Rational(0, 1));
        };
        let (num, num_scale) = ratio(&found["num"])?;
        let (den, den_scale) = found
            .name("den")
            .map_or(Some((1, 1)), |m| ratio(m.as_str()))?;
        let (num, den) = (num.checked_mul(den_scale)?, den.checked_mul(num_scale)?);
        if den == 0 {
            return None;
        }
        let divisor = gcd(num, den);
        let num = if &found["sign"] == "-" { -num } else { num };
        Some(Self::Rational(num / divisor, den / divisor))
    }

    #[must_use]
    pub fn complex(source: &str) -> Option<Self> {
        let found = COMPLEX.captures(source)?;
        let real = found.name("real").map_or_else(
            || "0".to_owned(),
            |real| decimal(&found["negative"] == "-", real.as_str()),
        );
        let imag = &found["imag"];
        let is_float = imag.contains(['.', 'e', 'E']);
        let imag = if is_float {
            Value::Float(imag.replace('_', "").parse().ok()?).to_string()
        } else {
            decimal(false, imag)
        };
        let is_real = imag == "0";
        let sign = if &found["sign"] == "-" && !is_real {
            '-'
        } else {
            '+'
        };
        Some(Self::Complex {
            text: format!("{real}{sign}{imag}i"),
            integer: is_real.then_some(real),
        })
    }

    #[must_use]
    pub fn text(&self) -> Option<String> {
        Some(match self {
            Self::Nil => String::new(),
            Self::Str(text) | Self::Sym(text) | Self::Int(text) | Self::Complex { text, .. } => {
                text.clone()
            }
            Self::Float(number) => Value::Float(*number).to_string(),
            Self::Rational(num, den) => format!("{num}/{den}"),
            Self::Hash(_) | Self::Unprintable => return None,
        })
    }

    #[must_use]
    pub fn integer(&self) -> Option<String> {
        match self {
            Self::Int(text) => Some(text.clone()),
            Self::Str(text) => parse_integer(text),
            Self::Float(number) if number.is_finite() => {
                let text = format!("{:.0}", number.trunc());
                Some(if text == "-0" { "0".to_owned() } else { text })
            }
            Self::Rational(num, den) => Some((num / den).to_string()),
            Self::Complex { integer, .. } => integer.clone(),
            _ => None,
        }
    }

    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "Ruby rounds to the nearest float too"
    )]
    pub fn float(&self) -> Option<f64> {
        match self {
            Self::Int(text) => text.parse().ok(),
            Self::Str(text) => parse_float(text),
            Self::Float(number) => Some(*number),
            Self::Rational(num, den) => Some(*num as f64 / *den as f64),
            Self::Complex { integer, .. } => integer.as_ref()?.parse().ok(),
            _ => None,
        }
    }
}

const SPACE: u8 = 1;
const SHARP: u8 = 1 << 1;
const PLUS: u8 = 1 << 2;
const MINUS: u8 = 1 << 3;
const ZERO: u8 = 1 << 4;
const WIDTH: u8 = 1 << 5;
const PRECISION: u8 = 1 << 6;
const DOT: u8 = 1 << 7;
const MAX_SIZE: usize = 1 << 20;

#[derive(Default)]
struct Spec<'v> {
    flags: u8,
    width: usize,
    precision: usize,
    value: Option<&'v Argument>,
    is_named: bool,
}

impl Spec<'_> {
    const fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    fn set_flag(&mut self, flag: u8) -> Option<()> {
        if self.has(WIDTH | DOT) {
            return None;
        }
        self.flags |= flag;
        Some(())
    }

    fn set_width(&mut self, width: i64) -> Option<()> {
        if self.has(WIDTH | DOT) {
            return None;
        }
        self.flags |= if width < 0 { WIDTH | MINUS } else { WIDTH };
        self.width = usize::try_from(width.unsigned_abs())
            .ok()
            .filter(|&width| width <= MAX_SIZE)?;
        Some(())
    }

    fn set_precision(&mut self, precision: i64) -> Option<()> {
        if precision < 0 {
            self.flags &= !PRECISION;
        }
        self.precision = usize::try_from(precision.max(0))
            .ok()
            .filter(|&precision| precision <= MAX_SIZE)?;
        Some(())
    }

    fn given_precision(&self) -> Option<usize> {
        self.has(PRECISION).then_some(self.precision)
    }

    const fn sign(&self, is_negative: bool) -> &'static str {
        if is_negative {
            "-"
        } else if self.has(PLUS) {
            "+"
        } else if self.has(SPACE) {
            " "
        } else {
            ""
        }
    }

    fn pad(&self, sign: &str, body: &str, has_zeros: bool) -> String {
        let length = sign.len() + body.chars().count();
        let fill = self.width.saturating_sub(length);
        if self.has(MINUS) {
            format!("{sign}{body}{}", " ".repeat(fill))
        } else if has_zeros {
            format!("{sign}{}{body}", "0".repeat(fill))
        } else {
            format!("{}{sign}{body}", " ".repeat(fill))
        }
    }

    fn string(&self, text: &str) -> String {
        let text: String = text
            .chars()
            .take(self.given_precision().unwrap_or(usize::MAX))
            .collect();
        self.pad("", &text, false)
    }

    fn integer(&self, text: &str) -> String {
        let digits = text.strip_prefix('-');
        let sign = self.sign(digits.is_some());
        let digits = digits.unwrap_or(text);
        let precision = self.given_precision();
        let body = match precision {
            Some(0) if digits == "0" => String::new(),
            _ => format!("{digits:0>0$}", precision.unwrap_or(0)),
        };
        self.pad(sign, &body, self.has(ZERO) && precision.is_none())
    }

    fn float(&self, value: &Argument) -> Option<String> {
        let precision = self.given_precision().unwrap_or(6);
        let (is_negative, body) = match value {
            Argument::Int(text) => {
                let digits = text.strip_prefix('-');
                (digits.is_some(), {
                    let digits = digits.unwrap_or(text);
                    if precision == 0 {
                        digits.to_owned()
                    } else {
                        format!("{digits}.{}", "0".repeat(precision))
                    }
                })
            }
            Argument::Rational(num, den) => (
                *num < 0,
                rounded_ratio(num.checked_abs()?, *den, precision)?,
            ),
            value => {
                let number = value.float()?;
                let is_negative = number.is_sign_negative();
                if number.is_infinite() {
                    return Some(self.pad(self.sign(is_negative), "Inf", false));
                }
                let dot = if self.has(SHARP) && precision == 0 {
                    "."
                } else {
                    ""
                };
                let digits = rounded_float(number.abs(), precision);
                (is_negative, format!("{digits}{dot}"))
            }
        };
        Some(self.pad(self.sign(is_negative), &body, self.has(ZERO)))
    }
}

const TENS: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];
const BIG_TENS: [f64; 5] = [1e16, 1e32, 1e64, 1e128, 1e256];
const MAX_QUICK_DIGITS: usize = 14;

fn power_of_ten(exponent: usize) -> (f64, f64) {
    let mut power = TENS[exponent & 15];
    let mut steps = 0.0;
    for (index, big) in BIG_TENS.iter().enumerate() {
        if exponent >> (4 + index) & 1 == 1 {
            power *= big;
            steps += 1.0;
        }
    }
    (power, steps)
}

fn rounded_float(number: f64, precision: usize) -> String {
    quick_digits(number, precision).map_or_else(
        || format!("{number:.precision$}"),
        |digits| {
            let mut text = format!("{digits:0>0$}", precision + 1);
            if precision > 0 {
                text.insert(text.len() - precision, '.');
            }
            text
        },
    )
}

fn quick_digits(number: f64, precision: usize) -> Option<u64> {
    if !number.is_normal() {
        return None;
    }
    let is_exact = (1.0..=TENS[22]).contains(&number);
    let mut exponent = if is_exact {
        i32::try_from(TENS.iter().rposition(|&power| power <= number)?).ok()?
    } else {
        estimated_exponent(number)
    };
    let digit_count = |exponent: i32| {
        usize::try_from(i32::try_from(precision).ok()?.checked_add(exponent + 1)?).ok()
    };
    if digit_count(exponent)? > MAX_QUICK_DIGITS {
        return None;
    }
    let (power, steps) = power_of_ten(usize::try_from(exponent.unsigned_abs()).ok()?);
    let mut error = 2.0 + steps;
    let mut rest = if exponent > 0 {
        number / power
    } else {
        number * power
    };
    if !is_exact && rest < 1.0 && digit_count(exponent)? > 0 {
        exponent -= 1;
        rest *= 10.0;
        error += 1.0;
    }
    let count = digit_count(exponent).filter(|&count| count > 0)?;
    let tolerance = (error * rest + 7.0) * f64::EPSILON * TENS[count - 1];
    let mut digits = 0;
    for _ in 1..count {
        digits = digits * 10 + take_digit(&mut rest);
        rest *= 10.0;
    }
    let last = take_digit(&mut rest);
    digits = digits * 10 + last;
    Some(if rest > 0.5 + tolerance {
        digits + 1
    } else if rest < 0.5 - tolerance || rest == 0.0 {
        digits
    } else {
        digits + (last & 1)
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the whole part is a single digit"
)]
fn take_digit(rest: &mut f64) -> u64 {
    let digit = rest.trunc();
    *rest -= digit;
    digit as u64
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the exponent of a float is small"
)]
fn estimated_exponent(number: f64) -> i32 {
    let bits = number.to_bits();
    let fraction = f64::from_bits(bits & (u64::MAX >> 12) | 1.0_f64.to_bits());
    let binary = ((bits >> 52) & 0x7ff) as f64 - 1023.0;
    ((fraction - 1.5) * 0.289_529_654_602_168
        + 0.176_091_259_055_8
        + binary * std::f64::consts::LOG10_2)
        .floor() as i32
}

fn rounded_ratio(num: i128, den: i128, precision: usize) -> Option<String> {
    let mut rest = num % den;
    let mut digits = (num / den).to_string().into_bytes();
    for _ in 0..precision {
        rest = rest.checked_mul(10)?;
        digits.push(b'0' + u8::try_from(rest / den).ok()?);
        rest %= den;
    }
    if rest + den / 2 >= den {
        let nines = digits.iter().rev().take_while(|&&d| d == b'9').count();
        let kept = digits.len() - nines;
        digits[kept..].fill(b'0');
        match digits[..kept].last_mut() {
            Some(digit) => *digit += 1,
            None => digits.insert(0, b'1'),
        }
    }
    let mut text = String::from_utf8(digits).ok()?;
    if precision > 0 {
        text.insert(text.len() - precision, '.');
    }
    Some(text)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Unnumbered,
    Numbered,
    Named,
}

struct Formatter<'v> {
    chars: Vec<char>,
    at: usize,
    arguments: &'v [Argument],
    order: Option<Order>,
    next: usize,
}

impl<'v> Formatter<'v> {
    fn current(&self) -> char {
        self.chars.get(self.at).copied().unwrap_or('\0')
    }

    fn set_order(&mut self, order: Order) -> Option<()> {
        (*self.order.get_or_insert(order) == order).then_some(())
    }

    fn next_argument(&mut self) -> Option<&'v Argument> {
        self.set_order(Order::Unnumbered)?;
        self.next += 1;
        self.arguments.get(self.next - 1)
    }

    fn numbered_argument(&mut self, number: i64) -> Option<&'v Argument> {
        self.set_order(Order::Numbered)?;
        self.arguments
            .get(usize::try_from(number).ok()?.checked_sub(1)?)
    }

    fn named_argument(&mut self) -> Option<&'v Argument> {
        let end = if self.current() == '<' { '>' } else { '}' };
        let length = self.chars[self.at..].iter().position(|&c| c == end)?;
        let name: String = self.chars[self.at + 1..self.at + length].iter().collect();
        self.at += length;
        self.set_order(Order::Named)?;
        let [Argument::Hash(pairs)] = self.arguments else {
            return None;
        };
        pairs
            .iter()
            .rfind(|(key, _)| key.as_deref() == Some(&name))
            .map(|(_, value)| value)
    }

    fn number(&mut self) -> Option<i64> {
        let mut number: i32 = 0;
        while let Some(digit) = self.current().to_digit(10) {
            number = number
                .checked_mul(10)?
                .checked_add(i32::try_from(digit).ok()?)?;
            self.at += 1;
        }
        (self.at < self.chars.len()).then_some(number.into())
    }

    fn asterisk(&mut self) -> Option<i64> {
        let start = self.at;
        self.at += 1;
        let number = self.number()?;
        let argument = if self.current() == '$' {
            self.numbered_argument(number)?
        } else {
            self.at = start;
            self.next_argument()?
        };
        self.at += 1;
        match argument {
            Argument::Str(_) => None,
            argument => argument.integer()?.parse::<i32>().ok().map(i64::from),
        }
    }

    fn argument(&mut self, spec: &Spec<'v>) -> Option<&'v Argument> {
        spec.value.or_else(|| self.next_argument())
    }

    fn sequence(&mut self) -> Option<String> {
        let mut spec = Spec::default();
        loop {
            match self.current() {
                ' ' => spec.set_flag(SPACE)?,
                '#' => spec.set_flag(SHARP)?,
                '+' => spec.set_flag(PLUS)?,
                '-' => spec.set_flag(MINUS)?,
                '0' => spec.set_flag(ZERO)?,
                '1'..='9' => {
                    let number = self.number()?;
                    if self.current() == '$' {
                        if spec.value.is_some() {
                            return None;
                        }
                        spec.value = Some(self.numbered_argument(number)?);
                    } else {
                        spec.set_width(number)?;
                        continue;
                    }
                }
                start @ ('<' | '{') => {
                    if std::mem::replace(&mut spec.is_named, true) {
                        return None;
                    }
                    let value = self.named_argument()?;
                    if start == '{' {
                        return Some(spec.string(&value.text()?));
                    }
                    spec.value = Some(value);
                }
                '*' => {
                    if spec.has(WIDTH | DOT) {
                        return None;
                    }
                    let width = self.asterisk()?;
                    spec.set_width(width)?;
                    continue;
                }
                '.' => {
                    if spec.has(DOT) {
                        return None;
                    }
                    spec.flags |= DOT | PRECISION;
                    self.at += 1;
                    let precision = if self.current() == '*' {
                        self.asterisk()?
                    } else {
                        self.number()?
                    };
                    spec.set_precision(precision)?;
                    continue;
                }
                end @ ('\n' | '\0' | '%') => {
                    if end != '%' {
                        self.at -= 1;
                    }
                    return (spec.flags == 0).then(|| "%".to_owned());
                }
                's' => return Some(spec.string(&self.argument(&spec)?.text()?)),
                'd' | 'i' | 'u' => return Some(spec.integer(&self.argument(&spec)?.integer()?)),
                'f' => return spec.float(self.argument(&spec)?),
                _ => return None,
            }
            self.at += 1;
        }
    }
}

#[must_use]
pub fn sprintf(template: &str, arguments: &[Argument]) -> Option<String> {
    let mut formatter = Formatter {
        chars: template.chars().collect(),
        at: 0,
        arguments,
        order: None,
        next: 0,
    };
    let mut out = String::new();
    while let Some(&c) = formatter.chars.get(formatter.at) {
        formatter.at += 1;
        if c != '%' {
            out.push(c);
            continue;
        }
        if formatter.at == formatter.chars.len() {
            return None;
        }
        out.push_str(&formatter.sequence()?);
        formatter.at += 1;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{Argument, sprintf};

    #[test]
    fn formats_like_ruby() {
        let cases = [
            ("%.2f", Argument::Float(2.675), Some("2.68")),
            ("%.1f", Argument::Float(0.25), Some("0.2")),
            (
                "%.1f",
                Argument::Float(7394552617914.1455),
                Some("7394552617914.2"),
            ),
            (
                "%.5f",
                Argument::Float(9974134801134.15),
                Some("9974134801134.15039"),
            ),
            (
                "%08.2f",
                Argument::Float(-0.6666666666666666),
                Some("-0000.67"),
            ),
            ("%.0f", Argument::Float(0.5), Some("0")),
            ("%f", Argument::Float(1.0e-07), Some("0.000000")),
            (
                "%.3f",
                Argument::Float(1.0e22),
                Some("10000000000000000000000.000"),
            ),
            ("%+.2f", Argument::Rational(2, 3), Some("+0.67")),
            ("%08.2f", Argument::Rational(-2, 3), Some("-0000.67")),
            ("%.0f", Argument::Rational(5, 2), Some("3")),
            ("%.3f", Argument::Rational(9999, 10000), Some("1.000")),
            ("%-6.2s|", Argument::Str("foo".to_owned()), Some("fo    |")),
            ("%+08d", Argument::Str("0x1f".to_owned()), Some("+0000031")),
            ("%.3f", Argument::Str(" 1_0.5 ".to_owned()), Some("10.500")),
            ("%5%", Argument::Str("a".to_owned()), None),
            ("%d", Argument::Str("1.5".to_owned()), None),
        ];
        for (template, argument, expected) in cases {
            let formatted = sprintf(template, &[argument]);
            assert_eq!(formatted.as_deref(), expected, "{template}");
        }
    }
}
