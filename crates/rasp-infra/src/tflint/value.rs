use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Unknown(Type),
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Value>),
    Object(BTreeMap<String, Value>),
}

impl Value {
    pub(super) fn text(&self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.clone()),
            Self::Bool(value) => Some(value.to_string()),
            Self::Number(value) => Some(number(*value)),
            _ => None,
        }
    }

    pub(super) fn number(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Text(text) => parse_number(text),
            _ => None,
        }
    }

    pub(super) fn bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            Self::Text(text) => match text.as_str() {
                "true" | "1" => Some(true),
                "false" | "0" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn is_known(&self) -> bool {
        match self {
            Self::Unknown(_) => false,
            Self::List(items) => items.iter().all(Self::is_known),
            Self::Object(items) => items.values().all(Self::is_known),
            _ => true,
        }
    }
}

pub(super) fn parse_number(text: &str) -> Option<f64> {
    let digits = text.trim_start_matches(['-', '+']);
    let first = digits.bytes().next()?;
    if first.is_ascii_digit() || first == b'.' || matches!(digits, "inf" | "Inf") {
        text.parse().ok()
    } else {
        None
    }
}

fn number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        value.to_string()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Type {
    Any,
    Bool,
    Number,
    Text,
    List(Box<Type>),
    Set(Box<Type>),
    Map(Box<Type>),
    Object(BTreeMap<String, Field>),
    Tuple(Vec<Type>),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Field {
    pub(super) kind: Type,
    pub(super) default: Option<Value>,
}

impl Type {
    const fn is_primitive(&self) -> bool {
        matches!(self, Self::Bool | Self::Number | Self::Text)
    }

    pub(super) fn items(&self) -> Option<Vec<&Self>> {
        match self {
            Self::List(inner) | Self::Set(inner) => Some(vec![&**inner]),
            Self::Tuple(kinds) => Some(kinds.iter().collect()),
            _ => None,
        }
    }

    fn values(&self) -> Option<Vec<&Self>> {
        match self {
            Self::Map(inner) => Some(vec![&**inner]),
            Self::Object(fields) => Some(fields.values().map(|field| &field.kind).collect()),
            _ => None,
        }
    }
}

pub(super) fn type_of(value: &Value) -> Type {
    match value {
        Value::Unknown(kind) => kind.clone(),
        Value::Null => Type::Any,
        Value::Bool(_) => Type::Bool,
        Value::Number(_) => Type::Number,
        Value::Text(_) => Type::Text,
        Value::List(items) => Type::Tuple(items.iter().map(type_of).collect()),
        Value::Object(items) => Type::Object(
            items
                .iter()
                .map(|(name, item)| {
                    let kind = type_of(item);
                    (
                        name.clone(),
                        Field {
                            kind,
                            default: None,
                        },
                    )
                })
                .collect(),
        ),
    }
}

fn unify_all<'t>(kinds: impl Iterator<Item = &'t Type>) -> Option<Type> {
    let mut kinds: Vec<&Type> = kinds.collect();
    kinds.sort_by_key(|kind| **kind != Type::Text);
    kinds.into_iter().try_fold(Type::Any, |known, kind| {
        if known == Type::Any {
            Some(kind.clone())
        } else {
            unify(&known, kind)
        }
    })
}

pub(super) fn unify(left: &Type, right: &Type) -> Option<Type> {
    if left == right {
        return Some(left.clone());
    }
    if matches!(left, Type::Any) || matches!(right, Type::Any) {
        return Some(Type::Any);
    }
    if left.is_primitive() && right.is_primitive() {
        return matches!((left, right), (Type::Text, _) | (_, Type::Text)).then_some(Type::Text);
    }
    if let (Type::Object(left), Type::Object(right)) = (left, right)
        && left.keys().eq(right.keys())
    {
        return left
            .iter()
            .zip(right.values())
            .map(|((name, left), right)| {
                let kind = unify(&left.kind, &right.kind)?;
                Some((
                    name.clone(),
                    Field {
                        kind,
                        default: None,
                    },
                ))
            })
            .collect::<Option<_>>()
            .map(Type::Object);
    }
    if let Some((left, right)) = left.values().zip(right.values()) {
        return unify_all(left.into_iter().chain(right)).map(|kind| Type::Map(Box::new(kind)));
    }
    let (left, right) = left.items().zip(right.items())?;
    if left.len() == right.len() {
        return left
            .into_iter()
            .zip(right)
            .map(|(left, right)| unify(left, right))
            .collect::<Option<_>>()
            .map(Type::Tuple);
    }
    unify_all(left.into_iter().chain(right)).map(|kind| Type::List(Box::new(kind)))
}

#[derive(Debug)]
pub(super) struct Mismatch;

fn reaches(from: &Type, kind: &Type) -> bool {
    match (from, kind) {
        (Type::Bool, Type::Number)
        | (Type::Number, Type::Bool)
        | (Type::List(_) | Type::Set(_), Type::Tuple(_)) => false,
        (Type::List(from) | Type::Set(from), Type::List(kind) | Type::Set(kind))
        | (Type::Map(from), Type::Map(kind)) => reaches(from, kind),
        (Type::Tuple(from), Type::List(kind) | Type::Set(kind)) => {
            from.iter().all(|from| reaches(from, kind))
        }
        (Type::Object(from), Type::Object(kind)) => {
            kind.iter().all(|(name, field)| match from.get(name) {
                Some(found) => reaches(&found.kind, &field.kind),
                None => field.default.is_some(),
            })
        }
        (Type::Object(from), Type::Map(kind)) => {
            from.values().all(|field| reaches(&field.kind, kind))
        }
        (Type::Map(from), Type::Object(kind)) => {
            kind.values().all(|field| reaches(from, &field.kind))
        }
        _ => unify(from, kind).is_some(),
    }
}

type Converted = Result<Value, Mismatch>;

pub(super) fn convert(value: &Value, kind: &Type) -> Converted {
    match (value, kind) {
        (Value::Null, _) | (Value::Unknown(_), Type::Any) => return Ok(value.clone()),
        (Value::Unknown(from), _) => {
            return if reaches(from, kind) {
                Ok(Value::Unknown(kind.clone()))
            } else {
                Err(Mismatch)
            };
        }
        _ => {}
    }
    match kind {
        Type::Any => Ok(value.clone()),
        Type::Bool => value.bool().map(Value::Bool).ok_or(Mismatch),
        Type::Number => value.number().map(Value::Number).ok_or(Mismatch),
        Type::Text => value.text().map(Value::Text).ok_or(Mismatch),
        Type::List(inner) => convert_list(value, inner).map(Value::List),
        Type::Set(inner) => convert_list(value, inner).map(|items| {
            let mut unique: Vec<Value> = Vec::new();
            for item in items {
                if !unique.contains(&item) {
                    unique.push(item);
                }
            }
            Value::List(unique)
        }),
        Type::Map(inner) => {
            let Value::Object(items) = value else {
                return Err(Mismatch);
            };
            let items = items
                .iter()
                .map(|(key, item)| Ok((key.clone(), convert(item, inner)?)))
                .collect::<Result<BTreeMap<_, _>, Mismatch>>()?;
            uniform(inner, items.values())?;
            Ok(Value::Object(items))
        }
        Type::Object(fields) => {
            let Value::Object(items) = value else {
                return Err(Mismatch);
            };
            fields
                .iter()
                .map(|(name, field)| match items.get(name) {
                    None | Some(Value::Null) if field.default.is_some() => {
                        Ok((name.clone(), field.default.clone().unwrap_or(Value::Null)))
                    }
                    Some(item) => Ok((name.clone(), convert(item, &field.kind)?)),
                    None => Err(Mismatch),
                })
                .collect::<Result<BTreeMap<_, _>, Mismatch>>()
                .map(Value::Object)
        }
        Type::Tuple(kinds) => {
            let Value::List(items) = value else {
                return Err(Mismatch);
            };
            if items.len() != kinds.len() {
                return Err(Mismatch);
            }
            items
                .iter()
                .zip(kinds)
                .map(|(item, kind)| convert(item, kind))
                .collect::<Result<_, _>>()
                .map(Value::List)
        }
    }
}

fn convert_list(value: &Value, inner: &Type) -> Result<Vec<Value>, Mismatch> {
    let Value::List(items) = value else {
        return Err(Mismatch);
    };
    let items = items
        .iter()
        .map(|item| convert(item, inner))
        .collect::<Result<Vec<_>, _>>()?;
    uniform(inner, items.iter())?;
    Ok(items)
}

fn uniform<'v>(inner: &Type, items: impl Iterator<Item = &'v Value>) -> Result<(), Mismatch> {
    if *inner != Type::Any {
        return Ok(());
    }
    let mut shape = None;
    for item in items {
        let next = match item {
            Value::Unknown(_) | Value::Null => continue,
            Value::List(_) => 1,
            Value::Object(_) => 2,
            _ => 0,
        };
        if shape.is_some_and(|known| known != next) {
            return Err(Mismatch);
        }
        shape = Some(next);
    }
    Ok(())
}
