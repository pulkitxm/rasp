use regex::Regex;
use std::sync::LazyLock;

static LABEL_KEY: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[a-z](?:[a-z0-9._/-]*[a-z0-9])?$").ok());
static SEMVER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^[0-9]+\.[0-9]+\.[0-9]+(?:-(?:[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?)?(?:\+(?:[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?)?$")
        .ok()
});
static HASH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(?:[0-9a-f]{7}|[0-9a-f]{40})$").ok());
static TIME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^\s*([0-9]+)-([0-9]{2})-([0-9]{2})[Tt]([0-9]{2}):([0-9]{2}):([0-9]{2})(?:\.[0-9]*)?(?:[Zz]|[+-][0-9]{2}:?[0-9]{2})\s*$")
        .ok()
});
static URL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    const PART: &str = "(?:[A-Za-z0-9._~!$&'()*+,;=:@-]|%[0-9A-Fa-f]{2})";
    const HOST: &str = "(?:[A-Za-z0-9._~!$&'()*+,;=-]|%[0-9A-Fa-f]{2})";
    Regex::new(&format!(
        r"^[A-Za-z][A-Za-z0-9+.-]*:(?://(?:{PART}*@)?(?:\[[0-9A-Fa-f:.vV]+\]|{HOST}*)(?::[0-9]*)?(?:/{PART}*)*|/?{PART}*(?:/{PART}*)*)(?:\?(?:{PART}|[/?])*)?(?:\#(?:{PART}|[/?])*)?$"
    ))
    .ok()
});
static EMAIL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    const ATOM: &str = "[A-Za-z0-9!#$%&'*+/=?^_`{|}~-]+";
    const COMMENT: &str = r"(?:\([^()]*\))?";
    const LABEL: &str = "[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?";
    Regex::new(&format!(
        r#"^\s*{COMMENT}(?:{ATOM}(?:\.{ATOM})*|"(?:[^"\\]|\\.)*"){COMMENT}@{COMMENT}(?:{LABEL}(?:\.{LABEL})*\.?|\[[^\[\]\\]*\]){COMMENT}\s*$"#
    ))
    .ok()
});

const RESERVED: [&str; 3] = ["com.docker.", "io.docker.", "org.dockerproject."];

fn matches(pattern: &LazyLock<Option<Regex>>, value: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(value))
}

pub(super) fn is_absolute(path: &str) -> bool {
    let mut characters = path.chars();
    match characters.next() {
        Some('/' | '$') => true,
        Some(first) => first.is_ascii_alphabetic() && characters.next() == Some(':'),
        None => false,
    }
}

pub(super) fn is_label_key(key: &str) -> bool {
    matches(&LABEL_KEY, key)
        && !key.contains("..")
        && !key.contains("--")
        && !RESERVED.iter().any(|prefix| key.starts_with(prefix))
}

pub(super) fn is_semver(value: &str) -> bool {
    matches(&SEMVER, value)
}

pub(super) fn is_hash(value: &str) -> bool {
    matches(&HASH, value)
}

pub(super) fn is_url(value: &str) -> bool {
    matches(&URL, value)
}

pub(super) fn is_email(value: &str) -> bool {
    matches(&EMAIL, value)
}

pub(super) fn is_license(value: &str) -> bool {
    super::super::licenses::LICENSES
        .binary_search(&value.trim_end())
        .is_ok()
}

pub(super) fn is_rfc3339(value: &str) -> bool {
    let Some(parts) = TIME.as_ref().and_then(|pattern| pattern.captures(value)) else {
        return false;
    };
    let number = |group: usize| {
        parts
            .get(group)
            .and_then(|part| part.as_str().parse::<u64>().ok())
            .unwrap_or(u64::MAX)
    };
    let (year, month, day) = (number(1), number(2), number(3));
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    (1..=days).contains(&day) && number(4) < 24 && number(5) < 60 && number(6) <= 60
}
