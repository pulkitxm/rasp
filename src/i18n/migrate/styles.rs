use std::collections::BTreeMap;

use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, ArrayPatternElement, BindingPattern, CallExpression,
    Expression,
};
use oxc_semantic::{Semantic, SymbolId};
use serde_json::Value;

use super::Lost;
use super::value::{Place, symbol};
use crate::i18n::config::{FormatKind, Formats};

const FORMATTERS: &[&str] = &["createFormatter", "getFormatter", "useFormatter"];

fn style_of(method: &str) -> Option<(FormatKind, &'static str, usize)> {
    Some(match method {
        "number" => (FormatKind::Number, "number", 1),
        "dateTime" => (FormatKind::DateTime, "date-time", 1),
        "dateTimeRange" => (FormatKind::DateTime, "date-time", 2),
        "list" => (FormatKind::List, "list", 1),
        _ => return None,
    })
}

pub(super) fn undefined(
    place: &Place<'_>,
    semantic: &Semantic<'_>,
    formats: &BTreeMap<FormatKind, Formats>,
) -> Vec<Lost> {
    let mut lost = Vec::new();
    for node in semantic.nodes().iter() {
        let AstKind::CallExpression(call) = node.kind() else {
            continue;
        };
        let Expression::StaticMemberExpression(member) = &call.callee else {
            continue;
        };
        let Some((kind, table, at)) = style_of(member.property.name.as_str()) else {
            continue;
        };
        let Some(Value::String(name)) = call
            .arguments
            .get(at)
            .and_then(Argument::as_expression)
            .and_then(|style| place.value(semantic, style))
        else {
            continue;
        };
        let is_known = formats.get(&kind).is_some_and(|named| named.has(&name));
        if !is_known && is_formatter(semantic, &member.object) {
            let what = format!(
                "the format `{name}` is defined nowhere, so the value is shown without one: define it in [i18n.generate.formats.{table}], or take its name out here"
            );
            let line = place.line(call.span.start);
            lost.push(Lost::open(place.path, line, what));
        }
    }
    lost
}

fn is_formatter(semantic: &Semantic<'_>, of: &Expression<'_>) -> bool {
    let of = match of.get_inner_expression() {
        Expression::AwaitExpression(waited) => waited.argument.get_inner_expression(),
        of => of,
    };
    match of {
        Expression::CallExpression(call) => makes_formatter(call),
        Expression::Identifier(name) => {
            symbol(semantic, name).is_some_and(|held| holds_formatter(semantic, held))
        }
        _ => false,
    }
}

fn makes_formatter(call: &CallExpression<'_>) -> bool {
    call.callee_name()
        .is_some_and(|name| FORMATTERS.contains(&name))
}

fn holds_formatter(semantic: &Semantic<'_>, held: SymbolId) -> bool {
    let AstKind::VariableDeclarator(declarator) = semantic.symbol_declaration(held).kind() else {
        return false;
    };
    let Some(init) = &declarator.init else {
        return false;
    };
    let init = match init.get_inner_expression() {
        Expression::AwaitExpression(waited) => waited.argument.get_inner_expression(),
        init => init,
    };
    let Expression::CallExpression(call) = init else {
        return false;
    };
    match &declarator.id {
        BindingPattern::BindingIdentifier(_) => makes_formatter(call),
        BindingPattern::ArrayPattern(names) => {
            let at = names.elements.iter().position(|each| {
                matches!(each, ArrayPatternElement::BindingIdentifier(name)
                    if name.symbol_id.get() == Some(held))
            });
            let listed = call.arguments.first().and_then(Argument::as_expression);
            let Some((at, Expression::ArrayExpression(list))) = at.zip(listed) else {
                return false;
            };
            let made = list
                .elements
                .get(at)
                .and_then(ArrayExpressionElement::as_expression);
            matches!(made.map(Expression::get_inner_expression), Some(Expression::CallExpression(call))
                if makes_formatter(call))
        }
        _ => false,
    }
}
