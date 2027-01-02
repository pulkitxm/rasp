use std::collections::HashMap;
use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, BindingPattern, Expression, FunctionBody, ObjectExpression, ObjectPropertyKind,
    Program, Statement,
};
use oxc_parser::Parser;

const NAMES: [&str; 6] = [
    "vite.config.ts",
    "vite.config.mts",
    "vite.config.js",
    "vite.config.mjs",
    "vite.config.cts",
    "vite.config.cjs",
];
const PACKAGE: &str = "vite-plus";
const MOST_STEPS: usize = 16;

type Values<'s, 'a> = HashMap<&'a str, &'s Expression<'a>>;

pub(crate) fn config(dir: &Path, key: &str) -> Option<PathBuf> {
    let path = NAMES
        .iter()
        .map(|name| dir.join(name))
        .find(|path| rasp_write::is_file(path))?;
    let text = crate::engine::read_text(&path).ok()?;
    (text.contains(PACKAGE)
        && text.contains(key)
        && super::on_large_stack(|| sets(&path, &text, key)).ok()?)
    .then_some(path)
}

fn sets(path: &Path, text: &str, key: &str) -> bool {
    let source_type = oxc_linter::loader::source_type(path).unwrap_or_default();
    if crate::nesting::script_too_deep(text.as_bytes(), source_type.is_jsx()).is_some() {
        return false;
    }
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, source_type).parse();
    let object = config_object(&parsed.program);
    object.is_some_and(|object| {
        object.properties.iter().any(|property| match property {
            ObjectPropertyKind::ObjectProperty(property) => property
                .key
                .static_name()
                .is_some_and(|name| name.as_str() == Some(key)),
            _ => false,
        })
    })
}

fn config_object<'s, 'a>(program: &'s Program<'a>) -> Option<&'s ObjectExpression<'a>> {
    let mut values = Values::new();
    let mut config = None;
    for statement in &program.body {
        match statement {
            Statement::VariableDeclaration(declaration) => {
                for declarator in &declaration.declarations {
                    if let (BindingPattern::BindingIdentifier(id), Some(init)) =
                        (&declarator.id, &declarator.init)
                    {
                        _ = values.insert(id.name.as_str(), init);
                    }
                }
            }
            Statement::ExportDefaultDeclaration(export) => {
                config = export.declaration.as_expression();
            }
            _ => {}
        }
    }
    object(config?, &values, 0)
}

fn object<'s, 'a>(
    expression: &'s Expression<'a>,
    values: &Values<'s, 'a>,
    steps: usize,
) -> Option<&'s ObjectExpression<'a>> {
    if steps > MOST_STEPS {
        return None;
    }
    let inner = |expression| object(expression, values, steps + 1);
    match expression.get_inner_expression() {
        Expression::ObjectExpression(object) => Some(object),
        Expression::Identifier(name) => inner(values.get(name.name.as_str())?),
        Expression::CallExpression(call) => {
            inner(call.arguments.first().and_then(Argument::as_expression)?)
        }
        Expression::ArrowFunctionExpression(arrow) => inner(
            arrow
                .get_expression()
                .or_else(|| returned(arrow.get_function_body()?))?,
        ),
        Expression::FunctionExpression(function) => inner(returned(function.body.as_ref()?)?),
        _ => None,
    }
}

fn returned<'s, 'a>(body: &'s FunctionBody<'a>) -> Option<&'s Expression<'a>> {
    body.statements.iter().rev().find_map(|statement| {
        if let Statement::ReturnStatement(found) = statement {
            found.argument.as_ref()
        } else {
            None
        }
    })
}
