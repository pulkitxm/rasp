use crate::token::TokenKind;

pub(crate) struct Failure {
    pub at: usize,
    pub message: &'static str,
}

const UNDERSCORE: &str = "illegal underscore in number";
const MALFORMED: &str = "malformed floating-point literal";
const TOO_LARGE: &str = "floating-point number too large";
const TOO_SMALL: &str = "floating-point number too small";

struct Digits {
    end: usize,
    any: bool,
}

type Scan<T> = Result<T, Failure>;

const fn fail<T>(at: usize, message: &'static str) -> Scan<T> {
    Err(Failure { at, message })
}

struct Scanner<'b> {
    bytes: &'b [u8],
    start: usize,
}

pub(crate) fn scan(bytes: &[u8], start: usize) -> Scan<(TokenKind, usize)> {
    let scanner = Scanner { bytes, start };
    if scanner.byte(start) == b'0' {
        match scanner.byte(start + 1) {
            b'x' | b'X' => return scanner.hexadecimal(),
            b'b' | b'B' => return scanner.binary(),
            _ => {}
        }
    }
    scanner.decimal()
}

impl Scanner<'_> {
    fn byte(&self, at: usize) -> u8 {
        self.bytes.get(at).copied().unwrap_or(0)
    }

    fn digits(&self, from: usize, accepts: fn(&u8) -> bool) -> Scan<Digits> {
        let mut end = from;
        while accepts(&self.byte(end)) || self.byte(end) == b'_' {
            end += 1;
        }
        if end > from {
            if self.byte(from) == b'_' {
                return fail(from, UNDERSCORE);
            }
            if self.byte(end - 1) == b'_' {
                return fail(end - 1, UNDERSCORE);
            }
        }
        Ok(Digits {
            end,
            any: end > from,
        })
    }

    fn integer(&self, end: usize) -> (TokenKind, usize) {
        if matches!(self.byte(end), b'l' | b'L') {
            (TokenKind::LongLiteral, end + 1)
        } else {
            (TokenKind::IntLiteral, end)
        }
    }

    fn exponent(&self, at: usize) -> Scan<usize> {
        let mut from = at + 1;
        if matches!(self.byte(from), b'+' | b'-') {
            from += 1;
        }
        let digits = self.digits(from, u8::is_ascii_digit)?;
        if digits.any {
            Ok(digits.end)
        } else {
            fail(self.start, MALFORMED)
        }
    }

    fn binary(&self) -> Scan<(TokenKind, usize)> {
        let digits = self.digits(self.start + 2, u8::is_ascii_digit)?;
        if !digits.any {
            return fail(
                self.start,
                "binary numbers must contain at least one binary digit",
            );
        }
        let text = self.bytes.get(self.start + 2..digits.end).unwrap_or(&[]);
        if text.iter().any(|b| matches!(b, b'2'..=b'9')) {
            return fail(self.start, "illegal digit in a binary literal");
        }
        Ok(self.integer(digits.end))
    }

    fn hexadecimal(&self) -> Scan<(TokenKind, usize)> {
        let whole = self.digits(self.start + 2, u8::is_ascii_hexdigit)?;
        let mut end = whole.end;
        let mut any = whole.any;
        let dotted = self.byte(end) == b'.'
            && (any || self.byte(end + 1).is_ascii_hexdigit() || self.byte(end + 1) == b'_');
        if dotted {
            let fraction = self.digits(end + 1, u8::is_ascii_hexdigit)?;
            any |= fraction.any;
            end = fraction.end;
        }
        if !any {
            return fail(
                self.start,
                "hexadecimal numbers must contain at least one hexadecimal digit",
            );
        }
        if !matches!(self.byte(end), b'p' | b'P') {
            return if dotted {
                fail(self.start, MALFORMED)
            } else {
                Ok(self.integer(end))
            };
        }
        let mantissa = self.start + 2..end;
        let exponent_start = end + 1;
        end = self.exponent(end)?;
        let kind = match self.byte(end) {
            b'f' | b'F' => TokenKind::FloatLiteral,
            _ => TokenKind::DoubleLiteral,
        };
        self.check_hexadecimal(
            self.bytes.get(mantissa).unwrap_or(&[]),
            self.bytes.get(exponent_start..end).unwrap_or(&[]),
            kind == TokenKind::FloatLiteral,
        )?;
        let suffixed = matches!(self.byte(end), b'f' | b'F' | b'd' | b'D');
        Ok((kind, end + usize::from(suffixed)))
    }

    fn check_hexadecimal(&self, mantissa: &[u8], exponent: &[u8], single: bool) -> Scan<()> {
        let (precision, largest, smallest) = if single {
            (24, 127, -150)
        } else {
            (53, 1023, -1075)
        };
        let mut head = 0_u128;
        let mut sticky = false;
        let mut scale = parse_exponent(exponent);
        let mut fraction = false;
        for &byte in mantissa {
            let Some(digit) = char::from(byte).to_digit(16) else {
                fraction |= byte == b'.';
                continue;
            };
            if head >> 100 == 0 {
                head = head * 16 + u128::from(digit);
            } else {
                sticky |= digit != 0;
                scale += 4;
            }
            if fraction {
                scale -= 4;
            }
        }
        if head == 0 {
            return Ok(());
        }
        let top = i64::from(head.ilog2()) + scale;
        if top < smallest || (top == smallest && head.is_power_of_two() && !sticky) {
            return fail(self.start, TOO_SMALL);
        }
        let ones = head
            .checked_shl(head.leading_zeros())
            .unwrap_or(0)
            .leading_ones();
        if top > largest || (top == largest && ones > precision) {
            return fail(self.start, TOO_LARGE);
        }
        Ok(())
    }

    fn decimal(&self) -> Scan<(TokenKind, usize)> {
        let whole = self.digits(self.start, u8::is_ascii_digit)?;
        let mut end = whole.end;
        let mut real = false;
        if self.byte(end) == b'.' {
            real = true;
            end = self.digits(end + 1, u8::is_ascii_digit)?.end;
        }
        let scientific = matches!(self.byte(end), b'e' | b'E');
        if scientific {
            real = true;
            end = self.exponent(end)?;
        }
        let kind = match self.byte(end) {
            b'f' | b'F' => TokenKind::FloatLiteral,
            b'd' | b'D' => TokenKind::DoubleLiteral,
            _ if real => TokenKind::DoubleLiteral,
            _ => {
                let text = self.bytes.get(self.start..end).unwrap_or(&[]);
                if text.starts_with(b"0") && text.iter().any(|b| matches!(b, b'8' | b'9')) {
                    return fail(self.start, "illegal digit in an octal literal");
                }
                return Ok(self.integer(end));
            }
        };
        if scientific || end - self.start > 30 {
            self.check_decimal(end, kind == TokenKind::FloatLiteral)?;
        }
        let suffixed = matches!(self.byte(end), b'f' | b'F' | b'd' | b'D');
        Ok((kind, end + usize::from(suffixed)))
    }

    fn check_decimal(&self, end: usize, single: bool) -> Scan<()> {
        let text: String = self
            .bytes
            .get(self.start..end)
            .unwrap_or(&[])
            .iter()
            .filter(|&&b| b != b'_')
            .map(|&b| char::from(b))
            .collect();
        let magnitude = if single {
            text.parse::<f32>().map(f64::from)
        } else {
            text.parse::<f64>()
        };
        let Ok(magnitude) = magnitude else {
            return fail(self.start, MALFORMED);
        };
        if magnitude.is_infinite() {
            return fail(self.start, TOO_LARGE);
        }
        let mantissa = text.split(['e', 'E']).next().unwrap_or("");
        if magnitude <= 0.0 && mantissa.bytes().any(|b| matches!(b, b'1'..=b'9')) {
            return fail(self.start, TOO_SMALL);
        }
        Ok(())
    }
}

fn parse_exponent(text: &[u8]) -> i64 {
    let mut value = 0_i64;
    for digit in text.iter().filter(|b| b.is_ascii_digit()) {
        value = (value * 10 + i64::from(digit - b'0')).min(1 << 40);
    }
    if text.starts_with(b"-") {
        -value
    } else {
        value
    }
}

#[must_use]
pub(crate) fn fits(text: &str, long: bool, negated: bool) -> bool {
    let digits = text.trim_end_matches(['l', 'L']);
    let bits = if long { 64 } else { 32 };
    let (radix, digits) = match digits.as_bytes() {
        [b'0', b'x' | b'X', ..] => (16, digits.get(2..).unwrap_or("")),
        [b'0', b'b' | b'B', ..] => (2, digits.get(2..).unwrap_or("")),
        [b'0', ..] => (8, digits),
        _ => (10, digits),
    };
    let limit = match radix {
        10 => (1_u128 << (bits - 1)) - u128::from(!negated),
        _ => (1_u128 << bits) - 1,
    };
    let mut value = 0_u128;
    for digit in digits.chars().filter_map(|c| c.to_digit(radix)) {
        value = value * u128::from(radix) + u128::from(digit);
        if value > limit {
            return false;
        }
    }
    true
}
