use fancy_regex::{Regex, RegexBuilder};
use serde_yaml_ng::Value;

use super::file::File;
use super::kinds::{Kind, KindRange, kind_ranges};
use super::loose::loose;
use super::options::{Options, Severity};
use super::report::Violation;
use super::scope::with_slashes;
use crate::characters::split_first_character;

pub const CUSTOM_RULES: &str = "custom_rules";
const DEFAULT_MODE: &str = "default_execution_mode";
const MODES: [&str; 2] = ["swiftsyntax", "sourcekit"];
const MAXIMUM_STEPS: usize = 100_000_000;

#[derive(Clone, Debug)]
pub struct CustomRule {
    pub id: String,
    pattern: Regex,
    pattern_at_end: Option<Regex>,
    loose: Option<regex::Regex>,
    capture_group: usize,
    message: String,
    severity: Severity,
    included: Vec<Regex>,
    excluded: Vec<Regex>,
    kinds: KindFilter,
}

#[derive(Clone, Debug)]
enum KindFilter {
    Any,
    Only(Vec<Kind>),
    Except(Vec<Kind>),
}

impl CustomRule {
    pub fn all(value: &Value, broken: &mut Vec<String>) -> Vec<Self> {
        let Some(mapping) = value.as_mapping() else {
            broken.push("`custom_rules` is not a mapping, so no custom rule runs".to_owned());
            return Vec::new();
        };
        if let Some(mode) = mapping.get(DEFAULT_MODE).and_then(Value::as_str)
            && !MODES.contains(&mode)
        {
            broken.push(format!(
                "`{DEFAULT_MODE}` has the unknown value `{mode}`, so no custom rule runs"
            ));
            return Vec::new();
        }
        let mut rules = Vec::new();
        for (id, value) in mapping {
            let Some(id) = id.as_str().filter(|id| *id != DEFAULT_MODE) else {
                continue;
            };
            match Self::new(id, &Options::new(value.clone())) {
                Ok(rule) => rules.push(rule),
                Err(reason) => broken.push(format!("{reason}, so it does not run")),
            }
        }
        rules
    }

    fn new(id: &str, options: &Options) -> Result<Self, String> {
        let pattern = options
            .string("regex")
            .ok_or_else(|| format!("the custom rule {id} has no regex"))?;
        let build = |pattern: &str| {
            if pattern.is_empty() {
                return Err(format!("the custom rule {id} has an empty regex"));
            }
            RegexBuilder::new(&format!("(?ms){pattern}"))
                .backtrack_limit(MAXIMUM_STEPS)
                .build()
                .map_err(|error| format!("the custom rule {id} has an invalid regex: {error}"))
        };
        let compile = |pattern: &str| build(&without_icu_syntax(pattern));
        let list = |key: &str| -> Result<Vec<Regex>, String> {
            let patterns = options.texts(key).unwrap_or_default();
            patterns.iter().map(|pattern| compile(pattern)).collect()
        };
        let kinds = |key: &str| -> Result<Option<Vec<Kind>>, String> {
            let Some(names) = options.texts(key) else {
                return Ok(None);
            };
            if let Some(name) = names.iter().find(|name| !Kind::is_known_name(name)) {
                return Err(format!(
                    "the custom rule {id} names the unknown syntax kind {name}"
                ));
            }
            Ok(Some(
                names
                    .iter()
                    .filter_map(|name| Kind::from_name(name))
                    .collect(),
            ))
        };
        if pattern.contains(r"\N{") {
            return Err(format!(
                "the regex of the custom rule {id} has a character by name, which rasp cannot read"
            ));
        }
        let severity = options.string("severity").map(Severity::from_name);
        if severity == Some(None) {
            return Err(format!("the custom rule {id} has an unknown severity"));
        }
        let is_negative = |value: &Value| value.as_i64().is_some_and(i64::is_negative);
        if options.get("capture_group").is_some_and(is_negative) {
            return Err(format!("the custom rule {id} has a negative capture group"));
        }
        let regex = compile(pattern)?;
        let capture_group = options.usize("capture_group").unwrap_or(0);
        if capture_group >= regex.captures_len() {
            return Err(format!(
                "the regex of the custom rule {id} has no group {capture_group}"
            ));
        }
        Ok(Self {
            id: id.to_owned(),
            pattern_at_end: line_starts_before_the_end(&without_icu_syntax(pattern))
                .map(|pattern| build(&pattern))
                .transpose()?,
            pattern: regex,
            loose: loose(&format!("(?ms){}", without_icu_syntax(pattern))),
            capture_group,
            message: options
                .string("message")
                .unwrap_or("Regex matched")
                .to_owned(),
            severity: severity.flatten().unwrap_or(Severity::Warning),
            included: list("included")?,
            excluded: list("excluded")?,
            kinds: match (kinds("match_kinds")?, kinds("excluded_match_kinds")?) {
                (Some(_), Some(_)) => {
                    return Err(format!(
                        "the custom rule {id} has both match_kinds and excluded_match_kinds"
                    ));
                }
                (Some(only), None) => KindFilter::Only(only),
                (None, Some(except)) => KindFilter::Except(except),
                (None, None) => KindFilter::Any,
            },
        })
    }

    fn applies_to(&self, path: &str) -> bool {
        let matches = |patterns: &[Regex]| {
            patterns
                .iter()
                .any(|pattern| pattern.is_match(path).unwrap_or(false))
        };
        !matches(&self.excluded) && (self.included.is_empty() || matches(&self.included))
    }

    fn check(&self, file: &File<'_>, ranges: &[KindRange]) -> Result<Vec<Violation>, String> {
        let source = file.source;
        let mut violations = Vec::new();
        let mut pattern = &self.pattern;
        let mut position = 0;
        while position <= source.len() {
            let captures = pattern
                .captures_from_pos(source, position)
                .map_err(|error| {
                    format!("the custom rule {} could not finish: {error}", self.id)
                })?;
            let Some(captures) = captures else {
                break;
            };
            let Some(whole) = captures.get(0) else {
                break;
            };
            if let Some(strict) = &self.pattern_at_end
                && whole.end() == source.len()
                && !std::ptr::eq(pattern, strict)
            {
                pattern = strict;
                position = whole.start();
                continue;
            }
            if self.kinds.accept(ranges, whole.start(), whole.end()) {
                let group = captures.get(self.capture_group).unwrap_or(whole);
                violations.push(Violation {
                    rule: self.id.clone().into(),
                    severity: self.severity,
                    location: file.location(group.start()),
                    reason: self.message.clone(),
                });
            }
            let skipped = if whole.start() == whole.end() {
                source
                    .get(whole.end()..)
                    .and_then(|rest| rest.chars().next())
                    .map_or(1, char::len_utf8)
            } else {
                0
            };
            position = whole.end() + skipped;
        }
        Ok(violations)
    }

    fn may_match(&self, source: &str) -> bool {
        self.loose
            .as_ref()
            .is_none_or(|loose| loose.is_match(source))
    }
}

const ICU_SETS: [(&str, &str); 7] = [
    (r"\h", r"[\t\p{Zs}]"),
    (r"\H", r"[^\t\p{Zs}]"),
    (r"\v", r"[\n\x0B\x0C\r\x{85}\x{2028}\x{2029}]"),
    (r"\V", r"[^\n\x0B\x0C\r\x{85}\x{2028}\x{2029}]"),
    (r"\R", r"(?:\r\n|[\n\x0B\x0C\r\x{85}\x{2028}\x{2029}])"),
    (r"\<", "<"),
    (r"\>", ">"),
];

const NAMED_SETS: [(&str, &str); 13] = [
    ("alnum", r"\p{Alphabetic}\p{Decimal_Number}"),
    ("alpha", r"\p{Alphabetic}"),
    ("blank", r"\t\p{Zs}"),
    ("cntrl", r"\p{Cc}"),
    ("digit", r"\p{Decimal_Number}"),
    ("graph", r"\p{L}\p{M}\p{N}\p{P}\p{S}\p{Cf}"),
    ("lower", r"\p{Lowercase}"),
    ("print", r"\p{L}\p{M}\p{N}\p{P}\p{S}\p{Cf}\p{Zs}"),
    ("punct", r"\p{P}"),
    ("space", r"\p{White_Space}"),
    ("upper", r"\p{Uppercase}"),
    ("word", r"\w"),
    ("xdigit", r"\p{Decimal_Number}\p{Hex_Digit}"),
];

fn named_set(text: &str) -> Option<(String, &str)> {
    let (name, rest) = text.strip_prefix("[:")?.split_once(":]")?;
    let (negation, name) = name
        .strip_prefix('^')
        .map_or(("", name), |name| ("^", name));
    let is_name = |c: char| c.is_ascii_alphanumeric() || " _-=".contains(c);
    if name.is_empty() || !name.chars().all(is_name) {
        return None;
    }
    let set = NAMED_SETS
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .map_or_else(|| format!(r"\p{{{name}}}"), |(_, set)| (*set).to_owned());
    Some((format!("[{negation}{set}]"), rest))
}

fn control_character(text: &str) -> Option<(u32, &str)> {
    if let Some(rest) = text.strip_prefix(r"\c") {
        let (letter, rest) = split_first_character(rest).filter(|(letter, _)| letter.is_ascii())?;
        return Some((u32::from(letter) & 0x1F, rest));
    }
    let digits = text.strip_prefix(r"\0")?;
    let length = digits
        .bytes()
        .take(3)
        .take_while(|digit| (b'0'..=b'7').contains(digit))
        .count();
    let (digits, rest) = digits.split_at(length);
    Some((u32::from_str_radix(digits, 8).unwrap_or(0), rest))
}

fn flags(group: &str) -> Option<(&str, char, &str)> {
    let text = group.strip_prefix("(?")?;
    let length = text.find(|next: char| next != '-' && !next.is_ascii_alphabetic())?;
    let (flags, rest) = text.split_at(length);
    let (end, rest) = split_first_character(rest)?;
    matches!(end, ':' | ')').then_some((flags, end, rest))
}

fn without_icu_syntax(pattern: &str) -> String {
    let mut plain = String::with_capacity(pattern.len());
    let mut rest = pattern;
    let mut open_sets = 0_usize;
    let mut ignores_blanks = false;
    let mut groups = Vec::new();
    while let Some((first, after_first)) = split_first_character(rest) {
        if let Some(quoted) = rest.strip_prefix(r"\Q") {
            let (text, after) = quoted.split_once(r"\E").unwrap_or((quoted, ""));
            plain.push_str(&fancy_regex::escape(text));
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix("(?w)") {
            rest = after;
            continue;
        }
        if let Some((set, after)) = named_set(rest) {
            plain.push_str(&set);
            rest = after;
            continue;
        }
        if let Some((code, after)) = control_character(rest) {
            plain.push_str(&format!(r"\x{{{code:X}}}"));
            rest = after;
            continue;
        }
        let icu_set = ICU_SETS
            .iter()
            .find_map(|(name, set)| Some((set, rest.strip_prefix(name)?)));
        if let Some((set, after)) = icu_set {
            plain.push_str(set);
            rest = after;
            continue;
        }
        if open_sets > 0
            && let Some(after) = rest.strip_prefix(r"\b")
        {
            plain.push('b');
            rest = after;
            continue;
        }
        if open_sets == 0 && first == '(' {
            let comment = rest.strip_prefix("(?#");
            if let Some((_, after)) = comment.and_then(|text| text.split_once(')')) {
                rest = after;
                let next = if ignores_blanks {
                    rest.trim_start()
                } else {
                    rest
                };
                if !next.starts_with(['*', '+', '?', '{']) && !next.starts_with("(?#") {
                    plain.push_str("(?:)");
                }
                continue;
            }
            groups.push(ignores_blanks);
            if let Some((flags, end, after)) = flags(rest) {
                let (on, off) = flags.split_once('-').unwrap_or((flags, ""));
                ignores_blanks = (ignores_blanks || on.contains('x')) && !off.contains('x');
                if end == ')' {
                    _ = groups.pop();
                    plain.push_str("(?");
                    plain.push_str(flags);
                    plain.push(')');
                    rest = after;
                    continue;
                }
            }
        }
        if open_sets == 0 && first == ')' {
            ignores_blanks = groups.pop().unwrap_or(ignores_blanks);
        }
        rest = after_first;
        if open_sets > 0 && ignores_blanks && first.is_ascii_whitespace() {
            continue;
        }
        if open_sets > 0 && first == '~' {
            plain.push_str(r"\~");
            continue;
        }
        match first {
            '[' => open_sets += 1,
            ']' => open_sets = open_sets.saturating_sub(1),
            _ => {}
        }
        plain.push(first);
        if first == '\\'
            && let Some((escaped, after)) = split_first_character(rest)
        {
            plain.push(escaped);
            rest = after;
        }
    }
    plain
}

fn line_starts_before_the_end(pattern: &str) -> Option<String> {
    let mut strict = String::with_capacity(pattern.len());
    let mut open_sets = 0_usize;
    let mut characters = pattern.chars();
    while let Some(next) = characters.next() {
        match next {
            '[' => open_sets += 1,
            ']' => open_sets = open_sets.saturating_sub(1),
            '^' if open_sets == 0 => {
                strict.push_str(r"(?:\A|^(?!\z))");
                continue;
            }
            _ => {}
        }
        strict.push(next);
        if next == '\\' {
            strict.extend(characters.next());
        }
    }
    (strict != pattern).then_some(strict)
}

impl KindFilter {
    fn accept(&self, ranges: &[KindRange], start: usize, end: usize) -> bool {
        let first = ranges.partition_point(|range| range.end <= start);
        let mut kinds = ranges
            .iter()
            .skip(first)
            .take_while(|range| range.start < end)
            .map(|range| range.kind);
        match self {
            Self::Any => true,
            Self::Only(only) => kinds.all(|kind| only.contains(&kind)),
            Self::Except(except) => !kinds.any(|kind| except.contains(&kind)),
        }
    }
}

pub fn check<'r>(
    file: &File<'_>,
    rules: impl Iterator<Item = &'r CustomRule>,
) -> Result<Vec<(&'r CustomRule, Vec<Violation>)>, String> {
    let path = with_slashes(file.path);
    let (matching, silent): (Vec<_>, Vec<_>) = rules
        .filter(|rule| rule.applies_to(&path))
        .partition(|rule| rule.may_match(file.source));
    let silent = silent.into_iter().map(|rule| Ok((rule, Vec::new())));
    if matching.is_empty() {
        return silent.collect();
    }
    let needs_kinds = matching
        .iter()
        .any(|rule| !matches!(rule.kinds, KindFilter::Any));
    let ranges = if needs_kinds {
        kind_ranges(file)
    } else {
        Vec::new()
    };
    matching
        .into_iter()
        .map(|rule| Ok((rule, rule.check(file, &ranges)?)))
        .chain(silent)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use fancy_regex::Regex;

    use super::without_icu_syntax;
    use crate::lint::{Configuration, lint};

    #[test]
    fn sets_that_only_icu_knows_are_translated() {
        for (pattern, matching, other) in [
            (r"^a\hb$", "a\tb", "a\nb"),
            (r"^a[\h,]b$", "a,b", "ab"),
            (r"^a\Hb$", "axb", "a b"),
            (r"^a\vb$", "a\nb", "a b"),
            (r"^a\Vb$", "a b", "a\nb"),
            (r"^a\Rb$", "a\r\nb", "a\n\nb"),
            (r"^\\h$", r"\h", " "),
            (r"^a\<[\<\>]b$", "a<>b", "ab"),
            (r"^[[:digit:]]$", "\u{663}", "a"),
            (r"^[[:^alpha:]]$", "1", "\u{e9}"),
            (r"^[[:punct:]_]$", "-", "$"),
            (r"^[\b]$", "b", "\u{8}"),
            (r"^[[:L:]][[:word:]]$", "\u{e9}\u{e9}", "1b"),
            (r"^[[:script=Greek:]]$", "\u{3b1}", "a"),
            (r"^[[:Alpha:]]$", "\u{e9}", "1"),
            (r"^[[:print:]]$", " ", "\t"),
            (r"^[:][a:]$", ":a", "aa"),
            (r"^(?x)[ a ]b$", "ab", " b"),
            (r"^[ a ]b$", " b", "b"),
            (r"^(?x: a )[ ]b$", "a b", "ab"),
            (r"^(a)\1(?#c)0$", "aa0", "aa"),
            (r"^(a)\1(?#c)(?#d)\Q0\E$", "aa0", "aa"),
            (r"^(?x)a(?#c) +$", "aa", "a(?#c)"),
            (r"^a(?#c)(?#d)+$", "aa", "b"),
            (r"^(?x)(?-x:[ ])[ b ]$", " b", "  "),
            (r"^[~~]$", "~", "a"),
            (r"^\cI\011$", "\t\t", "II"),
        ] {
            let regex = Regex::new(&without_icu_syntax(pattern)).expect("the pattern is valid");
            assert!(matches!(regex.is_match(matching), Ok(true)), "{pattern}");
            assert!(matches!(regex.is_match(other), Ok(false)), "{pattern}");
        }
    }

    #[test]
    fn a_pattern_that_is_only_a_comment_matches_everywhere() {
        let regex = Regex::new(&without_icu_syntax("(?#c)")).expect("the pattern is valid");
        assert!(!without_icu_syntax("(?#c)").is_empty());
        assert!(matches!(regex.is_match("a"), Ok(true)));
    }

    #[test]
    fn a_line_starts_only_before_the_end_of_the_file() {
        for (pattern, expected) in [
            ("^$", &["2:1"][..]),
            (r"^\s*$", &["2:1"]),
            ("^(?!let)", &["2:1"]),
            ("(?#^ note)b", &["3:5"]),
            (r"\s*$", &["1:6", "2:1", "3:6", "4:1"]),
            ("e*(?=t)", &["1:2", "1:3", "3:2", "3:3"]),
        ] {
            let options =
                format!("only_rules: [custom_rules]\ncustom_rules: {{a: {{regex: '{pattern}'}}}}");
            let config = Configuration::from_yaml(&options).expect("the configuration is valid");
            let found = lint(Path::new("a.swift"), "let a\n\nlet b\n", &config);
            let places: Vec<_> = found
                .expect("the source is valid")
                .iter()
                .map(|found| {
                    let place = found.location;
                    format!("{}:{}", place.line, place.character.unwrap_or(1))
                })
                .collect();
            assert_eq!(places, expected, "{pattern}");
        }
    }

    #[test]
    fn a_rule_that_swiftlint_refuses_does_not_run() {
        for option in [
            "excluded: ''",
            "included: ['']",
            "severity: loud",
            "capture_group: -1",
        ] {
            let options = format!("custom_rules: {{a: {{regex: b, {option}}}}}");
            let config = Configuration::from_yaml(&options).expect("the configuration is valid");
            assert_eq!(config.broken_rules().len(), 1, "{option}");
        }
    }

    #[test]
    fn a_match_without_the_captured_group_is_still_a_finding() {
        let options =
            "only_rules: [custom_rules]\ncustom_rules: {a: {regex: '(let)|b', capture_group: 1}}";
        let config = Configuration::from_yaml(options).expect("the configuration is valid");
        let found = lint(Path::new("a.swift"), "let b\n", &config).expect("the source is valid");
        let places: Vec<_> = found.iter().map(|found| found.location.character).collect();
        assert_eq!(places, [Some(1), Some(5)]);
    }
}
