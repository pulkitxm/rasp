/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cmp::Ordering;
use std::rc::Rc;

use super::ast::Constant;
use super::scope::Provider;
use super::types::{Kind, Type};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) enum Trouble {
    Fault(String),
    Mismatch,
    Unsure,
}

pub(in super::super) type Answer<T = Value> = Result<T, Trouble>;

pub(super) fn fault<T>(message: impl Into<String>) -> Answer<T> {
    Err(Trouble::Fault(message.into()))
}

#[derive(Debug)]
pub(in super::super) struct Object {
    pub(in super::super) name: Rc<str>,
    pub(in super::super) fields: Vec<(Rc<str>, Value)>,
}

#[derive(Debug, Clone)]
pub(in super::super) enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Uint(u64),
    Double(f64),
    Text(Rc<str>),
    Bytes(Rc<[u8]>),
    Duration(i64),
    Timestamp(i64, i64),
    List(Rc<Vec<Value>>),
    Map(Rc<Vec<(Value, Value)>>),
    Message(Rc<Object>),
    Type(Rc<str>),
}

pub(in super::super) enum Initial {
    Zero,
    Number(i64),
    Unsure,
}

impl From<&Constant> for Value {
    fn from(constant: &Constant) -> Self {
        match constant {
            Constant::Null => Self::Null,
            Constant::Bool(value) => Self::Bool(*value),
            Constant::Int(value) => Self::Int(*value),
            Constant::Uint(value) => Self::Uint(*value),
            Constant::Double(value) => Self::Double(*value),
            Constant::String(text) => Self::Text(Rc::clone(text)),
            Constant::Bytes(bytes) => Self::Bytes(Rc::clone(bytes)),
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "numbers are compared the way the reference does it"
)]
fn numbers(left: &Value, right: &Value) -> Option<Ordering> {
    let (int, uint) = (|value: i64| value as f64, |value: u64| value as f64);
    Some(match (left, right) {
        (Value::Int(left), Value::Int(right)) => left.cmp(right),
        (Value::Uint(left), Value::Uint(right)) => left.cmp(right),
        (Value::Int(left), Value::Uint(right)) => i128::from(*left).cmp(&i128::from(*right)),
        (Value::Uint(left), Value::Int(right)) => i128::from(*left).cmp(&i128::from(*right)),
        (Value::Double(left), Value::Double(right)) => left.partial_cmp(right)?,
        (Value::Int(left), Value::Double(right)) => int(*left).partial_cmp(right)?,
        (Value::Double(left), Value::Int(right)) => left.partial_cmp(&int(*right))?,
        (Value::Uint(left), Value::Double(right)) => uint(*left).partial_cmp(right)?,
        (Value::Double(left), Value::Uint(right)) => left.partial_cmp(&uint(*right))?,
        _ => return None,
    })
}

impl Value {
    pub(in super::super) fn text(text: impl Into<Rc<str>>) -> Self {
        Self::Text(text.into())
    }

    pub(super) fn plain(&self) -> String {
        match self {
            Self::Text(text) => text.to_string(),
            Self::Bool(value) => value.to_string(),
            Self::Int(value) => value.to_string(),
            Self::Uint(value) => value.to_string(),
            Self::Double(value) => super::format::general(*value),
            _ => String::new(),
        }
    }

    pub(super) fn is_number(&self) -> bool {
        matches!(self, Self::Int(_) | Self::Uint(_) | Self::Double(_))
    }

    pub(super) fn is_nan(&self) -> bool {
        matches!(self, Self::Double(value) if value.is_nan())
    }

    pub(super) fn type_name(&self) -> Rc<str> {
        match self {
            Self::Null => "null_type",
            Self::Bool(_) => "bool",
            Self::Int(_) => "int",
            Self::Uint(_) => "uint",
            Self::Double(_) => "double",
            Self::Text(_) => "string",
            Self::Bytes(_) => "bytes",
            Self::Duration(_) => "google.protobuf.Duration",
            Self::Timestamp(..) => "google.protobuf.Timestamp",
            Self::List(_) => "list",
            Self::Map(_) => "map",
            Self::Message(object) => return Rc::clone(&object.name),
            Self::Type(_) => "type",
        }
        .into()
    }

    pub(in super::super) fn held_name(&self) -> Option<&'static str> {
        Some(match self {
            Self::Null => "structpb.NullValue",
            Self::Bool(_) => "bool",
            Self::Int(_) => "int64",
            Self::Uint(_) => "uint64",
            Self::Double(_) => "float64",
            Self::Text(_) | Self::Type(_) => "string",
            Self::Bytes(_) => "[]uint8",
            Self::Duration(_) => "time.Duration",
            Self::Timestamp(..) => "time.Time",
            Self::List(_) | Self::Map(_) | Self::Message(_) => return None,
        })
    }

    pub(super) fn go_name(&self) -> Option<&'static str> {
        Some(match self {
            Self::Null => "types.Null",
            Self::Bool(_) => "types.Bool",
            Self::Int(_) => "types.Int",
            Self::Uint(_) => "types.Uint",
            Self::Double(_) => "types.Double",
            Self::Text(_) => "types.String",
            Self::Bytes(_) => "types.Bytes",
            Self::Duration(_) => "types.Duration",
            Self::Timestamp(..) => "types.Timestamp",
            Self::Type(_) => "*types.Type",
            Self::Message(_) => "*types.protoObj",
            Self::List(_) | Self::Map(_) => return None,
        })
    }

    fn weigh(&self, total: &mut usize, most: usize) {
        *total = total.saturating_add(match self {
            Self::Text(text) => 1 + text.len(),
            Self::Bytes(bytes) => 1 + bytes.len(),
            _ => 1,
        });
        if *total > most {
            return;
        }
        match self {
            Self::List(items) => {
                for item in items.iter() {
                    item.weigh(total, most);
                    if *total > most {
                        return;
                    }
                }
            }
            Self::Map(entries) => {
                for (key, value) in entries.iter() {
                    key.weigh(total, most);
                    value.weigh(total, most);
                    if *total > most {
                        return;
                    }
                }
            }
            Self::Message(object) => {
                for (_, value) in &object.fields {
                    value.weigh(total, most);
                    if *total > most {
                        return;
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn size(&self, most: usize) -> usize {
        let mut total = 0;
        self.weigh(&mut total, most);
        total
    }

    pub(super) fn own_size(&self) -> usize {
        match self {
            Self::Text(text) => 1 + text.len(),
            Self::Bytes(bytes) => 1 + bytes.len(),
            _ => 1,
        }
    }

    pub(in super::super) fn equals(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(left), Self::Bool(right)) => left == right,
            (Self::Text(left), Self::Text(right)) | (Self::Type(left), Self::Type(right)) => {
                left == right
            }
            (Self::Bytes(left), Self::Bytes(right)) => left == right,
            (Self::Duration(left), Self::Duration(right)) => left == right,
            (Self::Timestamp(..), Self::Timestamp(..)) => {
                self.order(other) == Some(Ordering::Equal)
            }
            (Self::List(left), Self::List(right)) => {
                let mut pairs = left.iter().zip(right.iter());
                left.len() == right.len() && pairs.all(|(left, right)| left.equals(right))
            }
            (Self::Map(left), Self::Map(right)) => {
                let same = |(key, value): &(Self, Self)| {
                    other.entry(key).is_some_and(|other| value.equals(other))
                };
                left.len() == right.len() && left.iter().all(same)
            }
            (Self::Message(left), Self::Message(right)) => {
                let same = |(name, value): &(Rc<str>, Self)| {
                    right.field(name).is_some_and(|other| value.equals(other))
                };
                left.name == right.name
                    && left.fields.len() == right.fields.len()
                    && left.fields.iter().all(same)
            }
            _ => numbers(self, other) == Some(Ordering::Equal),
        }
    }

    pub(super) fn order(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Bool(left), Self::Bool(right)) => Some(left.cmp(right)),
            (Self::Text(left), Self::Text(right)) => Some(left.as_bytes().cmp(right.as_bytes())),
            (Self::Bytes(left), Self::Bytes(right)) => Some(left.cmp(right)),
            (Self::Duration(left), Self::Duration(right)) => Some(left.cmp(right)),
            (Self::Timestamp(left, nanos), Self::Timestamp(right, others)) => {
                Some((left, nanos).cmp(&(right, others)))
            }
            _ => numbers(self, other),
        }
    }

    pub(super) fn entry(&self, key: &Self) -> Option<&Self> {
        let Self::Map(entries) = self else {
            return None;
        };
        let found = entries.iter().find(|(found, _)| found.equals(key));
        found.map(|(_, value)| value)
    }

    pub(super) fn initial(provider: &dyn Provider, message: &str, name: &str, ty: &Type) -> Answer {
        let initial = provider.initial(message, name);
        if matches!(initial, Initial::Unsure) {
            return Err(Trouble::Unsure);
        }
        if let Initial::Number(number) = initial {
            return Ok(Self::Int(number));
        }
        Self::zero(ty).ok_or(Trouble::Unsure)
    }

    pub(in super::super) fn zero(ty: &Type) -> Option<Self> {
        if ty.is_nullable() {
            return Some(Self::Null);
        }
        Some(match ty.kind() {
            Kind::Bool => Self::Bool(false),
            Kind::Bytes => Self::Bytes(Rc::from([])),
            Kind::Double => Self::Double(0.0),
            Kind::Duration => Self::Duration(0),
            Kind::Int => Self::Int(0),
            Kind::List => Self::List(Rc::default()),
            Kind::Map => Self::Map(Rc::default()),
            Kind::Null | Kind::Dyn => Self::Null,
            Kind::String => Self::text(""),
            Kind::Struct => Self::Message(Rc::new(Object {
                name: ty.name().into(),
                fields: Vec::new(),
            })),
            Kind::Timestamp => Self::Timestamp(0, 0),
            Kind::Uint => Self::Uint(0),
            _ => return None,
        })
    }
}

impl Object {
    pub(super) fn field(&self, name: &str) -> Option<&Value> {
        let found = self.fields.iter().find(|(found, _)| **found == *name);
        found.map(|(_, value)| value)
    }
}
