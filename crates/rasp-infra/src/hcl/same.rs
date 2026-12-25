use super::ast::{Attribute, Block, Body, Expr, ExprKind, For, Item, Name, Part, Step, Template};
use super::format::{legacy_type, wrapped};
use super::label::decode;
use crate::limit;

pub(super) fn same_body(before: &Body<'_>, after: &Body<'_>, top: bool) -> bool {
    all(&before.items, &after.items, |left, right| {
        match (left, right) {
            (Item::Attribute(left), Item::Attribute(right)) => same_attribute(left, right, false),
            (Item::Block(left), Item::Block(right)) => same_block(left, right, top),
            _ => false,
        }
    })
}

fn all<T>(left: &[T], right: &[T], mut same: impl FnMut(&T, &T) -> bool) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| same(left, right))
}

fn same_block(left: &Block<'_>, right: &Block<'_>, top: bool) -> bool {
    let labels = all(&left.labels, &right.labels, |left, right| {
        left.text == right.text || decode(left.text) == decode(right.text)
    });
    if left.name.text != right.name.text || !labels {
        return false;
    }
    if !top || left.name.text != "variable" {
        return same_body(&left.body, &right.body, false);
    }
    all(&left.body.items, &right.body.items, |left, right| {
        match (left, right) {
            (Item::Attribute(left), Item::Attribute(right)) => {
                same_attribute(left, right, left.name.text == "type")
            }
            (Item::Block(left), Item::Block(right)) => same_block(left, right, false),
            _ => false,
        }
    })
}

fn same_attribute(left: &Attribute<'_>, right: &Attribute<'_>, is_type: bool) -> bool {
    if left.name.text != right.name.text {
        return false;
    }
    if is_type && let Some(name) = legacy_type(&left.value) {
        return type_text(&right.value).as_deref() == Some(name);
    }
    if same(&left.value, &right.value) {
        return true;
    }
    let (Some(inner), false) = (wrapped(&left.value), is_type) else {
        return false;
    };
    same(inner, &right.value)
        || matches!(&right.value.kind, ExprKind::Paren(right) if same(inner, right))
}

fn type_text(value: &Expr<'_>) -> Option<String> {
    match &value.kind {
        ExprKind::Variable(name) => Some((*name).to_owned()),
        ExprKind::Call(call) => match call.arguments.as_slice() {
            [argument] if !call.expanded => {
                type_text(argument).map(|inner| format!("{}({inner})", call.name.text))
            }
            _ => None,
        },
        _ => None,
    }
}

fn same_name(left: Option<&Name<'_>>, right: Option<&Name<'_>>) -> bool {
    left.map(|name| name.text) == right.map(|name| name.text)
}

fn same_option(left: Option<&Expr<'_>>, right: Option<&Expr<'_>>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => same(left, right),
        (None, None) => true,
        _ => false,
    }
}

fn same(left: &Expr<'_>, right: &Expr<'_>) -> bool {
    if limit::step() {
        return true;
    }
    match (&left.kind, &right.kind) {
        (ExprKind::Number(left), ExprKind::Number(right))
        | (ExprKind::Variable(left), ExprKind::Variable(right)) => left == right,
        (ExprKind::Bool(left), ExprKind::Bool(right)) => left == right,
        (ExprKind::Null, ExprKind::Null) => true,
        (ExprKind::Template(left), ExprKind::Template(right)) => same_template(left, right),
        (ExprKind::Access(left), ExprKind::Access(right)) => {
            same(&left.base, &right.base)
                && all(&left.steps, &right.steps, |left, right| {
                    same_step(&left.step, &right.step)
                })
        }
        (ExprKind::Call(left), ExprKind::Call(right)) => {
            left.expanded == right.expanded
                && without_space(left.name.text) == without_space(right.name.text)
                && all(&left.arguments, &right.arguments, same)
        }
        (ExprKind::Tuple(left), ExprKind::Tuple(right)) => all(left, right, same),
        (ExprKind::Object(left), ExprKind::Object(right)) => all(left, right, |left, right| {
            same(&left.0, &right.0) && same(&left.1, &right.1)
        }),
        (ExprKind::For(left), ExprKind::For(right)) => same_for(left, right),
        (ExprKind::Conditional(left), ExprKind::Conditional(right)) => {
            all(left.as_slice(), right.as_slice(), same)
        }
        (ExprKind::Binary(left), ExprKind::Binary(right)) => {
            same(&left.first, &right.first)
                && all(&left.rest, &right.rest, |left, right| {
                    left.0 == right.0 && same(&left.1, &right.1)
                })
        }
        (ExprKind::Unary(left_operator, left), ExprKind::Unary(right_operator, right)) => {
            left_operator == right_operator && same(left, right)
        }
        (ExprKind::Paren(left), ExprKind::Paren(right)) => same(left, right),
        _ => false,
    }
}

fn without_space(name: &str) -> String {
    name.split("::")
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("::")
}

fn same_step(left: &Step<'_>, right: &Step<'_>) -> bool {
    match (left, right) {
        (Step::Attribute(left), Step::Attribute(right))
        | (Step::LegacyIndex(left), Step::LegacyIndex(right)) => left.text == right.text,
        (Step::Index(left), Step::Index(right)) => same(left, right),
        (Step::AttributeSplat, Step::AttributeSplat) | (Step::FullSplat, Step::FullSplat) => true,
        _ => false,
    }
}

fn same_for(left: &For<'_>, right: &For<'_>) -> bool {
    left.object == right.object
        && left.grouped == right.grouped
        && same_name(left.key_name.as_ref(), right.key_name.as_ref())
        && left.value_name.text == right.value_name.text
        && same(&left.collection, &right.collection)
        && same_option(left.key.as_ref(), right.key.as_ref())
        && same(&left.value, &right.value)
        && same_option(left.condition.as_ref(), right.condition.as_ref())
}

fn same_template(left: &Template<'_>, right: &Template<'_>) -> bool {
    left.heredoc == right.heredoc && same_parts(&left.parts, &right.parts)
}

fn same_parts(left: &[Part<'_>], right: &[Part<'_>]) -> bool {
    all(left, right, |left, right| match (left, right) {
        (Part::Literal(left), Part::Literal(right)) => left.text == right.text,
        (Part::Interpolation(left), Part::Interpolation(right)) => same(left, right),
        (
            Part::If {
                condition,
                then,
                otherwise,
            },
            Part::If {
                condition: right_condition,
                then: right_then,
                otherwise: right_otherwise,
            },
        ) => {
            same(condition, right_condition)
                && same_parts(then, right_then)
                && same_parts(otherwise, right_otherwise)
        }
        (
            Part::For {
                key,
                value,
                collection,
                body,
            },
            Part::For {
                key: right_key,
                value: right_value,
                collection: right_collection,
                body: right_body,
            },
        ) => {
            same_name(key.as_ref(), right_key.as_ref())
                && value.text == right_value.text
                && same(collection, right_collection)
                && same_parts(body, right_body)
        }
        _ => false,
    })
}
