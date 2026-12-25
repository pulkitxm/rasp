use std::collections::BTreeMap;

use super::eval::constant;
use super::value::{Field, Type, Value, convert};
use crate::hcl::ast::{Call, Expr, ExprKind};
use crate::text::Span;

pub(super) type Problems = Vec<(Span, String)>;

const KNOWN: &str =
    "expected a type, such as `string`, `list(string)` or `object({ name = string })`";

fn unknown(span: Span) -> Problems {
    vec![(span, KNOWN.to_owned())]
}

pub(super) fn decode(expr: &Expr<'_>) -> Result<Type, Problems> {
    match &expr.kind {
        ExprKind::Variable("list") => Ok(Type::List(Box::new(Type::Any))),
        ExprKind::Variable("map") => Ok(Type::Map(Box::new(Type::Any))),
        _ => decode_inner(expr),
    }
}

fn decode_inner(expr: &Expr<'_>) -> Result<Type, Problems> {
    match &expr.kind {
        ExprKind::Variable("any") => Ok(Type::Any),
        ExprKind::Variable("bool") => Ok(Type::Bool),
        ExprKind::Variable("number") => Ok(Type::Number),
        ExprKind::Variable("string") => Ok(Type::Text),
        ExprKind::Call(call) => decode_call(expr, call),
        _ => Err(unknown(expr.span)),
    }
}

fn decode_call(expr: &Expr<'_>, call: &Call<'_>) -> Result<Type, Problems> {
    let known = matches!(call.name.text, "list" | "set" | "map" | "object" | "tuple");
    let simple = matches!(call.name.text, "any" | "bool" | "number" | "string");
    let inside = Span::new(call.name.span.end, expr.span.end);
    if simple {
        return Err(vec![(
            inside,
            format!("`{}` takes no arguments", call.name.text),
        )]);
    }
    if !known {
        return Err(unknown(call.name.span));
    }
    let single = match &call.arguments[..] {
        [] => {
            return Err(vec![(
                inside,
                format!("`{}` needs one argument", call.name.text),
            )]);
        }
        [single] => single,
        [_, second, ..] => {
            return Err(vec![(
                second.span,
                format!("`{}` takes one argument", call.name.text),
            )]);
        }
    };
    match call.name.text {
        "list" => decode_inner(single).map(|inner| Type::List(Box::new(inner))),
        "set" => decode_inner(single).map(|inner| Type::Set(Box::new(inner))),
        "map" => decode_inner(single).map(|inner| Type::Map(Box::new(inner))),
        "tuple" => {
            let ExprKind::Tuple(items) = &single.kind else {
                return Err(unknown(single.span));
            };
            items
                .iter()
                .map(decode_inner)
                .collect::<Result<_, _>>()
                .map(Type::Tuple)
        }
        _ => decode_object(single),
    }
}

fn decode_object(argument: &Expr<'_>) -> Result<Type, Problems> {
    let ExprKind::Object(items) = &argument.kind else {
        return Err(unknown(argument.span));
    };
    let mut fields = BTreeMap::new();
    let mut problems = Vec::new();
    for (key, value) in items {
        let ExprKind::Variable(name) = key.kind else {
            problems.push((
                key.span,
                "an attribute name must be a plain word".to_owned(),
            ));
            continue;
        };
        if fields.contains_key(name) {
            problems.push((
                key.span,
                format!("the attribute `{name}` is set more than once"),
            ));
            continue;
        }
        match decode_field(value) {
            Ok(field) => {
                _ = fields.insert(name.to_owned(), field);
            }
            Err(found) => problems.extend(found),
        }
    }
    if problems.is_empty() {
        Ok(Type::Object(fields))
    } else {
        Err(problems)
    }
}

fn decode_field(value: &Expr<'_>) -> Result<Field, Problems> {
    let ExprKind::Call(call) = &value.kind else {
        return decode_inner(value).map(|kind| Field {
            kind,
            default: None,
        });
    };
    if call.name.text != "optional" {
        return decode_inner(value).map(|kind| Field {
            kind,
            default: None,
        });
    }
    let Some(inner) = call.arguments.first() else {
        return Err(vec![(
            Span::new(call.name.span.end, value.span.end),
            "`optional` needs a type".to_owned(),
        )]);
    };
    let kind = decode_inner(inner)?;
    if let Some(extra) = call.arguments.get(2) {
        return Err(vec![(
            extra.span,
            "`optional` takes a type and a default value".to_owned(),
        )]);
    }
    let default = match call.arguments.get(1) {
        None => Value::Null,
        Some(default) => convert(&constant(default)?, &kind).map_err(|_| {
            vec![(
                default.span,
                "this default value does not have the type of the attribute".to_owned(),
            )]
        })?,
    };
    Ok(Field {
        kind,
        default: Some(default),
    })
}
