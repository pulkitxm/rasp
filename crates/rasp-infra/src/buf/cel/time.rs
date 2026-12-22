/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

pub(super) const MIN_SECONDS: i64 = -62_135_596_800;
pub(super) const MAX_SECONDS: i64 = 253_402_300_799;
const DAY: i64 = 86_400;
const MAX: u64 = 1 << 63;

fn digits(text: &str) -> (&str, &str) {
    let end = text
        .find(|found: char| !found.is_ascii_digit())
        .unwrap_or(text.len());
    text.split_at_checked(end).unwrap_or((text, ""))
}

fn unit(text: &str) -> Option<(u64, f64)> {
    Some(match text {
        "ns" => (1, 1.0),
        "us" | "\u{b5}s" | "\u{3bc}s" => (1_000, 1e3),
        "ms" => (1_000_000, 1e6),
        "s" => (1_000_000_000, 1e9),
        "m" => (60_000_000_000, 60e9),
        "h" => (3_600_000_000_000, 3_600e9),
        _ => return None,
    })
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the fraction is computed the way the reference does it"
)]
fn portion(fraction: &str, size: f64) -> u64 {
    let (mut value, mut scale) = (0_u64, 1.0);
    for digit in fraction.bytes() {
        let next = value * 10 + u64::from(digit - b'0');
        if value > (MAX - 1).div_euclid(10) || next > MAX {
            break;
        }
        value = next;
        scale *= 10.0;
    }
    (value as f64 * (size / scale)) as u64
}

pub(super) fn duration(text: &str) -> Option<i64> {
    let negative = text.starts_with('-');
    let mut rest = text.strip_prefix(['-', '+']).unwrap_or(text);
    if rest == "0" {
        return Some(0);
    }
    if rest.is_empty() {
        return None;
    }
    let mut total = 0_u64;
    while !rest.is_empty() {
        let (whole, after) = digits(rest);
        let (fraction, after) = after.strip_prefix('.').map_or(("", after), digits);
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        let end = after.find(|found: char| found == '.' || found.is_ascii_digit());
        let (name, next) = after.split_at_checked(end.unwrap_or(after.len()))?;
        let (size, float) = unit(name)?;
        let value = if whole.is_empty() {
            0
        } else {
            whole.parse::<u64>().ok()?
        };
        let value = value
            .checked_mul(size)?
            .checked_add(portion(fraction, float))?;
        total = total
            .checked_add(value)
            .filter(|total| *total <= MAX && value <= MAX)?;
        rest = next;
    }
    if negative {
        0_i64.checked_sub_unsigned(total)
    } else {
        i64::try_from(total).ok()
    }
}

pub(in super::super) fn again(nanos: i64) -> Option<i64> {
    duration(&super::format::duration(nanos))
}

pub(super) fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let shifted = (month + 9).rem_euclid(12);
    let of_year = (153 * shifted + 2).div_euclid(5) + day - 1;
    let of_days = of_era * 365 + of_era.div_euclid(4) - of_era.div_euclid(100) + of_year;
    era * 146_097 + of_days - 719_468
}

fn part(text: &str, from: usize, size: usize, high: i64) -> Option<i64> {
    let part = text.get(from..from + size)?;
    if !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    part.parse().ok().filter(|value| *value <= high)
}

fn is_leap(year: i64) -> bool {
    year.rem_euclid(4) == 0 && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0)
}

fn month_size(year: i64, month: i64) -> i64 {
    match month {
        2 => 28 + i64::from(is_leap(year)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn offset(text: &str) -> Option<i64> {
    if text == "Z" {
        return Some(0);
    }
    let sign = match text.bytes().next()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    if text.len() != 6 || text.get(3..4) != Some(":") {
        return None;
    }
    Some(sign * (part(text, 1, 2, 23)? * 3_600 + part(text, 4, 2, 59)? * 60))
}

pub(super) fn timestamp(text: &str) -> Option<(i64, i64)> {
    for (at, mark) in [(4, "-"), (7, "-"), (10, "T"), (13, ":"), (16, ":")] {
        if text.get(at..=at) != Some(mark) {
            return None;
        }
    }
    let (year, month, day) = (
        part(text, 0, 4, 9_999)?,
        part(text, 5, 2, 12)?,
        part(text, 8, 2, 31)?,
    );
    if month == 0 || day == 0 || day > month_size(year, month) {
        return None;
    }
    let (hour, minute, second) = (
        part(text, 11, 2, 23)?,
        part(text, 14, 2, 59)?,
        part(text, 17, 2, 59)?,
    );
    let rest = text.get(19..)?;
    let (fraction, rest) = match rest.strip_prefix('.') {
        Some(rest) => digits(rest),
        None => ("0", rest),
    };
    if fraction.is_empty() {
        return None;
    }
    let nanos: String = fraction
        .chars()
        .chain(std::iter::repeat('0'))
        .take(9)
        .collect();
    let clock = hour * 3_600 + minute * 60 + second - offset(rest)?;
    let seconds = days(year, month, day) * DAY + clock;
    let inside = (MIN_SECONDS..=MAX_SECONDS).contains(&seconds);
    inside.then_some((seconds, nanos.parse().ok()?))
}

fn civil(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_days = shifted.rem_euclid(146_097);
    let of_era = (of_days - of_days.div_euclid(1_460) + of_days.div_euclid(36_524)
        - of_days.div_euclid(146_096))
    .div_euclid(365);
    let of_year = of_days - (365 * of_era + of_era.div_euclid(4) - of_era.div_euclid(100));
    let shifted = (5 * of_year + 2).div_euclid(153);
    let day = of_year - (153 * shifted + 2).div_euclid(5) + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    (of_era + era * 400 + i64::from(month <= 2), month, day)
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Civil {
    pub(super) year: i64,
    pub(super) month: i64,
    pub(super) day: i64,
    pub(super) of_year: i64,
    pub(super) of_week: i64,
    pub(super) hour: i64,
    pub(super) minute: i64,
    pub(super) second: i64,
}

impl Civil {
    pub(super) fn new(seconds: i64) -> Self {
        let (days, clock) = (seconds.div_euclid(DAY), seconds.rem_euclid(DAY));
        let (year, month, day) = civil(days);
        Self {
            year,
            month,
            day,
            of_year: days - self::days(year, 1, 1),
            of_week: (days + 4).rem_euclid(7),
            hour: clock.div_euclid(3_600),
            minute: clock.div_euclid(60).rem_euclid(60),
            second: clock.rem_euclid(60),
        }
    }
}

pub(super) fn show(seconds: i64, nanos: i64) -> String {
    let Civil {
        year,
        month,
        day,
        hour,
        minute,
        second,
        ..
    } = Civil::new(seconds);
    let fraction = format!(".{nanos:09}");
    let fraction = fraction.trim_end_matches('0').trim_end_matches('.');
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{fraction}Z")
}
