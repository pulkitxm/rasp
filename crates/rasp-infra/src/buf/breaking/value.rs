/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::fmt::Write as _;

use super::super::eval::Item;
use super::super::names::quote;
use crate::proto::Keyword;

const LARGE: i32 = 21;
const SMALL: i32 = -4;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Bool(bool),
    Int(i128),
    Enum(i128, String),
    Float(f32),
    Double(f64),
    Text(Vec<u8>),
    Bytes(Vec<u8>),
}

enum Plain {
    Int(i128),
    Real(f64),
}

fn exponent(mut digits: String) -> String {
    let Some(at) = digits.find('e') else {
        return digits;
    };
    let power: i32 = digits
        .get(at + 1..)
        .and_then(|power| power.parse().ok())
        .unwrap_or_default();
    digits.truncate(at);
    let sign = if power < 0 { '-' } else { '+' };
    _ = write!(digits, "e{sign}{:02}", power.unsigned_abs());
    digits
}

fn float_text(plain: String, scientific: String, value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "+Inf" } else { "-Inf" }.to_owned();
    }
    let power = scientific.split_once('e').map_or("0", |(_, power)| power);
    let power: i32 = power.parse().unwrap_or_default();
    if (SMALL..LARGE).contains(&power) {
        plain
    } else {
        exponent(scientific)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a float field stores the nearest value of 32 bits"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a whole number as the default of a float field is rounded"
)]
fn real(value: i128) -> f64 {
    value as f64
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "only whole numbers below the largest exact float get here"
)]
fn whole(value: f64) -> Option<i128> {
    (value.fract() == 0.0 && value.abs() < 1e30).then_some(value as i128)
}

impl Value {
    pub(super) fn new(keyword: Keyword, item: Option<&Item>) -> Self {
        let number = match item {
            Some(Item::Float(value)) => *value,
            Some(Item::Int(value) | Item::Enum(value)) => real(*value),
            _ => 0.0,
        };
        let text = match item {
            Some(Item::Text(text)) => text.clone(),
            _ => Vec::new(),
        };
        match keyword {
            Keyword::Bool => Self::Bool(matches!(item, Some(Item::Bool(true)))),
            Keyword::Float => Self::Float(narrow(number)),
            Keyword::Double => Self::Double(number),
            Keyword::String => Self::Text(text),
            Keyword::Bytes => Self::Bytes(text),
            _ => Self::Int(match item {
                Some(Item::Int(value)) => *value,
                _ => 0,
            }),
        }
    }

    pub(super) fn is_zero(&self) -> bool {
        match self {
            Self::Bool(value) => !value,
            Self::Int(value) | Self::Enum(value, _) => *value == 0,
            Self::Float(value) => value.to_bits() == 0,
            Self::Double(value) => value.to_bits() == 0,
            Self::Text(text) | Self::Bytes(text) => text.is_empty(),
        }
    }

    pub(super) fn text(&self) -> String {
        match self {
            Self::Bool(value) => value.to_string(),
            Self::Int(value) => value.to_string(),
            Self::Enum(_, name) => name.clone(),
            Self::Float(value) => {
                float_text(value.to_string(), format!("{value:e}"), f64::from(*value))
            }
            Self::Double(value) => float_text(value.to_string(), format!("{value:e}"), *value),
            Self::Text(text) => quote(&String::from_utf8_lossy(text)),
            Self::Bytes(bytes) => {
                let list: Vec<String> = bytes.iter().map(|byte| format!("0x{byte:X}")).collect();
                format!("[{}]", list.join(","))
            }
        }
    }

    fn plain(&self) -> Option<Plain> {
        Some(match self {
            Self::Bool(value) => Plain::Int(i128::from(*value)),
            Self::Int(value) | Self::Enum(value, _) => Plain::Int(*value),
            Self::Float(value) => Plain::Real(f64::from(*value)),
            Self::Double(value) => Plain::Real(*value),
            Self::Text(_) | Self::Bytes(_) => return None,
        })
    }

    pub(super) fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text(left) | Self::Bytes(left), Self::Text(right) | Self::Bytes(right)) => {
                return left == right;
            }
            (Self::Float(single), Self::Double(double))
            | (Self::Double(double), Self::Float(single)) => {
                let other = narrow(*double);
                return equal(f64::from(*single), f64::from(other));
            }
            _ => {}
        }
        match (self.plain(), other.plain()) {
            (Some(Plain::Int(left)), Some(Plain::Int(right))) => left == right,
            (Some(Plain::Real(left)), Some(Plain::Real(right))) => equal(left, right),
            (Some(Plain::Int(number)), Some(Plain::Real(float)))
            | (Some(Plain::Real(float)), Some(Plain::Int(number))) => whole(float) == Some(number),
            _ => false,
        }
    }
}

fn equal(left: f64, right: f64) -> bool {
    (left.is_nan() && right.is_nan()) || left.partial_cmp(&right) == Some(std::cmp::Ordering::Equal)
}
