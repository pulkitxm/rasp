use std::ops::Range;
use std::sync::LazyLock;

use crate::ruby_regex::Regexp;

static ABSOLUTE: LazyLock<Regexp> = LazyLock::new(|| {
    let escaped = r"%[a-fA-F\d]{2}";
    let unreserved = r"\-_.!~*'()a-zA-Z\d";
    let uric = format!(r"(?:[{unreserved};/?:@&=+$,\[\]]|{escaped})");
    let opaque = format!(r"(?:[{unreserved};?:@&=+$,]|{escaped}){uric}*");
    let ipv4 = r"\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}";
    let hex = r"[a-fA-F\d]{1,4}";
    let hexes = format!(r"(?:{hex}:)*{hex}");
    let tail = format!(r"(?:{hex}:)*(?:{hex}|{ipv4})");
    let ipv6 = format!(r"\[(?:{tail}|(?:{hexes})?::(?:{tail})?)\]");
    let host = format!(r"(?:(?:[a-zA-Z0-9\-.]|%\h\h)+|{ipv4}|{ipv6})");
    let user = format!(r"(?:[{unreserved};:&=+$,]|{escaped})*");
    let segment = format!(r"(?:[{unreserved}:@&=+$,;]|{escaped})*");
    let path = format!(r"/{segment}(?:/{segment})*");
    let pattern = format!(
        r"\A[a-zA-Z][\-+.a-zA-Z\d]*:(?:{opaque}|(?://(?:(?:{user}@)?{host}(?::\d*)?)?|(?!//))(?:{path})?(?:\?{uric}*)?)(?:\#{uric}*)?"
    );
    Regexp::new(&pattern, "")
});

static VALID: LazyLock<Regexp> = LazyLock::new(|| {
    let segment = r"(?:%\h\h|[!$&-.0-9:;=@A-Z_a-z~/])";
    let user = r"(?:%\h\h|[!$&-.0-9:;=A-Z_a-z~])*";
    let name = r"(?:%\h\h|[!$&-.0-9;=A-Z_a-z~])*";
    let octet = r"(?:[1-9]\d|1\d{2}|2[0-4]\d|25[0-5]|\d)";
    let hex = r"\h{1,4}";
    let last = format!(r"(?:{hex}:{hex}|{octet}\.{octet}\.{octet}\.{octet})");
    let ipv6 = [
        format!(r"(?:{hex}:){{6}}{last}"),
        format!(r"::(?:{hex}:){{5}}{last}"),
        format!(r"{hex}::(?:{hex}:){{4}}{last}"),
        format!(r"(?:(?:{hex}:)?{hex})?::(?:{hex}:){{3}}{last}"),
        format!(r"(?:(?:{hex}:){{0,2}}{hex})?::(?:{hex}:){{2}}{last}"),
        format!(r"(?:(?:{hex}:){{0,3}}{hex})?::{hex}:{last}"),
        format!(r"(?:(?:{hex}:){{0,4}}{hex})?::{last}"),
        format!(r"(?:(?:{hex}:){{0,5}}{hex})?::{hex}"),
        format!(r"(?:(?:{hex}:){{0,6}}{hex})?::"),
    ]
    .join("|");
    let literal = format!(r"\[(?:{ipv6}|v\h+\.[!$&-.0-9:;=A-Z_a-z~]+)\]");
    Regexp::new(
        &format!(
            r"\A([A-Za-z][+\-.0-9A-Za-z]*):(?://(?:{user}@)?(?:{literal}|{name})(?::\d*)?(?:/{segment}*)?|/(?:(?!/){segment}+)?|((?!/){segment}+)|)(\?[^#]*)?(#(?:%\h\h|[!$&-.0-9:;=@A-Z_a-z~/?])*)?\z"
        ),
        "",
    )
});

crate::regexes! {
    MAIL_ADDRESSES = r"\A(?:[^@,;]+@[^@,;]+(?:\z|[,;]))*\z";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validity {
    Valid,
    Invalid,
    Raises,
}

#[must_use]
pub fn validity(text: &str) -> Validity {
    let Some(found) = VALID.captures(text) else {
        return Validity::Invalid;
    };
    let group = |index: usize| found.get(index).map(|group| group.as_str());
    let (opaque, query, fragment) = (group(2), group(3), group(4));
    match group(1).unwrap_or_default().to_ascii_lowercase().as_str() {
        "ldap" | "ldaps" if opaque.is_some() || fragment.is_some() => Validity::Invalid,
        "ftp" if opaque.is_some() => Validity::Invalid,
        "mailto" if !opaque.map_or(query.is_some(), |to| MAIL_ADDRESSES.is_match(to)) => {
            Validity::Raises
        }
        _ => Validity::Valid,
    }
}

fn starts_with_scheme(text: &str, schemes: Option<&[String]>) -> bool {
    schemes.map_or_else(
        || text.starts_with(|c: char| c.is_ascii_alphabetic()),
        |schemes| {
            schemes.iter().any(|scheme| {
                text.strip_prefix(scheme.as_str())
                    .is_some_and(|rest| rest.starts_with(':'))
            })
        },
    )
}

#[must_use]
pub fn find_uris(line: &str, schemes: Option<&[String]>) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    if !line.contains(':') {
        return found;
    }
    for (at, _) in line.char_indices() {
        if found.last().is_some_and(|last| at < last.end) {
            continue;
        }
        let rest = &line[at..];
        if starts_with_scheme(rest, schemes)
            && let Some(uri) = ABSOLUTE.find(rest)
        {
            found.push(at..at + uri.end());
        }
    }
    found
}
