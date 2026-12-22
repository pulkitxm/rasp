use super::go::atoi;

const MINUTES_PER_DAY: u32 = 24 * 60;
const SEARCHED_YEARS: std::ops::Range<u32> = 1970..1982;
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

struct Bounds {
    min: u32,
    max: u32,
    names: &'static [&'static str],
}

const MINUTE: Bounds = bounds(0, 59, &[]);
const HOUR: Bounds = bounds(0, 23, &[]);
const DAY: Bounds = bounds(1, 31, &[]);
const MONTH: Bounds = bounds(1, 12, &MONTHS);
const WEEKDAY: Bounds = bounds(0, 6, &WEEKDAYS);

const fn bounds(min: u32, max: u32, names: &'static [&'static str]) -> Bounds {
    Bounds { min, max, names }
}

#[derive(Debug, Clone, Copy, Default)]
struct Field {
    bits: u64,
    star: bool,
}

impl Field {
    const fn has(self, value: u32) -> bool {
        self.bits & (1 << value) != 0
    }
}

#[derive(Debug)]
pub(crate) struct Schedule {
    minute: Field,
    hour: Field,
    day: Field,
    month: Field,
    weekday: Field,
}

fn parse_number(text: &str) -> Result<u32, String> {
    let number = atoi(text).map_err(|e| {
        format!(
            "failed to parse int from {text}: {}",
            e.describe("Atoi", text)
        )
    })?;
    if number < 0 {
        return Err(format!("negative number ({number}) not allowed: {text}"));
    }
    Ok(u32::try_from(number).unwrap_or(u32::MAX))
}

fn parse_name_or_number(text: &str, bounds: &Bounds) -> Result<u32, String> {
    (bounds.min..)
        .zip(bounds.names)
        .find(|(_, name)| name.eq_ignore_ascii_case(text))
        .map_or_else(|| parse_number(text), |(value, _)| Ok(value))
}

fn parse_range(text: &str, bounds: &Bounds) -> Result<Field, String> {
    let parts: Vec<&str> = text.split('/').collect();
    let range: Vec<&str> = parts
        .first()
        .copied()
        .unwrap_or_default()
        .split('-')
        .collect();
    let low = range.first().copied().unwrap_or_default();
    let mut star = matches!(low, "*" | "?");
    let (start, mut end) = if star {
        (bounds.min, bounds.max)
    } else {
        let start = parse_name_or_number(low, bounds)?;
        match range.as_slice() {
            [_] => (start, start),
            [_, high] => (start, parse_name_or_number(high, bounds)?),
            _ => return Err(format!("too many hyphens: {text}")),
        }
    };
    let step = match parts.as_slice() {
        [_] => 1,
        [_, step] => {
            let step = parse_number(step)?;
            if range.len() == 1 {
                end = bounds.max;
            }
            star &= step <= 1;
            step
        }
        _ => return Err(format!("too many slashes: {text}")),
    };
    let (min, max) = (bounds.min, bounds.max);
    if start < min {
        return Err(format!(
            "beginning of range ({start}) below minimum ({min}): {text}"
        ));
    }
    if end > max {
        return Err(format!(
            "end of range ({end}) above maximum ({max}): {text}"
        ));
    }
    if start > end {
        return Err(format!(
            "beginning of range ({start}) beyond end of range ({end}): {text}"
        ));
    }
    if step == 0 {
        return Err(format!("step of range should be a positive number: {text}"));
    }
    let step = usize::try_from(step).unwrap_or(usize::MAX);
    let bits = (start..=end)
        .step_by(step)
        .fold(0, |bits, value| bits | (1 << value));
    Ok(Field { bits, star })
}

fn parse_field(text: &str, bounds: &Bounds) -> Result<Field, String> {
    text.split(',')
        .filter(|part| !part.is_empty())
        .try_fold(Field::default(), |all, part| {
            let field = parse_range(part, bounds)?;
            Ok(Field {
                bits: all.bits | field.bits,
                star: all.star | field.star,
            })
        })
}

const fn month_length(year: u32, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(4) => 29,
        2 => 28,
        _ => 31,
    }
}

impl Schedule {
    pub(crate) fn parse(spec: &str, is_timezone: impl Fn(&str) -> bool) -> Result<Self, String> {
        if spec.is_empty() {
            return Err("empty spec string".to_owned());
        }
        let mut spec = spec;
        if let Some(rest) = ["TZ=", "CRON_TZ="]
            .iter()
            .find_map(|prefix| spec.strip_prefix(prefix))
        {
            let (zone, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            if !matches!(zone, "" | "UTC" | "Local") && !is_timezone(zone) {
                return Err(format!(
                    "provided bad location {zone}: unknown time zone {zone}"
                ));
            }
            spec = rest.trim();
        }
        if spec.starts_with('@') {
            return Err(format!("parser does not accept descriptors: {spec}"));
        }
        let fields: Vec<&str> = spec.split_whitespace().collect();
        let [minute, hour, day, month, weekday] = fields.as_slice() else {
            return Err(format!(
                "expected exactly 5 fields, found {}: [{}]",
                fields.len(),
                fields.join(" ")
            ));
        };
        Ok(Self {
            minute: parse_field(minute, &MINUTE)?,
            hour: parse_field(hour, &HOUR)?,
            day: parse_field(day, &DAY)?,
            month: parse_field(month, &MONTH)?,
            weekday: parse_field(weekday, &WEEKDAY)?,
        })
    }

    const fn runs_on(&self, day: u32, weekday: u32) -> bool {
        let (by_day, by_weekday) = (self.day.has(day), self.weekday.has(weekday));
        if self.day.star || self.weekday.star {
            by_day && by_weekday
        } else {
            by_day || by_weekday
        }
    }

    pub(crate) fn first_interval_seconds(&self) -> u32 {
        let days = SEARCHED_YEARS
            .flat_map(|year| (1..=12).map(move |month| (year, month)))
            .flat_map(|(year, month)| (1..=month_length(year, month)).map(move |day| (month, day)))
            .zip(0..);
        let mut runs = days
            .filter(|((month, day), elapsed)| {
                self.month.has(*month) && self.runs_on(*day, (elapsed + 4) % 7)
            })
            .flat_map(|(_, elapsed)| (0..MINUTES_PER_DAY).map(move |minute| (elapsed, minute)))
            .filter(|(_, minute)| self.hour.has(minute / 60) && self.minute.has(minute % 60))
            .map(|(elapsed, minute)| elapsed * MINUTES_PER_DAY + minute)
            .filter(|now| *now > 0);
        match (runs.next(), runs.next()) {
            (Some(first), Some(second)) => (second - first).saturating_mul(60),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interval(spec: &str) -> Result<u32, String> {
        Schedule::parse(spec, |zone| zone == "Asia/Tokyo").map(|s| s.first_interval_seconds())
    }

    #[test]
    fn intervals() {
        assert_eq!(interval("* * * * *"), Ok(60));
        assert_eq!(interval("*/5 * * * *"), Ok(300));
        assert_eq!(interval("0,3 * * * *"), Ok(3420));
        assert_eq!(interval("0 0 30 2 *"), Ok(0));
        assert_eq!(interval("0 0 29 2 *"), Ok(1461 * 86400));
        assert_eq!(interval("CRON_TZ=Asia/Tokyo 0 0 * * MON"), Ok(7 * 86400));
    }

    #[test]
    fn faults() {
        assert_eq!(
            interval("0 0 * *").unwrap_err(),
            "expected exactly 5 fields, found 4: [0 0 * *]"
        );
        assert_eq!(
            interval("0 25 * * *").unwrap_err(),
            "end of range (25) above maximum (23): 25"
        );
        assert_eq!(
            interval("a * * * *").unwrap_err(),
            "failed to parse int from a: strconv.Atoi: parsing \"a\": invalid syntax"
        );
        assert_eq!(
            interval("@daily").unwrap_err(),
            "parser does not accept descriptors: @daily"
        );
    }
}
