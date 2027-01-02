use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

static ASSIGNED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)^[ \t]*(?:export[ \t]+)?([A-Za-z][A-Za-z0-9_]*)[ \t]*=[ \t]*(?:"([^"\r\n]*)"|'([^'\r\n]*)'|([^\s"'#]\S*))"#,
    )
    .ok()
});
static REFERENCE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^\$|\$[{(]|\$[A-Z_]{3}").ok());
static HEADER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#""(?:alg|typ)"\s*:\s*""#).ok());

const SECRET_WORDS: [&str; 13] = [
    "SECRET",
    "TOKEN",
    "PASSWORD",
    "PASSWD",
    "PASSPHRASE",
    "APIKEY",
    "API_KEY",
    "ACCESS_KEY",
    "PRIVATE_KEY",
    "ENCRYPTION_KEY",
    "SIGNING_KEY",
    "AUTH_KEY",
    "CREDENTIAL",
];
const PUBLIC_WORDS: [&str; 3] = ["PUBLIC", "PUBLISHABLE", "ANON"];
const OTHER_ENDS: [&str; 15] = [
    "_ALGORITHM",
    "_ARN",
    "_AUDIENCE",
    "_EXPIRES",
    "_EXPIRY",
    "_FILE",
    "_HEADER",
    "_ID",
    "_ISSUER",
    "_LENGTH",
    "_NAME",
    "_PATH",
    "_REF",
    "_TTL",
    "_URL",
];
const FILLERS: [&str; 20] = [
    "0123456789",
    "123456789",
    "abcdefgh",
    "change",
    "dummy",
    "encrypted:",
    "example",
    "fake",
    "foobar",
    "generate",
    "insert",
    "lorem",
    "placeholder",
    "replace",
    "sample",
    "secret",
    "test",
    "todo",
    "xxxx",
    "your",
];
const SHORTEST: usize = 16;
const LEAST_BITS: f64 = 3.2;
const PUBLIC_CLAIMS: [&str; 3] = [
    r#""role":"anon""#,
    r#""sub":"1234567890""#,
    r#""iss":"supabase-demo""#,
];

fn names_a_secret(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    SECRET_WORDS.iter().any(|word| name.contains(word))
        && !PUBLIC_WORDS.iter().any(|word| name.contains(word))
        && !OTHER_ENDS.iter().any(|end| name.ends_with(end))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a value of a setting is far shorter than what a float counts exactly"
)]
fn bits_of_a_character(value: &str) -> f64 {
    let mut counts = [0_usize; 256];
    for byte in value.bytes() {
        if let Some(count) = counts.get_mut(usize::from(byte)) {
            *count += 1;
        }
    }
    let length = value.len() as f64;
    counts
        .iter()
        .filter(|count| **count > 0)
        .map(|count| *count as f64 / length)
        .map(|share| -share * share.log2())
        .sum()
}

fn looks_made_by_a_machine(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_+/=.~!@%^&*#$?".contains(c);
    value.len() >= SHORTEST
        && value.chars().all(is_plain)
        && value.contains(|c: char| c.is_ascii_digit())
        && value.contains(|c: char| c.is_ascii_alphabetic())
        && !value.starts_with(['/', '.', '@'])
        && !lower.contains("://")
        && !REFERENCE
            .as_ref()
            .is_some_and(|reference| reference.is_match(value))
        && !FILLERS.iter().any(|filler| lower.contains(filler))
        && bits_of_a_character(value) >= LEAST_BITS
}

fn may_assign_a_secret(line: &str) -> bool {
    line.split_once('=').is_some_and(|(name, value)| {
        value.len() >= SHORTEST && names_a_secret(name.split_whitespace().last().unwrap_or(""))
    })
}

pub(super) fn find(text: &str) -> Vec<Range<usize>> {
    if !text.split('\n').any(may_assign_a_secret) {
        return Vec::new();
    }
    let Some(assigned) = ASSIGNED.as_ref() else {
        return Vec::new();
    };
    assigned
        .captures_iter(text)
        .filter_map(|found| {
            let name = found.get(1)?.as_str();
            let value = (2..=4).find_map(|group| found.get(group))?;
            (names_a_secret(name) && looks_made_by_a_machine(value.as_str())).then(|| value.range())
        })
        .collect()
}

fn part(token: &str, at: usize) -> Option<String> {
    use base64::Engine;
    let part = token.split('.').nth(at)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(part)
        .ok()?;
    String::from_utf8(bytes).ok()
}

fn claims(token: &str) -> Option<String> {
    let header = part(token, 0)?;
    let claims = part(token, 1)?;
    let is_token = HEADER.as_ref()?.is_match(&header) && claims.trim_start().starts_with('{');
    is_token.then(|| claims.split_whitespace().collect())
}

fn is_public(claims: &str) -> bool {
    PUBLIC_CLAIMS.iter().any(|claim| claims.contains(claim))
}

pub(super) fn is_a_private_web_token(token: &str) -> bool {
    claims(token).is_some_and(|claims| !is_public(&claims))
}

pub(super) fn is_a_public_web_token(value: &str) -> bool {
    claims(value).is_some_and(|claims| is_public(&claims))
}

#[cfg(test)]
mod tests {
    use super::find;

    fn values(text: &str) -> Vec<&str> {
        let found = find(text).into_iter();
        found.filter_map(|range| text.get(range)).collect()
    }

    #[test]
    fn a_made_value_under_a_secret_name_is_a_secret() {
        let made = ["q7Rk2mZ9", "vX4pLs8W", "tN1cYb6H"].concat();
        for line in [
            format!("SESSION_SECRET={made}"),
            format!("export DB_PASSWORD=\"{made}\""),
            format!("  api_key = '{made}' # a"),
        ] {
            assert_eq!(values(&line), [made.as_str()], "{line}");
        }
    }

    #[test]
    fn a_password_may_hold_any_sign_of_a_keyboard() {
        for sign in "-_+/=.~!@%^&*#$?".chars() {
            let made = format!("q7Rk2mZ9{sign}vX4pLs8W{sign}tN1");
            for line in [
                format!("DB_PASSWORD={made}"),
                format!("DB_PASSWORD='{made}'"),
            ] {
                assert_eq!(values(&line), [made.as_str()], "{line}");
            }
        }
    }

    #[test]
    fn a_name_or_a_value_that_is_no_secret_stays_quiet() {
        let made = ["q7Rk2mZ9", "vX4pLs8W", "tN1cYb6H"].concat();
        for line in [
            format!("BUILD_HASH={made}"),
            format!("NEXT_PUBLIC_API_KEY={made}"),
            format!("SECRET_NAME={made}"),
            format!("API_TOKEN_URL=https://a.b/{made}"),
            format!("API_TOKEN=${{{made}}}"),
            format!("API_TOKEN={made}${{OTHER}}"),
            format!("API_TOKEN={made}$OTHER"),
            format!("API_TOKEN=\"$(cat {made})\""),
            format!("PASSWORD_HASH='$2b$10${made}'"),
            "API_TOKEN=your-token-goes-here-1".to_owned(),
            "API_TOKEN=aaaaaaaaaaaaaaaaaaaaaa11".to_owned(),
            "API_TOKEN=changeme12345678901".to_owned(),
            "API_TOKEN=".to_owned(),
            "API_TOKEN=op://vault/item1/field22".to_owned(),
        ] {
            assert_eq!(values(&line), Vec::<&str>::new(), "{line}");
        }
    }
}
