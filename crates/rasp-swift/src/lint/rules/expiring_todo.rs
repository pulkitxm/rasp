use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use fancy_regex::{Regex, escape};
use serde_yaml_ng::Value;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::{Options, Severity};
use crate::lint::report::Report;
use crate::syntax::{TriviaPiece, trivia_len};

pub const RULE: Rule = Rule::warning("expiring_todo", check).opt_in();

const APPROACHING: &str = "TODO/FIXME is approaching its expiry and should be resolved soon";
const EXPIRED: &str = "TODO/FIXME has expired and must be resolved";
const MALFORMED: &str = "Expiring TODO/FIXME is incorrectly formatted";
const DEFAULT_FORMAT: &str = "MM/dd/yyyy";
const FIRST_SHORT_YEAR: i64 = 50;
const SECONDS_PER_DAY: u64 = 86_400;

static KEYWORD: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\b(?:TODO|FIXME)\b").ok());

struct Settings {
    approaching: Severity,
    expired: Severity,
    malformed: Severity,
    threshold: i64,
    opening: String,
    closing: String,
    format: String,
    separator: String,
}

impl Settings {
    fn new(options: &Options) -> Option<Self> {
        let valid = |key: &str, value: Option<String>| {
            if value.is_none() {
                options.reject(key);
            }
            value
        };
        let severity = |key, default| match options.get(key) {
            Some(_) => options.severity_of(key),
            None => Some(default),
        };
        let text = |key, default: &str| match options.get(key) {
            Some(value) => valid(key, value.as_str().map(str::to_owned)),
            None => Some(default.to_owned()),
        };
        let delimiter = |name, default: &str| match options.get("date_delimiters") {
            Some(value) => {
                let delimiter = value.get(name).and_then(Value::as_str);
                valid("date_delimiters", delimiter.map(str::to_owned))
            }
            None => Some(default.to_owned()),
        };
        Some(Self {
            approaching: severity("approaching_expiry_severity", Severity::Warning)?,
            expired: severity("expired_severity", Severity::Error)?,
            malformed: severity("bad_formatting_severity", Severity::Error)?,
            threshold: match options.get("approaching_expiry_threshold") {
                Some(value) => value.as_i64().or_else(|| {
                    options.reject("approaching_expiry_threshold");
                    None
                })?,
                None => 15,
            },
            opening: delimiter("opening", "[")?,
            closing: delimiter("closing", "]")?,
            format: text("date_format", DEFAULT_FORMAT)?,
            separator: text("date_separator", "/")?,
        })
    }

    fn date_pattern(&self) -> Option<Regex> {
        let separator = escape(&self.separator);
        let pattern = format!(
            r"(?<={})([0-9]{{1,4}}){separator}([0-9]{{1,4}}){separator}([0-9]{{1,4}})(?={})",
            escape(&self.opening),
            escape(&self.closing)
        );
        Regex::new(&pattern).ok().filter(|_| !separator.is_empty())
    }

    fn problem(&self, day: Option<i64>, today: i64) -> Option<(Severity, &'static str)> {
        match day {
            None => Some((self.malformed, MALFORMED)),
            Some(day) if day <= today => Some((self.expired, EXPIRED)),
            Some(day) if day <= today.saturating_add(self.threshold) => {
                Some((self.approaching, APPROACHING))
            }
            Some(_) => None,
        }
    }
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let settings = Settings::new(options).or_else(|| Settings::new(&Options::default()));
    let Some((settings, keyword)) = settings.zip(KEYWORD.as_ref()) else {
        return;
    };
    let Some(pattern) = settings.date_pattern() else {
        return;
    };
    let today = today();
    for (start, comment) in comments(file) {
        for (offset, note) in notes(keyword, comment) {
            let Ok(Some(found)) = pattern.captures(note) else {
                continue;
            };
            let numbers =
                [1, 2, 3].map(|index| found.get(index).map_or("", |group| group.as_str()));
            let day = day(&settings.format, numbers);
            if let Some((severity, reason)) = settings.problem(day, today) {
                let position = found.get(0).map_or(0, |date| date.start());
                report.at_with(start + offset + position, severity, reason);
            }
        }
    }
}

fn today() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| i64::try_from(time.as_secs().div_euclid(SECONDS_PER_DAY)).ok())
        .unwrap_or_default()
}

fn comments<'a>(file: &File<'a>) -> Vec<(usize, &'a str)> {
    file.tokens
        .iter()
        .flat_map(|token| {
            [
                (token.position(), token.leading_trivia()),
                (
                    token.end_position_before_trailing_trivia(),
                    token.trailing_trivia(),
                ),
            ]
        })
        .filter(|(_, pieces)| pieces.iter().any(|piece| piece.is_comment()))
        .flat_map(|(start, pieces)| comment_ranges(start, pieces))
        .filter_map(|range| Some((range.start, file.source.get(range)?)))
        .collect()
}

fn comment_ranges(start: usize, pieces: &[TriviaPiece<'_>]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut follows_line = false;
    let mut position = start;
    for piece in pieces {
        let end = position + trivia_len(std::slice::from_ref(piece));
        match ranges.last_mut() {
            Some(range) if follows_line && matches!(piece, TriviaPiece::LineComment(_)) => {
                range.end = end;
            }
            _ if piece.is_comment() => ranges.push(position..end),
            _ => {}
        }
        if piece.is_comment() {
            follows_line = matches!(
                piece,
                TriviaPiece::DocLineComment(_) | TriviaPiece::LineComment(_)
            );
        }
        position = end;
    }
    ranges
}

fn notes<'t>(keyword: &Regex, comment: &'t str) -> Vec<(usize, &'t str)> {
    let mut end = comment.len();
    let mut notes: Vec<_> = keyword.find_iter(comment).flatten().collect();
    notes.reverse();
    notes
        .into_iter()
        .filter_map(|found| {
            let note = comment.get(found.end()..end)?;
            end = found.start();
            Some((found.end(), note))
        })
        .collect()
}

fn day(format: &str, numbers: [&str; 3]) -> Option<i64> {
    let fields = fields(format);
    let (mut year, mut month, mut day) = (2000, 1, 1);
    if fields.len() != numbers.len() {
        return None;
    }
    for ((field, length), digits) in fields.into_iter().zip(numbers) {
        let number: i64 = digits.parse().ok()?;
        match field {
            'y' if length <= 2 && digits.len() == 2 => {
                year = number
                    + if number < FIRST_SHORT_YEAR {
                        2000
                    } else {
                        1900
                    };
            }
            'Y' | 'u' | 'y' => year = number,
            'L' | 'M' if length <= 2 => month = number,
            'd' => day = number,
            _ => return None,
        }
    }
    let is_valid =
        year > 0 && (1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day);
    is_valid.then(|| days_since_epoch(year, month, day))
}

fn fields(format: &str) -> Vec<(char, usize)> {
    let mut fields: Vec<(char, usize)> = Vec::new();
    let mut is_quoted = false;
    let mut previous = None;
    for character in format.chars() {
        is_quoted ^= character == '\'';
        if character.is_ascii_alphabetic() && !is_quoted {
            match fields.last_mut() {
                Some((_, length)) if previous == Some(character) => *length += 1,
                _ => fields.push((character, 1)),
            }
        }
        previous = Some(character);
    }
    fields
}

const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

const fn days_since_epoch(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2).div_euclid(5) + day - 1;
    year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + day_of_year
        - 719_468
}

#[cfg(test)]
mod tests {
    use super::{APPROACHING, DEFAULT_FORMAT, EXPIRED, Settings, day, days_since_epoch};
    use crate::lint::marked::assert_marked;
    use crate::lint::options::{Options, Severity};

    const RULE: &str = "expiring_todo";

    #[test]
    fn dates_are_counted_in_days() {
        assert_eq!(days_since_epoch(1970, 1, 1), 0);
        assert_eq!(days_since_epoch(2000, 3, 1), 11_017);
        assert_eq!(day(DEFAULT_FORMAT, ["2", "29", "2028"]), Some(21_243));
        assert_eq!(day(DEFAULT_FORMAT, ["2", "29", "2100"]), None);
        assert_eq!(day("d.M.yy", ["1", "1", "70"]), Some(0));
        assert_eq!(day("yyyy-MM", ["2000", "1", "1"]), None);
    }

    #[test]
    fn the_day_itself_is_too_late() {
        let settings = Settings::new(&Options::default()).unwrap();
        let expired = Some((Severity::Error, EXPIRED));
        let approaching = Some((Severity::Warning, APPROACHING));
        assert_eq!(settings.problem(Some(100), 100), expired);
        assert_eq!(settings.problem(Some(101), 100), approaching);
        assert_eq!(settings.problem(Some(115), 100), approaching);
        assert_eq!(settings.problem(Some(116), 100), None);
    }

    #[test]
    fn a_date_can_stand_on_a_following_comment_line() {
        assert_marked(
            RULE,
            "",
            "/// TODO: a\n  // b [↓1/2/2003]\n// FIXME\n/// [1/2/2003]\n/* TODO */ // [1/2/2003]",
        );
    }

    #[test]
    fn every_note_needs_its_own_date() {
        assert_marked(
            RULE,
            "",
            "// TODO FIXME [↓1/2/2003] [1/2/2003]\na(TODO) // [1/2/2003]",
        );
    }

    #[test]
    fn long_delimiters_are_taken_literally() {
        let options = "{date_delimiters: {opening: '((', closing: '))'}, date_separator: .}";
        assert_marked(RULE, options, "// TODO: ((↓1.2.2003)) (1.2.2003)");
    }
}
