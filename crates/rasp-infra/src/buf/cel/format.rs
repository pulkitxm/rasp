/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::value::{Answer, Trouble, Value, fault};

const SECOND: i64 = 1_000_000_000;
const PRECISION: usize = 6;
const MAX_PRECISION: usize = 100;

pub(super) fn double(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else if value.is_infinite() {
        let sign = if value < 0.0 { "-" } else { "" };
        format!("{sign}Infinity")
    } else {
        value.to_string()
    }
}

fn exponent(value: f64, precision: usize) -> String {
    let shown = format!("{value:.precision$e}");
    let (digits, exponent) = shown.split_once('e').unwrap_or((&shown, "0"));
    let (sign, exponent) = match exponent.strip_prefix('-') {
        Some(exponent) => ('-', exponent),
        None => ('+', exponent),
    };
    format!("{digits}e{sign}{exponent:0>2}")
}

fn shortest(digits: &str, plain: String) -> String {
    let (digits, exponent) = digits.split_once('e').unwrap_or((digits, "0"));
    let size: i32 = exponent.parse().unwrap_or_default();
    if (-4..6).contains(&size) {
        return plain;
    }
    let sign = if size < 0 { '-' } else { '+' };
    format!("{digits}e{sign}{:0>2}", size.unsigned_abs())
}

fn not_finite(value: f64) -> String {
    let shown = match value {
        value if value.is_nan() => "NaN",
        value if value < 0.0 => "-Inf",
        _ => "+Inf",
    };
    shown.to_owned()
}

const RAW: u32 = 0x0010_ff00;

pub(in super::super) fn general(value: f64) -> String {
    if value.is_finite() {
        shortest(&format!("{value:e}"), value.to_string())
    } else {
        not_finite(value)
    }
}

pub(in super::super) fn general_single(value: f32) -> String {
    if value.is_finite() {
        shortest(&format!("{value:e}"), value.to_string())
    } else {
        not_finite(value.into())
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "durations are printed the way the reference does it"
)]
pub(super) fn duration(nanos: i64) -> String {
    let (seconds, rest) = (nanos.wrapping_div(SECOND), nanos.wrapping_rem(SECOND));
    let value = seconds as f64 + rest as f64 / 1e9;
    format!("{value}s")
}

fn marked(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        output.push_str(chunk.valid());
        let raw = chunk.invalid().iter();
        output.extend(raw.filter_map(|byte| char::from_u32(RAW + u32::from(*byte))));
    }
    output
}

pub(in super::super) fn raw(symbol: char) -> Option<u8> {
    u32::from(symbol)
        .checked_sub(RAW)
        .and_then(|byte| u8::try_from(byte).ok())
}

pub(in super::super) fn lossy(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        output.push_str(chunk.valid());
        output.extend(chunk.invalid().iter().map(|_| '\u{fffd}'));
    }
    output
}

fn list(items: &[Value], output: &mut Vec<u8>) -> Answer<()> {
    output.push(b'[');
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            output.extend_from_slice(b", ");
        }
        show(item, output)?;
    }
    output.push(b']');
    Ok(())
}

fn map(entries: &[(Value, Value)], output: &mut Vec<u8>) -> Answer<()> {
    let mut shown = Vec::with_capacity(entries.len());
    for (key, value) in entries {
        let (mut left, mut right) = (Vec::new(), Vec::new());
        show(key, &mut left)?;
        show(value, &mut right)?;
        shown.push((left, right));
    }
    shown.sort();
    let same = |pair: &[(Vec<u8>, Vec<u8>)]| matches!(pair, [left, right] if left.0 == right.0);
    if shown.windows(2).any(same) {
        return Err(Trouble::Unsure);
    }
    output.push(b'{');
    for (index, (key, value)) in shown.iter().enumerate() {
        if index > 0 {
            output.extend_from_slice(b", ");
        }
        output.extend_from_slice(key);
        output.extend_from_slice(b": ");
        output.extend_from_slice(value);
    }
    output.push(b'}');
    Ok(())
}

fn show(value: &Value, output: &mut Vec<u8>) -> Answer<()> {
    let text = match value {
        Value::Null => "null".to_owned(),
        Value::Bool(value) => value.to_string(),
        Value::Int(value) => value.to_string(),
        Value::Uint(value) => value.to_string(),
        Value::Double(value) => double(*value),
        Value::Text(text) | Value::Type(text) => text.to_string(),
        Value::Bytes(bytes) => {
            output.extend_from_slice(bytes);
            return Ok(());
        }
        Value::Duration(nanos) => duration(*nanos),
        Value::Timestamp(seconds, nanos) => super::time::show(*seconds, *nanos),
        Value::List(items) => return list(items, output),
        Value::Map(entries) => return map(entries, output),
        Value::Message(_) => return refuse(b's', value),
    };
    output.extend_from_slice(text.as_bytes());
    Ok(())
}

fn refuse<T>(clause: u8, value: &Value) -> Answer<T> {
    let message = super::literals::clause(clause).map_or("", |(_, message)| message);
    fault(format!(
        "error during formatting: {message}, was given {}",
        value.type_name()
    ))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut output, byte| {
        _ = write!(output, "{byte:02x}");
        output
    })
}

fn based(value: &Value, clause: u8) -> Option<String> {
    let (negative, size) = match value {
        Value::Bool(value) if clause == b'b' => (false, u64::from(*value)),
        Value::Int(value) => (*value < 0, value.unsigned_abs()),
        Value::Uint(value) => (false, *value),
        Value::Text(text) if clause == b'x' => return Some(hex(text.as_bytes())),
        Value::Bytes(bytes) if clause == b'x' => return Some(hex(bytes)),
        _ => return None,
    };
    let sign = if negative { "-" } else { "" };
    Some(match clause {
        b'b' => format!("{sign}{size:b}"),
        b'o' => format!("{sign}{size:o}"),
        _ => format!("{sign}{size:x}"),
    })
}

#[expect(
    clippy::cast_precision_loss,
    reason = "numbers are printed the way the reference does it"
)]
fn numeric(value: &Value, clause: u8, precision: usize) -> Option<String> {
    let float = match value {
        Value::Int(value) => *value as f64,
        Value::Uint(value) => *value as f64,
        Value::Double(value) => *value,
        _ => return None,
    };
    if clause == b'd' {
        return Some(match value {
            Value::Int(value) => value.to_string(),
            Value::Uint(value) => value.to_string(),
            _ => double(float),
        });
    }
    if !float.is_finite() {
        return Some(double(float));
    }
    Some(if clause == b'f' {
        format!("{float:.precision$}")
    } else {
        exponent(float, precision)
    })
}

fn formatted(value: &Value, clause: u8, precision: usize, output: &mut Vec<u8>) -> Answer<()> {
    let shown = match clause {
        b's' => return show(value, output),
        b'd' | b'f' | b'e' => numeric(value, clause, precision),
        b'X' => based(value, b'x').map(|text| text.to_ascii_uppercase()),
        _ => based(value, clause),
    };
    match shown {
        Some(text) => {
            output.extend_from_slice(text.as_bytes());
            Ok(())
        }
        None => refuse(clause, value),
    }
}

pub(super) fn format(text: &str, args: &[Value]) -> Answer {
    let mut rest = text.as_bytes();
    let count = args.len();
    let mut args = args.iter().enumerate();
    let mut output = Vec::with_capacity(text.len());
    let start = "could not parse formatting clause";
    while let Some((first, after)) = rest.split_first() {
        rest = after;
        if *first != b'%' {
            output.push(*first);
            continue;
        }
        if let Some(after) = rest.strip_prefix(b"%") {
            output.push(b'%');
            rest = after;
            continue;
        }
        let Some((_, value)) = args.next() else {
            return fault(format!("index {count} out of range"));
        };
        if rest.is_empty() {
            return fault("unexpected end of string");
        }
        let size = super::literals::precision(rest).or_else(|message| {
            fault(format!("{start}: error while parsing precision: {message}"))
        })?;
        let digits = rest.get(1..size).unwrap_or_default();
        let digits = std::str::from_utf8(digits).unwrap_or_default();
        let precision = digits.parse().unwrap_or(PRECISION).min(MAX_PRECISION);
        let byte = rest.get(size).copied().unwrap_or_default();
        if super::literals::clause(byte).is_none() {
            let shown = char::from(byte);
            return fault(format!(
                "{start}: unrecognized formatting clause \"{shown}\""
            ));
        }
        formatted(value, byte, precision, &mut output)?;
        rest = rest.get(size + 1..).unwrap_or_default();
    }
    Ok(Value::text(marked(&output)))
}
