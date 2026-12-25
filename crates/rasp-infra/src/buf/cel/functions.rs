/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::rc::Rc;

use super::net;
use super::strings;
use super::time::{self, Civil, MAX_SECONDS, MIN_SECONDS};
use super::value::{Answer, Trouble, Value, fault};
use crate::buf::names::quote;

const SECOND: i64 = 1_000_000_000;
pub(super) const NO_OVERLOAD: &str = "no such overload";
const INTEGER: &str = "integer overflow";
const UNSIGNED: &str = "unsigned integer overflow";
const TIMESTAMP: &str = "timestamp overflow";
const TWO_TO_64: f64 = 18_446_744_073_709_551_616.0;
const TWO_TO_63: f64 = 9_223_372_036_854_775_808.0;

fn checked(value: Option<i64>, message: &str) -> Answer {
    value.map_or_else(|| fault(message), |value| Ok(Value::Int(value)))
}

fn unsigned(value: Option<u64>) -> Answer {
    value.map_or_else(|| fault(UNSIGNED), |value| Ok(Value::Uint(value)))
}

fn lasting(value: Option<i64>) -> Answer {
    value.map_or_else(|| fault(INTEGER), |value| Ok(Value::Duration(value)))
}

fn moved(seconds: i64, nanos: i64, by: i128) -> Answer {
    let total = i128::from(seconds) * i128::from(SECOND) + i128::from(nanos) + by;
    let second = i128::from(SECOND);
    let seconds = i64::try_from(total.div_euclid(second)).unwrap_or(i64::MAX);
    let nanos = i64::try_from(total.rem_euclid(second)).unwrap_or_default();
    if (MIN_SECONDS..=MAX_SECONDS).contains(&seconds) {
        Ok(Value::Timestamp(seconds, nanos))
    } else {
        fault(TIMESTAMP)
    }
}

fn difference(left: (i64, i64), right: (i64, i64)) -> Answer {
    let seconds = (left.0 - right.0).checked_mul(SECOND);
    let total = seconds.and_then(|seconds| seconds.checked_add(left.1 - right.1));
    total.map_or_else(|| fault(INTEGER), |value| Ok(Value::Duration(value)))
}

fn joined<T: Clone>(left: &[T], right: &[T]) -> Vec<T> {
    let mut output = Vec::with_capacity(left.len() + right.len());
    output.extend_from_slice(left);
    output.extend_from_slice(right);
    output
}

fn add(left: &Value, right: &Value) -> Answer {
    match (left, right) {
        (Value::Int(left), Value::Int(right)) => checked(left.checked_add(*right), INTEGER),
        (Value::Uint(left), Value::Uint(right)) => unsigned(left.checked_add(*right)),
        (Value::Double(left), Value::Double(right)) => Ok(Value::Double(left + right)),
        (Value::Text(left), Value::Text(right)) => Ok(Value::text(format!("{left}{right}"))),
        (Value::Bytes(left), Value::Bytes(right)) => Ok(Value::Bytes(joined(left, right).into())),
        (Value::List(left), Value::List(right)) => Ok(Value::List(Rc::new(joined(left, right)))),
        (Value::Duration(left), Value::Duration(right)) => lasting(left.checked_add(*right)),
        (Value::Duration(by), Value::Timestamp(seconds, nanos))
        | (Value::Timestamp(seconds, nanos), Value::Duration(by)) => {
            moved(*seconds, *nanos, i128::from(*by))
        }
        _ => Err(Trouble::Mismatch),
    }
}

fn subtract(left: &Value, right: &Value) -> Answer {
    match (left, right) {
        (Value::Int(left), Value::Int(right)) => checked(left.checked_sub(*right), INTEGER),
        (Value::Uint(left), Value::Uint(right)) => unsigned(left.checked_sub(*right)),
        (Value::Double(left), Value::Double(right)) => Ok(Value::Double(left - right)),
        (Value::Duration(left), Value::Duration(right)) => lasting(left.checked_sub(*right)),
        (Value::Timestamp(seconds, nanos), Value::Duration(by)) => {
            moved(*seconds, *nanos, -i128::from(*by))
        }
        (Value::Timestamp(left, nanos), Value::Timestamp(right, others)) => {
            difference((*left, *nanos), (*right, *others))
        }
        _ => Err(Trouble::Mismatch),
    }
}

fn scale(name: &str, left: &Value, right: &Value) -> Answer {
    let by_zero = matches!(right, Value::Int(0) | Value::Uint(0));
    match (name, left, right) {
        ("_*_", Value::Int(left), Value::Int(right)) => checked(left.checked_mul(*right), INTEGER),
        ("_*_", Value::Uint(left), Value::Uint(right)) => unsigned(left.checked_mul(*right)),
        ("_*_", Value::Double(left), Value::Double(right)) => Ok(Value::Double(left * right)),
        ("_/_", Value::Double(left), Value::Double(right)) => Ok(Value::Double(left / right)),
        ("_/_", Value::Int(_), Value::Int(_)) | ("_/_", Value::Uint(_), Value::Uint(_))
            if by_zero =>
        {
            fault("division by zero")
        }
        ("_%_", Value::Int(_), Value::Int(_)) | ("_%_", Value::Uint(_), Value::Uint(_))
            if by_zero =>
        {
            fault("modulus by zero")
        }
        ("_/_", Value::Int(left), Value::Int(right)) => checked(left.checked_div(*right), INTEGER),
        ("_/_", Value::Uint(left), Value::Uint(right)) => unsigned(left.checked_div(*right)),
        ("_%_", Value::Int(left), Value::Int(right)) => checked(left.checked_rem(*right), INTEGER),
        ("_%_", Value::Uint(left), Value::Uint(right)) => unsigned(left.checked_rem(*right)),
        _ => Err(Trouble::Mismatch),
    }
}

fn compared(name: &str, left: &Value, right: &Value) -> Answer {
    if left.is_number() && right.is_number() && (left.is_nan() || right.is_nan()) {
        return Ok(Value::Bool(false));
    }
    let order = left.order(right).ok_or(Trouble::Mismatch)?;
    Ok(Value::Bool(match name {
        "_<_" => order.is_lt(),
        "_<=_" => order.is_le(),
        "_>_" => order.is_gt(),
        _ => order.is_ge(),
    }))
}

fn contains(item: &Value, container: &Value) -> Answer {
    match container {
        Value::List(items) => Ok(Value::Bool(items.iter().any(|found| item.equals(found)))),
        Value::Map(_) => Ok(Value::Bool(container.entry(item).is_some())),
        _ => Err(Trouble::Mismatch),
    }
}

fn size(value: &Value) -> Answer {
    let size = match value {
        Value::Text(text) => text.chars().count(),
        Value::Bytes(bytes) => bytes.len(),
        Value::List(items) => items.len(),
        Value::Map(entries) => entries.len(),
        _ => return Err(Trouble::Mismatch),
    };
    Ok(Value::Int(i64::try_from(size).unwrap_or(i64::MAX)))
}

fn failed(from: &Value, to: &str) -> Answer {
    fault(format!(
        "type conversion error from '{}' to '{to}'",
        from.type_name()
    ))
}

fn signed_digits(text: &str) -> bool {
    text.strip_prefix(['+', '-'])
        .unwrap_or(text)
        .bytes()
        .all(|byte| byte.is_ascii_digit())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the range is checked before the conversion"
)]
fn to_int(value: &Value) -> Answer {
    match value {
        Value::Int(_) => Ok(value.clone()),
        Value::Uint(number) => checked(i64::try_from(*number).ok(), INTEGER),
        Value::Double(number) => {
            let fits = *number > -TWO_TO_63 && *number < TWO_TO_63;
            checked(fits.then_some(*number as i64), INTEGER)
        }
        Value::Duration(nanos) => Ok(Value::Int(*nanos)),
        Value::Timestamp(seconds, _) => Ok(Value::Int(*seconds)),
        Value::Text(text) => match text.parse().ok().filter(|_| signed_digits(text)) {
            Some(number) => Ok(Value::Int(number)),
            None => failed(value, "int"),
        },
        _ => Err(Trouble::Mismatch),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range is checked before the conversion"
)]
fn to_uint(value: &Value) -> Answer {
    match value {
        Value::Uint(_) => Ok(value.clone()),
        Value::Int(number) => unsigned(u64::try_from(*number).ok()),
        Value::Double(number) => {
            let fits = *number >= 0.0 && *number < TWO_TO_64;
            unsigned(fits.then_some(*number as u64))
        }
        Value::Text(text) => {
            let known = text.bytes().all(|byte| byte.is_ascii_digit());
            match text.parse().ok().filter(|_| known) {
                Some(number) => Ok(Value::Uint(number)),
                None => failed(value, "uint"),
            }
        }
        _ => Err(Trouble::Mismatch),
    }
}

fn is_hexadecimal(text: &str) -> bool {
    let plain = text.strip_prefix(['+', '-']).unwrap_or(text);
    plain.starts_with("0x") || plain.starts_with("0X")
}

fn parsed_double(text: &str) -> Option<f64> {
    let plain = text.strip_prefix(['+', '-']).unwrap_or(text);
    let named = ["inf", "infinity", "nan"];
    if named.iter().any(|name| plain.eq_ignore_ascii_case(name)) {
        let signed_nan = plain.len() != text.len() && plain.eq_ignore_ascii_case("nan");
        return text.parse().ok().filter(|_| !signed_nan);
    }
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

#[expect(
    clippy::cast_precision_loss,
    reason = "numbers are converted the way the reference does it"
)]
fn to_double(value: &Value) -> Answer {
    match value {
        Value::Double(_) => Ok(value.clone()),
        Value::Int(number) => Ok(Value::Double(*number as f64)),
        Value::Uint(number) => Ok(Value::Double(*number as f64)),
        Value::Text(text) if is_hexadecimal(text) => Err(Trouble::Unsure),
        Value::Text(text) => match parsed_double(text) {
            Some(number) => Ok(Value::Double(number)),
            None => failed(value, "double"),
        },
        _ => Err(Trouble::Mismatch),
    }
}

fn to_text(value: &Value) -> Answer {
    Ok(Value::text(match value {
        Value::Text(_) => return Ok(value.clone()),
        Value::Bool(flag) => flag.to_string(),
        Value::Int(number) => number.to_string(),
        Value::Uint(number) => number.to_string(),
        Value::Double(number) => super::format::general(*number),
        Value::Duration(nanos) => super::format::duration(*nanos),
        Value::Timestamp(seconds, nanos) => time::show(*seconds, *nanos),
        Value::Bytes(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => return fault("invalid UTF-8 in bytes, cannot convert to string"),
        },
        _ => return Err(Trouble::Mismatch),
    }))
}

fn to_bool(value: &Value) -> Answer {
    let Value::Text(text) = value else {
        return Ok(value.clone());
    };
    match &**text {
        "1" | "t" | "T" | "true" | "TRUE" | "True" => Ok(Value::Bool(true)),
        "0" | "f" | "F" | "false" | "FALSE" | "False" => Ok(Value::Bool(false)),
        _ => failed(value, "bool"),
    }
}

fn to_moment(value: &Value) -> Answer {
    match value {
        Value::Timestamp(..) => Ok(value.clone()),
        Value::Int(seconds) if (MIN_SECONDS..=MAX_SECONDS).contains(seconds) => {
            Ok(Value::Timestamp(*seconds, 0))
        }
        Value::Int(_) => fault(TIMESTAMP),
        Value::Text(text) => match time::timestamp(text) {
            Some((seconds, nanos)) => Ok(Value::Timestamp(seconds, nanos)),
            None => fault(format!("invalid RFC 3339 timestamp {}", quote(text))),
        },
        _ => Err(Trouble::Mismatch),
    }
}

fn converted(name: &str, value: &Value) -> Answer {
    match (name, value) {
        ("int", _) => to_int(value),
        ("uint", _) => to_uint(value),
        ("double", _) => to_double(value),
        ("string", _) => to_text(value),
        ("bool", _) => to_bool(value),
        ("bytes", Value::Text(text)) => Ok(Value::Bytes(text.as_bytes().into())),
        ("bytes", Value::Bytes(_)) | ("duration", Value::Duration(_)) | ("dyn", _) => {
            Ok(value.clone())
        }
        ("duration", Value::Text(text)) => match time::duration(text) {
            Some(nanos) => Ok(Value::Duration(nanos)),
            None => failed(value, "google.protobuf.Duration"),
        },
        ("timestamp", _) => to_moment(value),
        ("type", _) => Ok(Value::Type(value.type_name())),
        _ => Err(Trouble::Mismatch),
    }
}

fn negate(value: &Value) -> Answer {
    match value {
        Value::Int(number) => checked(number.checked_neg(), INTEGER),
        Value::Double(number) => Ok(Value::Double(-number)),
        Value::Duration(nanos) => lasting(nanos.checked_neg()),
        _ => Err(Trouble::Mismatch),
    }
}

fn part(name: &str, moment: &Civil, nanos: i64) -> Option<i64> {
    Some(match name {
        "getDate" => moment.day,
        "getDayOfMonth" => moment.day - 1,
        "getDayOfWeek" => moment.of_week,
        "getDayOfYear" => moment.of_year,
        "getFullYear" => moment.year,
        "getHours" => moment.hour,
        "getMilliseconds" => nanos.div_euclid(1_000_000),
        "getMinutes" => moment.minute,
        "getMonth" => moment.month - 1,
        "getSeconds" => moment.second,
        _ => return None,
    })
}

fn shift(zone: &str) -> Answer<i64> {
    let Some((hours, minutes)) = zone.split_once(':') else {
        let known = matches!(zone, "" | "UTC");
        return if known { Ok(0) } else { Err(Trouble::Unsure) };
    };
    let number = |text: &str| -> Answer<i64> {
        let valid = signed_digits(text) && text.ends_with(|last: char| last.is_ascii_digit());
        let reason = if valid {
            "value out of range"
        } else {
            "invalid syntax"
        };
        let parsed = text.parse().ok().filter(|_| valid);
        parsed.map_or_else(
            || fault(format!("strconv.Atoi: parsing {}: {reason}", quote(text))),
            Ok,
        )
    };
    let (hour, minute) = (number(hours)?, number(minutes)?);
    if !(-23..=23).contains(&hour) {
        return fault(format!(
            "timezone offset hours out of range [-23, 23]: {zone}"
        ));
    }
    if !(0..=59).contains(&minute) {
        return fault(format!(
            "timezone offset minutes out of range [0, 59]: {zone}"
        ));
    }
    let minute = if zone.starts_with('-') {
        -minute
    } else {
        minute
    };
    Ok((hour * 60 + minute) * 60)
}

fn getter(name: &str, value: &Value, zone: Option<&Value>) -> Answer {
    let found = match (value, zone) {
        (Value::Timestamp(seconds, nanos), None) => part(name, &Civil::new(*seconds), *nanos),
        (Value::Timestamp(seconds, nanos), Some(Value::Text(zone))) => {
            part(name, &Civil::new(seconds + shift(zone)?), *nanos)
        }
        (Value::Duration(nanos), None) => {
            let unit = match name {
                "getHours" => 3_600 * SECOND,
                "getMinutes" => 60 * SECOND,
                "getSeconds" => SECOND,
                "getMilliseconds" => 1_000_000,
                _ => return Err(Trouble::Mismatch),
            };
            Some(nanos.wrapping_div(unit))
        }
        _ => None,
    };
    found.map(Value::Int).ok_or(Trouble::Mismatch)
}

fn is_infinite(value: f64, sign: i64) -> bool {
    value.is_infinite() && (sign == 0 || (sign > 0) == (value > 0.0))
}

fn network(name: &str, args: &[Value]) -> Option<bool> {
    let (Value::Text(text), rest) = args.split_first()? else {
        return None;
    };
    Some(match (name, rest) {
        ("isEmail", []) => net::is_email(text),
        ("isHostname", []) => net::is_hostname(text),
        ("isUri", []) => net::is_uri(text),
        ("isUriRef", []) => net::is_uri_ref(text),
        ("isHostAndPort", [Value::Bool(required)]) => net::is_host_and_port(text, *required),
        ("isIp", []) => net::is_ip(text, 0),
        ("isIp", [Value::Int(version)]) => net::is_ip(text, *version),
        ("isIpPrefix", []) => net::is_prefix(text, 0, false),
        ("isIpPrefix", [Value::Bool(strict)]) => net::is_prefix(text, 0, *strict),
        ("isIpPrefix", [Value::Int(version)]) => net::is_prefix(text, *version, false),
        ("isIpPrefix", [Value::Int(version), Value::Bool(strict)]) => {
            net::is_prefix(text, *version, *strict)
        }
        _ => return None,
    })
}

fn is_unique(items: &[Value]) -> bool {
    let same = |left: &Value, right: &Value| match (left, right) {
        (Value::Int(_), Value::Int(_))
        | (Value::Uint(_), Value::Uint(_))
        | (Value::Double(_), Value::Double(_)) => left.equals(right),
        (left, right) => left.type_name() == right.type_name() && left.equals(right),
    };
    let mut rest = items;
    while let Some((first, after)) = rest.split_first() {
        if after.iter().any(|other| same(first, other)) {
            return false;
        }
        rest = after;
    }
    true
}

fn unique(items: &[Value]) -> Answer {
    let is_bytes = |item: &Value| matches!(item, Value::Bytes(_));
    let is_scalar =
        |item: &Value| item.is_number() || matches!(item, Value::Bool(_) | Value::Text(_));
    match items.split_first() {
        Some((first, _)) if !is_scalar(first) && !is_bytes(first) => Err(Trouble::Mismatch),
        Some(_) if !items.iter().all(is_scalar) && !items.iter().all(is_bytes) => {
            Err(Trouble::Unsure)
        }
        _ => Ok(Value::Bool(is_unique(items))),
    }
}

fn is_supported(name: &str, left: &Value) -> bool {
    match left {
        Value::Int(_)
        | Value::Uint(_)
        | Value::Text(_)
        | Value::Duration(_)
        | Value::Timestamp(..) => true,
        Value::Double(_) => name != "_%_",
        Value::Bytes(_) => !matches!(name, "_-_" | "_*_" | "_/_" | "_%_"),
        Value::Bool(_) => !matches!(name, "_+_" | "_-_" | "_*_" | "_/_" | "_%_"),
        Value::List(_) => name == "_+_",
        _ => false,
    }
}

fn refused(name: &str, args: &[Value]) -> Answer {
    let left = args.first().ok_or(Trouble::Unsure)?;
    match name {
        "_+_" | "_-_" | "_*_" | "_/_" | "_%_" | "_<_" | "_<=_" | "_>_" | "_>=_"
            if is_supported(name, left) =>
        {
            fault(NO_OVERLOAD)
        }
        "_+_" | "_-_" | "_*_" | "_/_" | "_%_" | "_<_" | "_<=_" | "_>_" | "_>=_" | "size" | "-_" => {
            fault(format!("{NO_OVERLOAD}: {name}"))
        }
        "@in" | "!_" => fault(NO_OVERLOAD),
        "matches" if !matches!(left, Value::Type(_)) => fault(NO_OVERLOAD),
        "matches" | "strings.quote" => Err(Trouble::Unsure),
        _ => {
            let types: Vec<_> = args.iter().map(Value::type_name).collect();
            fault(format!("{NO_OVERLOAD}: {name}({})", types.join(", ")))
        }
    }
}

pub(super) fn call(name: &str, args: &[Value]) -> Answer {
    match dispatch(name, args) {
        Err(Trouble::Mismatch) => refused(name, args),
        found => found,
    }
}

fn dispatch(name: &str, args: &[Value]) -> Answer {
    if name.starts_with("get") && name != "getField" {
        let (value, zone) = args.split_first().ok_or(Trouble::Mismatch)?;
        return getter(name, value, zone.first());
    }
    if let Some(found) = network(name, args) {
        return Ok(Value::Bool(found));
    }
    match (name, args) {
        ("_+_", [left, right]) => add(left, right),
        ("_-_", [left, right]) => subtract(left, right),
        ("_*_" | "_/_" | "_%_", [left, right]) => scale(name, left, right),
        ("_<_" | "_<=_" | "_>_" | "_>=_", [left, right]) => compared(name, left, right),
        ("_==_", [left, right]) => Ok(Value::Bool(left.equals(right))),
        ("_!=_", [left, right]) => Ok(Value::Bool(!left.equals(right))),
        ("@in", [item, container]) => contains(item, container),
        ("!_", [Value::Bool(value)]) => Ok(Value::Bool(!value)),
        ("-_", [value]) => negate(value),
        ("size", [value]) => size(value),
        ("isNan", [Value::Double(value)]) => Ok(Value::Bool(value.is_nan())),
        ("isInf", [Value::Double(value)]) => Ok(Value::Bool(value.is_infinite())),
        ("isInf", [Value::Double(value), Value::Int(sign)]) => {
            Ok(Value::Bool(is_infinite(*value, *sign)))
        }
        ("unique", [Value::List(items)]) => unique(items),
        (_, [value]) => match strings::call(name, args) {
            Err(Trouble::Mismatch) => converted(name, value),
            found => found,
        },
        _ => strings::call(name, args),
    }
}
