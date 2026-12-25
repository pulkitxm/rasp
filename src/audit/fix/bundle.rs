use oxc_ast::ast::{
    Argument, ArrayExpression, ArrayExpressionElement, ArrowFunctionBody, CallExpression,
    Expression, Program, Statement,
};
use oxc_span::{GetSpan as _, Span};

use super::jsx::with_program;
use super::runtime::{Own, loads_scripts};

fn inside<'a, 'b>(expression: &'b Expression<'a>) -> &'b Expression<'a> {
    match expression {
        Expression::ParenthesizedExpression(inner) => inside(&inner.expression),
        other => other,
    }
}

fn statements(body: &[Statement<'_>], found: &mut Vec<Span>) {
    for statement in body {
        match statement {
            Statement::ExpressionStatement(statement) => value(&statement.expression, found),
            Statement::ReturnStatement(statement) => {
                if let Some(expression) = &statement.argument {
                    value(expression, found);
                }
            }
            _ => {}
        }
    }
}

fn call(call: &CallExpression<'_>, found: &mut Vec<Span>) {
    match inside(&call.callee) {
        Expression::ArrowFunctionExpression(run) => match &run.body {
            ArrowFunctionBody::FunctionBody(body) => statements(&body.statements, found),
            body => {
                if let Some(expression) = body.as_expression() {
                    value(expression, found);
                }
            }
        },
        Expression::StaticMemberExpression(member) if member.property.name == "push" => {
            if let Some(Argument::ArrayExpression(chunk)) = call.arguments.first() {
                elements(chunk, found);
            }
        }
        _ => {}
    }
}

fn value(expression: &Expression<'_>, found: &mut Vec<Span>) {
    match inside(expression) {
        Expression::CallExpression(inner) => call(inner, found),
        Expression::ArrayExpression(chunk) => elements(chunk, found),
        Expression::ObjectExpression(object) => {
            found.extend(object.properties.iter().map(oxc_span::GetSpan::span));
        }
        Expression::FunctionExpression(_) | Expression::ArrowFunctionExpression(_) => {
            found.push(expression.span());
        }
        _ => {}
    }
}

fn elements(chunk: &ArrayExpression<'_>, found: &mut Vec<Span>) {
    for element in &chunk.elements {
        if let Some(expression) = element.as_expression() {
            value(expression, found);
        } else if let ArrayExpressionElement::SpreadElement(spread) = element {
            value(&spread.argument, found);
        }
    }
}

fn modules(program: &Program<'_>) -> Vec<Span> {
    let mut found = Vec::new();
    statements(&program.body, &mut found);
    found
}

fn ids_of(before: &str, module: &str) -> Vec<String> {
    let is_id = |id: &str| {
        id.starts_with(|c: char| c.is_ascii_digit())
            && id.chars().all(|c| c.is_ascii_digit() || c == 'e')
            || id.len() > 2 && id.starts_with('"') && id.ends_with('"')
    };
    let key = module.split([':', '(']).next().unwrap_or_default().trim();
    if is_id(key) {
        return vec![key.to_owned()];
    }
    let mut found = Vec::new();
    let mut before = before.trim_end();
    while let Some(rest) = before.strip_suffix(',') {
        let start = rest.rfind([',', '[']).map_or(0, |at| at + 1);
        let id = rest.get(start..).unwrap_or_default().trim();
        if !is_id(id) {
            break;
        }
        found.push(id.to_owned());
        before = rest.get(..start).unwrap_or_default();
    }
    found
}

pub(crate) fn without_modules(text: &str, dropped: impl Fn(&str) -> bool) -> Option<Own> {
    let spans = with_program("chunk.js", text, modules)?;
    let mut kept = String::new();
    let mut loaders = Vec::new();
    let mut from = 0;
    for span in spans {
        let (start, end) = (span.start as usize, span.end as usize);
        if start >= from && dropped(text.get(start..end)?) {
            if loads_scripts(text.get(start..end)?) {
                let ids = ids_of(text.get(..start)?, text.get(start..end)?);
                if ids.is_empty() {
                    continue;
                }
                loaders.extend(ids);
            }
            kept.push_str(text.get(from..start)?);
            from = end;
        }
    }
    kept.push_str(text.get(from..)?);
    Some(Own {
        text: kept,
        loaders,
    })
}
