/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::rc::Rc;

use super::value::{Answer, Trouble, Value, fault};

fn bytes_of(value: &Value) -> Option<&[u8]> {
    match value {
        Value::Text(text) => Some(text.as_bytes()),
        Value::Bytes(bytes) => Some(bytes),
        _ => None,
    }
}

fn find(whole: &[u8], part: &[u8]) -> Option<usize> {
    if part.is_empty() {
        return Some(0);
    }
    whole.windows(part.len()).position(|found| found == part)
}

fn rfind(whole: &[u8], part: &[u8]) -> Option<usize> {
    whole.windows(part.len()).rposition(|found| found == part)
}

fn within(name: &str, whole: &[u8], part: &[u8]) -> bool {
    match name {
        "startsWith" => whole.starts_with(part),
        "endsWith" => whole.ends_with(part),
        _ => find(whole, part).is_some(),
    }
}

fn outside<T>(index: i64) -> Answer<T> {
    fault(format!("index out of range: {index}"))
}

fn number(size: usize) -> Value {
    Value::Int(i64::try_from(size).unwrap_or(i64::MAX))
}

fn byte_at(text: &str, index: usize) -> Option<usize> {
    let ends = std::iter::once(text.len());
    let mut places = text.char_indices().map(|(at, _)| at).chain(ends);
    places.nth(index)
}

fn index_of(text: &str, part: &str, offset: Option<i64>, last: bool) -> Answer {
    let size = text.chars().count();
    let from = match offset {
        Some(offset) => match usize::try_from(offset) {
            Ok(offset) => offset,
            Err(_) => return outside(offset),
        },
        None if last && part.is_empty() => size,
        None if last => size.saturating_sub(1),
        None => 0,
    };
    if part.is_empty() {
        return Ok(number(from.min(size)));
    }
    let start = if from < size {
        byte_at(text, from)
    } else {
        None
    };
    let found = start.and_then(|start| {
        if last {
            let end = (start + part.len()).min(text.len());
            rfind(text.as_bytes().get(..end)?, part.as_bytes())
        } else {
            let rest = text.as_bytes().get(start..)?;
            Some(start + find(rest, part.as_bytes())?)
        }
    });
    Ok(match found.and_then(|at| text.get(..at)) {
        Some(before) => number(before.chars().count()),
        None => Value::Int(-1),
    })
}

fn position(text: &str, index: i64) -> Answer<usize> {
    let at = usize::try_from(index)
        .ok()
        .and_then(|index| byte_at(text, index));
    at.map_or_else(|| outside(index), Ok)
}

fn substring(text: &str, start: i64, end: Option<i64>) -> Answer {
    if let Some(end) = end.filter(|end| start > *end) {
        return fault(format!(
            "invalid substring range. start: {start}, end: {end}"
        ));
    }
    let from = position(text, start)?;
    let to = end.map_or(Ok(text.len()), |end| position(text, end))?;
    Ok(Value::text(text.get(from..to).unwrap_or_default()))
}

fn character(text: &str, index: i64) -> Answer {
    let at = position(text, index)?;
    let found = text.get(at..).and_then(|rest| rest.chars().next());
    Ok(Value::text(found.map_or_default(String::from)))
}

fn replace(text: &str, [old, new]: [&str; 2], count: i64) -> Value {
    Value::text(match usize::try_from(count) {
        Ok(count) => text.replacen(old, new, count),
        Err(_) => text.replace(old, new),
    })
}

fn split(text: &str, separator: &str, count: i64) -> Value {
    let limit = usize::try_from(count).unwrap_or(usize::MAX);
    let mut items: Vec<Value> = Vec::new();
    if limit == 0 {
        return Value::List(Rc::new(items));
    }
    if separator.is_empty() {
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            if items.len() + 1 == limit {
                break;
            }
            let (one, after) = rest
                .split_at_checked(first.len_utf8())
                .unwrap_or((rest, ""));
            items.push(Value::text(one));
            rest = after;
        }
        if !rest.is_empty() {
            items.push(Value::text(rest));
        }
    } else {
        items.extend(text.splitn(limit, separator).map(Value::text));
    }
    Value::List(Rc::new(items))
}

fn join(items: &[Value], separator: &str) -> Answer {
    let mut output = String::new();
    for (index, item) in items.iter().enumerate() {
        let Value::Text(text) = item else {
            return Err(match item {
                _ if index == 0 => Trouble::Mismatch,
                _ if item.is_number() || matches!(item, Value::Bool(_)) => {
                    Trouble::Fault(format!("join: invalid input: {}", item.plain()))
                }
                _ => Trouble::Unsure,
            });
        };
        if index > 0 {
            output.push_str(separator);
        }
        output.push_str(text);
    }
    Ok(Value::text(output))
}

fn quote(text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 2);
    output.push('"');
    for c in text.chars() {
        match c {
            '\u{7}' => output.push_str("\\a"),
            '\u{8}' => output.push_str("\\b"),
            '\u{c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{b}' => output.push_str("\\v"),
            '\\' => output.push_str("\\\\"),
            '"' => output.push_str("\\\""),
            c => output.push(c),
        }
    }
    output.push('"');
    output
}

fn single(name: &str, text: &str) -> Option<String> {
    Some(match name {
        "lowerAscii" => text.to_ascii_lowercase(),
        "upperAscii" => text.to_ascii_uppercase(),
        "trim" => text.trim().to_owned(),
        "reverse" => text.chars().rev().collect(),
        "strings.quote" => quote(text),
        _ => return None,
    })
}

pub(super) fn call(name: &str, args: &[Value]) -> Answer {
    match (name, args) {
        ("contains" | "startsWith" | "endsWith", [whole, part]) => {
            let (whole, part) = bytes_of(whole)
                .zip(bytes_of(part))
                .ok_or(Trouble::Mismatch)?;
            Ok(Value::Bool(within(name, whole, part)))
        }
        ("charAt", [Value::Text(text), Value::Int(index)]) => character(text, *index),
        ("indexOf" | "lastIndexOf", [Value::Text(text), Value::Text(part)]) => {
            index_of(text, part, None, name == "lastIndexOf")
        }
        ("indexOf" | "lastIndexOf", [Value::Text(text), Value::Text(part), Value::Int(offset)]) => {
            index_of(text, part, Some(*offset), name == "lastIndexOf")
        }
        ("substring", [Value::Text(text), Value::Int(start)]) => substring(text, *start, None),
        ("substring", [Value::Text(text), Value::Int(start), Value::Int(end)]) => {
            substring(text, *start, Some(*end))
        }
        ("replace", [Value::Text(text), Value::Text(old), Value::Text(new)]) => {
            Ok(replace(text, [old, new], -1))
        }
        (
            "replace",
            [
                Value::Text(text),
                Value::Text(old),
                Value::Text(new),
                Value::Int(count),
            ],
        ) => Ok(replace(text, [old, new], *count)),
        ("split", [Value::Text(text), Value::Text(separator)]) => Ok(split(text, separator, -1)),
        ("split", [Value::Text(text), Value::Text(separator), Value::Int(count)]) => {
            Ok(split(text, separator, *count))
        }
        ("join", [Value::List(items)]) => join(items, ""),
        ("join", [Value::List(items), Value::Text(separator)]) => join(items, separator),
        ("format", [Value::Text(text), Value::List(items)]) => super::format::format(text, items),
        (_, [Value::Text(text)]) => single(name, text).map(Value::text).ok_or(Trouble::Mismatch),
        _ => Err(Trouble::Mismatch),
    }
}
