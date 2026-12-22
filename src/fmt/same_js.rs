use oxc_allocator::{Allocator, ArenaBox, ArenaVec, TakeIn};
use oxc_ast::ast::{
    Expression, JSXAttribute, JSXAttributeValue, JSXChild, JSXExpression, JSXText,
    LogicalExpression, Program, PropertyKey, Statement, StringLiteral, TaggedTemplateExpression,
};
use oxc_ast::builder::AstBuilder;
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_parser::{ParseOptions, Parser};
use oxc_span::{ContentEq, GetSpan, SourceType};
use oxc_str::{JSStr, Str};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Code {
    Module,
    Expression,
    Spread,
}

pub(super) type FormatJs<'f> = &'f dyn Fn(&str) -> Option<String>;

pub(super) fn same(code: Code, before: &str, after: &str, format_js: FormatJs<'_>) -> bool {
    if before == after {
        return true;
    }
    let allocator = Allocator::default();
    let read = |text: &str| read(code, allocator.alloc_str(text), &allocator, format_js);
    match (read(before), read(after)) {
        (Some(before), Some(after)) => {
            before.content_eq(&after) && comments(&before) == comments(&after)
        }
        _ => false,
    }
}

pub(super) fn string_value(expression: &str) -> Option<String> {
    let allocator = Allocator::default();
    let program = parse(
        allocator.alloc_str(&format!("({expression}\n)")),
        &allocator,
    )?;
    if !program.comments.is_empty() {
        return None;
    }
    match program.body.as_slice() {
        [Statement::ExpressionStatement(statement)] => match &statement.expression {
            Expression::StringLiteral(literal) => literal.value.as_str().map(str::to_owned),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn class_names(value: &str) -> String {
    value.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn holds_class_names(attribute: &str) -> bool {
    matches!(attribute, "class" | "className")
}

fn read<'a>(
    code: Code,
    text: &'a str,
    allocator: &'a Allocator,
    format_js: FormatJs<'a>,
) -> Option<Program<'a>> {
    let mut program = match code {
        Code::Module => parse(text, allocator)?,
        Code::Spread => parse(allocator.alloc_str(&format!("({{{text}\n}})")), allocator)?,
        Code::Expression => parse(allocator.alloc_str(&format!("({text}\n)")), allocator)
            .or_else(|| parse(text, allocator).filter(Program::is_empty))?,
    };
    let source = program.source_text;
    Canonical {
        builder: AstBuilder::new(allocator),
        allocator,
        source,
        format_js,
    }
    .visit_program(&mut program);
    Some(program)
}

fn parse<'a>(text: &'a str, allocator: &'a Allocator) -> Option<Program<'a>> {
    let options = ParseOptions {
        preserve_parens: false,
        ..ParseOptions::default()
    };
    let parsed = Parser::new(allocator, text, SourceType::jsx())
        .with_options(options)
        .parse();
    parsed.diagnostics.is_empty().then_some(parsed.program)
}

fn comments(program: &Program<'_>) -> Vec<String> {
    program
        .comments
        .iter()
        .map(|comment| {
            let text = comment.content_span().source_text(program.source_text);
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            format!("{} {}", comment.is_line(), lines.join("\n").trim())
        })
        .collect()
}

const WHOLE_NUMBERS: f64 = 9_007_199_254_740_992.0;

struct Canonical<'a> {
    builder: AstBuilder<'a>,
    allocator: &'a Allocator,
    source: &'a str,
    format_js: FormatJs<'a>,
}

impl<'a> Canonical<'a> {
    fn text(&self, value: &str) -> Str<'a> {
        Str::from(self.allocator.alloc_str(value))
    }

    fn children(&self, children: &mut ArenaVec<'a, JSXChild<'a>>) {
        let taken = children.take_in(&self.builder);
        let mut pending = String::new();
        let flush = |pending: &mut String, children: &mut ArenaVec<'a, JSXChild<'a>>| {
            if !pending.is_empty() {
                let value = self.text(&std::mem::take(pending));
                children.push(JSXChild::Text(JSXText::boxed(
                    oxc_span::SPAN,
                    value,
                    None,
                    &self.builder,
                )));
            }
        };
        for child in taken {
            match child {
                JSXChild::Text(text) => pending.push_str(&shown_text(&text.value)),
                child if is_explicit_space(&child) => pending.push(' '),
                child => {
                    flush(&mut pending, children);
                    children.push(child);
                }
            }
        }
        flush(&mut pending, children);
    }
}

fn is_explicit_space(child: &JSXChild<'_>) -> bool {
    matches!(child, JSXChild::ExpressionContainer(container)
        if matches!(&container.expression, JSXExpression::StringLiteral(literal) if literal.value == " "))
}

fn shown_text(text: &str) -> String {
    let lines: Vec<&str> = text.split(['\n', '\r']).collect();
    let last = lines.len() - 1;
    let is_space = [' ', '\t'];
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let line = if index == 0 {
                line
            } else {
                line.trim_start_matches(is_space)
            };
            if index == last {
                line
            } else {
                line.trim_end_matches(is_space)
            }
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_embedded_tag(tag: &Expression<'_>) -> bool {
    match tag.get_inner_expression() {
        Expression::Identifier(name) => {
            matches!(name.name.as_str(), "css" | "styled" | "gql" | "graphql")
        }
        Expression::StaticMemberExpression(member) => is_embedded_tag(&member.object),
        Expression::ComputedMemberExpression(member) => is_embedded_tag(&member.object),
        Expression::CallExpression(call) => is_embedded_tag(&call.callee),
        _ => false,
    }
}

impl<'a> VisitMut<'a> for Canonical<'a> {
    fn visit_statements(&mut self, statements: &mut ArenaVec<'a, Statement<'a>>) {
        statements.retain(|statement| !matches!(statement, Statement::EmptyStatement(_)));
        walk_mut::walk_statements(self, statements);
    }

    fn visit_logical_expression(&mut self, logical: &mut LogicalExpression<'a>) {
        while let Expression::LogicalExpression(right) = &mut logical.right
            && right.operator == logical.operator
        {
            let mut right = right.take_in(&self.builder);
            let last = right.right.take_in(&self.builder);
            let middle = right.left.take_in(&self.builder);
            let first = logical.left.take_in(&self.builder);
            right.left = first;
            right.right = middle;
            right.operator = logical.operator;
            logical.left = Expression::LogicalExpression(ArenaBox::new_in(right, &self.builder));
            logical.right = last;
        }
        walk_mut::walk_logical_expression(self, logical);
    }

    fn visit_property_key(&mut self, key: &mut PropertyKey<'a>) {
        let name = match key {
            PropertyKey::StaticIdentifier(name) => Some(name.name.as_str().to_owned()),
            PropertyKey::StaticNumericLiteral(number) if number.value < WHOLE_NUMBERS => {
                let written = number.span.source_text(self.source);
                (number.value.to_string() == written).then(|| written.to_owned())
            }
            _ => None,
        };
        if let Some(name) = name {
            let value = JSStr::from_str_in(&name, &self.builder);
            *key = PropertyKey::StaticStringLiteral(StringLiteral::boxed(
                key.span(),
                value,
                None,
                &self.builder,
            ));
        } else {
            walk_mut::walk_property_key(self, key);
        }
    }

    fn visit_tagged_template_expression(&mut self, tagged: &mut TaggedTemplateExpression<'a>) {
        if is_embedded_tag(&tagged.tag)
            && let Some(formatted) = (self.format_js)(tagged.span.source_text(self.source))
        {
            let formatted = self.text(&formatted);
            tagged.quasi.quasis.truncate(1);
            if let Some(quasi) = tagged.quasi.quasis.first_mut() {
                quasi.value.raw = formatted;
                quasi.value.cooked = None;
                quasi.tail = true;
            }
        }
        walk_mut::walk_tagged_template_expression(self, tagged);
    }

    fn visit_jsx_children(&mut self, children: &mut ArenaVec<'a, JSXChild<'a>>) {
        self.children(children);
        walk_mut::walk_jsx_children(self, children);
    }

    fn visit_jsx_attribute(&mut self, attribute: &mut JSXAttribute<'a>) {
        let is_class = attribute
            .name
            .as_identifier()
            .is_some_and(|name| holds_class_names(&name.name));
        let value = match &attribute.value {
            Some(JSXAttributeValue::StringLiteral(literal)) => literal
                .value
                .as_str()
                .map(|value| value.replace("&quot;", "\"").replace("&apos;", "'")),
            Some(JSXAttributeValue::ExpressionContainer(container)) => {
                match &container.expression {
                    JSXExpression::StringLiteral(literal) => literal
                        .value
                        .as_str()
                        .filter(|value| !value.contains('&'))
                        .map(str::to_owned),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(value) = value {
            let value = if is_class { class_names(&value) } else { value };
            attribute.value = Some(JSXAttributeValue::StringLiteral(StringLiteral::boxed(
                oxc_span::SPAN,
                JSStr::from_str_in(&value, &self.builder),
                None,
                &self.builder,
            )));
        }
        walk_mut::walk_jsx_attribute(self, attribute);
    }
}

#[cfg(test)]
mod tests;
