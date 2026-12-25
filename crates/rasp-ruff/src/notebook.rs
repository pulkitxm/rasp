use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::value::RawValue;

pub fn in_order(read: &[u8], fixed: Vec<u8>) -> Vec<u8> {
    sort_notebook(&fixed, &wide_integers(read)).unwrap_or(fixed)
}

fn sorted(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            serde_json::Value::Object(
                entries
                    .into_iter()
                    .map(|(key, value)| (key, sorted(value)))
                    .collect(),
            )
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(sorted).collect())
        }
        other => other,
    }
}

struct WideInteger {
    pointer: String,
    digits: String,
}

fn wide_integers(notebook: &[u8]) -> Vec<WideInteger> {
    let mut found = Vec::new();
    let long = notebook
        .split(|byte| !byte.is_ascii_digit())
        .any(|digits| digits.len() > 18);
    if long
        && serde_json::from_slice::<serde_json::Value>(notebook).is_ok()
        && let Ok(text) = std::str::from_utf8(notebook)
    {
        collect_wide_integers(text, String::new(), &mut found);
    }
    found
}

fn collect_wide_integers(raw: &str, pointer: String, found: &mut Vec<WideInteger>) {
    let raw = raw.trim();
    if raw.starts_with('{') {
        let fields: BTreeMap<String, &RawValue> = serde_json::from_str(raw).unwrap_or_default();
        for (key, value) in fields {
            let key = key.replace('~', "~0").replace('/', "~1");
            collect_wide_integers(value.get(), format!("{pointer}/{key}"), found);
        }
    } else if raw.starts_with('[') {
        let items: Vec<&RawValue> = serde_json::from_str(raw).unwrap_or_default();
        for (index, value) in items.into_iter().enumerate() {
            collect_wide_integers(value.get(), format!("{pointer}/{index}"), found);
        }
    } else if raw
        .bytes()
        .all(|byte| byte == b'-' || byte.is_ascii_digit())
        && raw.parse::<i64>().is_err()
        && raw.parse::<u64>().is_err()
    {
        found.push(WideInteger {
            pointer,
            digits: raw.to_owned(),
        });
    }
}

fn sort_notebook(bytes: &[u8], integers: &[WideInteger]) -> Option<Vec<u8>> {
    let mut value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if !value.get("cells").is_some_and(serde_json::Value::is_array) {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mark = ('\u{E000}'..='\u{F8FF}').find(|private| !text.contains(*private))?;
    for (index, integer) in integers.iter().enumerate() {
        if let Some(rounded) = value
            .pointer_mut(&integer.pointer)
            .filter(|now| now.is_f64())
        {
            *rounded = format!("{mark}{index}").into();
        }
    }
    let mut out = Vec::with_capacity(bytes.len());
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    sorted(value).serialize(&mut serializer).ok()?;
    if !integers.is_empty() {
        let text = String::from_utf8(out).ok()?;
        let quoted = format!("\"{mark}");
        let mut parts = text.split(&quoted);
        let mut exact = parts.next()?.to_owned();
        for part in parts {
            let (index, rest) = part.split_once('"')?;
            exact.push_str(&integers.get(index.parse::<usize>().ok()?)?.digits);
            exact.push_str(rest);
        }
        out = exact.into_bytes();
    }
    if bytes.ends_with(b"\n") {
        out.push(b'\n');
    }
    Some(out)
}
