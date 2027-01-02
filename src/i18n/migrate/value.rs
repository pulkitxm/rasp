use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, BindingPattern, CallExpression, ExportDefaultDeclarationKind,
    Expression, Function, IdentifierReference, ObjectPropertyKind, Program, Statement,
    TSEnumDeclaration,
};
use oxc_parser::Parser;
use oxc_resolver::Resolver;
use oxc_semantic::{Semantic, SemanticBuilder, SymbolId};
use oxc_span::{GetSpan as _, SourceType, Span};
use serde_json::{Map, Value, json};

const FARTHEST: usize = 12;

#[derive(Clone, Copy)]
pub(super) struct Place<'s> {
    pub(super) path: &'s Path,
    pub(super) text: &'s str,
    pub(super) resolver: &'s Resolver,
    pub(super) steps: usize,
}

#[derive(Clone, Copy)]
pub(super) enum Held<'a> {
    Value(&'a Expression<'a>),
    Function(&'a Function<'a>),
    Enum(&'a TSEnumDeclaration<'a>),
}

impl Held<'_> {
    pub(super) fn span(self) -> Span {
        match self {
            Self::Value(value) => value.span(),
            Self::Function(function) => function.span,
            Self::Enum(choices) => choices.span,
        }
    }
}

type Read<'r, T> = dyn for<'a> Fn(&Place<'_>, &Semantic<'a>, Held<'a>) -> Option<T> + Sync + 'r;

pub(super) fn with_code<T: Send>(
    path: &Path,
    text: &str,
    read: impl for<'a> Fn(&Semantic<'a>, &'a Program<'a>) -> T + Sync,
) -> Option<T> {
    let kind = SourceType::from_path(path).ok()?;
    let kind = if kind.is_javascript() {
        kind.with_jsx(true)
    } else {
        kind
    };
    if crate::i18n::ast::why_too_deep(text, kind).is_some() {
        return None;
    }
    crate::deadcode::with_room(text, || {
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, text, kind).parse();
        if !parsed.diagnostics.is_empty() && parsed.program.body.is_empty() {
            return None;
        }
        let builder = SemanticBuilder::new().with_build_nodes(true);
        let semantic = builder.build(&parsed.program).semantic;
        Some(read(&semantic, &parsed.program))
    })
}

pub(super) fn symbol(semantic: &Semantic<'_>, name: &IdentifierReference<'_>) -> Option<SymbolId> {
    let reference = name.reference_id.get()?;
    semantic.scoping().get_reference(reference).symbol_id()
}

pub(super) fn source_of(semantic: &Semantic<'_>, id: SymbolId) -> Option<String> {
    let declaration = semantic.symbol_declaration(id);
    match semantic.nodes().parent_kind(declaration.id()) {
        AstKind::ImportDeclaration(import) => Some(plain(import.source.value)),
        _ => None,
    }
}

pub(super) fn plain(text: oxc_str::JSStr<'_>) -> String {
    text.as_str().unwrap_or_default().to_owned()
}

pub(super) fn is_foreign(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str() == "node_modules")
}

impl Place<'_> {
    pub(super) fn find(&self, specifier: &str) -> Option<PathBuf> {
        let found = self.resolver.resolve_file(self.path, specifier).ok()?;
        found.into_path_buf().canonicalize().ok()
    }

    pub(super) fn line(&self, at: u32) -> usize {
        crate::i18n::formats::line_at(self.text, at as usize)
    }

    pub(super) fn value(&self, semantic: &Semantic<'_>, of: &Expression<'_>) -> Option<Value> {
        Some(match of.get_inner_expression() {
            Expression::StringLiteral(text) => json!(plain(text.value)),
            Expression::BooleanLiteral(each) => json!(each.value),
            Expression::NullLiteral(_) => Value::Null,
            Expression::NumericLiteral(number) => whole(number.value)?,
            Expression::TemplateLiteral(text) if text.expressions.is_empty() => {
                json!(plain(text.quasis.first()?.value.cooked?))
            }
            Expression::BinaryExpression(sum) => {
                let left = self.value(semantic, &sum.left)?.as_i64()?;
                let right = self.value(semantic, &sum.right)?.as_i64()?;
                match sum.operator.as_str() {
                    "*" => json!(left.checked_mul(right)?),
                    "+" => json!(left.checked_add(right)?),
                    _ => return None,
                }
            }
            Expression::ArrayExpression(list) => {
                let mut values = Vec::new();
                for each in &list.elements {
                    match each {
                        ArrayExpressionElement::SpreadElement(more) => {
                            values
                                .extend(self.value(semantic, &more.argument)?.as_array()?.clone());
                        }
                        each => values.push(self.value(semantic, each.as_expression()?)?),
                    }
                }
                Value::Array(values)
            }
            Expression::ObjectExpression(object) => {
                let mut values = Map::new();
                for each in &object.properties {
                    match each {
                        ObjectPropertyKind::SpreadProperty(more) => {
                            values
                                .extend(self.value(semantic, &more.argument)?.as_object()?.clone());
                        }
                        ObjectPropertyKind::MethodProperty(_) => return None,
                        ObjectPropertyKind::ObjectProperty(property) => {
                            let name = if property.key.is_expression() {
                                self.value(semantic, property.key.as_expression()?)?
                                    .as_str()?
                                    .to_owned()
                            } else {
                                plain(property.key.static_name()?.as_js_str())
                            };
                            drop(values.insert(name, self.value(semantic, &property.value)?));
                        }
                    }
                }
                Value::Object(values)
            }
            Expression::StaticMemberExpression(member) => {
                self.member(semantic, &member.object, member.property.name.as_str())?
            }
            Expression::ComputedMemberExpression(member) => {
                match self.value(semantic, &member.expression)? {
                    Value::String(name) => self.member(semantic, &member.object, &name)?,
                    at => {
                        let list = self.value(semantic, &member.object)?;
                        list.get(usize::try_from(at.as_u64()?).ok()?)?.clone()
                    }
                }
            }
            Expression::CallExpression(call) => self.called(semantic, call)?,
            Expression::Identifier(name) => self.held(
                semantic,
                symbol(semantic, name)?,
                &|place, semantic, held| match held {
                    Held::Value(value) => place.value(semantic, value),
                    Held::Enum(choices) => choices_of(choices),
                    Held::Function(_) => None,
                },
            )?,
            _ => return None,
        })
    }

    fn member(&self, semantic: &Semantic<'_>, of: &Expression<'_>, name: &str) -> Option<Value> {
        let inside = |held: &Expression<'_>, semantic: &Semantic<'_>, place: &Place<'_>| {
            let Expression::ObjectExpression(object) = held.get_inner_expression() else {
                return None;
            };
            let is_plain = object.properties.iter().all(|each| {
                each.as_property()
                    .is_some_and(|each| !each.key.is_expression())
            });
            let wanted = object.properties.iter().find_map(|each| {
                let each = each.as_property()?;
                each.key
                    .is_specific_static_name(name)
                    .then_some(&each.value)
            })?;
            is_plain.then(|| place.value(semantic, wanted)).flatten()
        };
        if let Expression::Identifier(object) = of.get_inner_expression() {
            let found = self.held(
                semantic,
                symbol(semantic, object)?,
                &|place, semantic, held| match held {
                    Held::Value(value) => inside(value, semantic, place),
                    _ => None,
                },
            );
            if found.is_some() {
                return found;
            }
        }
        self.value(semantic, of)?.get(name).cloned()
    }

    fn called(&self, semantic: &Semantic<'_>, call: &CallExpression<'_>) -> Option<Value> {
        let first = call.arguments.first().and_then(Argument::as_expression);
        if call.callee_name() == Some("defineRouting") {
            return self.value(semantic, first?);
        }
        let Expression::StaticMemberExpression(member) = &call.callee else {
            return None;
        };
        let of_object = member.object.is_specific_id("Object");
        match member.property.name.as_str() {
            "freeze" if of_object => self.value(semantic, first?),
            "keys" if of_object => Some(
                self.value(semantic, first?)?
                    .as_object()?
                    .keys()
                    .map(|key| json!(key))
                    .collect(),
            ),
            "values" if of_object => Some(
                self.value(semantic, first?)?
                    .as_object()?
                    .values()
                    .cloned()
                    .collect(),
            ),
            "map" => {
                let steps = picked(first?)?;
                let list = self.value(semantic, &member.object)?;
                let list = list.as_array()?.iter();
                list.map(|each| {
                    steps
                        .iter()
                        .try_fold(each, |value, step| value.get(step))
                        .cloned()
                })
                .collect::<Option<Vec<_>>>()
                .map(Value::Array)
            }
            _ => None,
        }
    }

    pub(super) fn is_made_by(
        &self,
        semantic: &Semantic<'_>,
        name: &IdentifierReference<'_>,
        maker: &str,
    ) -> bool {
        let found = symbol(semantic, name).and_then(|symbol| {
            self.held(semantic, symbol, &|place, semantic, held| {
                let Held::Value(value) = held else {
                    return None;
                };
                match value.get_inner_expression() {
                    Expression::CallExpression(call) if call.callee_name() == Some(maker) => {
                        Some(())
                    }
                    Expression::Identifier(name) => {
                        place.is_made_by(semantic, name, maker).then_some(())
                    }
                    _ => None,
                }
            })
        });
        found.is_some()
    }

    pub(super) fn held<T: Send>(
        &self,
        semantic: &Semantic<'_>,
        id: SymbolId,
        read: &Read<'_, T>,
    ) -> Option<T> {
        let declaration = semantic.symbol_declaration(id);
        match declaration.kind() {
            AstKind::VariableDeclarator(declarator) => {
                if !matches!(declarator.id, BindingPattern::BindingIdentifier(_)) {
                    return None;
                }
                let place = Place {
                    steps: self.steps + 1,
                    ..*self
                };
                let init = declarator.init.as_ref()?;
                (place.steps < FARTHEST)
                    .then(|| read(&place, semantic, Held::Value(init)))
                    .flatten()
            }
            AstKind::Function(function) => read(self, semantic, Held::Function(function)),
            AstKind::TSEnumDeclaration(choices) => read(self, semantic, Held::Enum(choices)),
            AstKind::ImportSpecifier(specifier) => {
                let name = specifier.imported.name();
                self.exported(&source_of(semantic, id)?, name.as_str(), read)
            }
            AstKind::ImportDefaultSpecifier(_) => {
                self.exported(&source_of(semantic, id)?, "default", read)
            }
            _ => None,
        }
    }

    fn exported<T: Send>(&self, specifier: &str, name: &str, read: &Read<'_, T>) -> Option<T> {
        let steps = self.steps + 1;
        let path = self.find(specifier)?;
        if steps >= FARTHEST || is_foreign(&path) {
            return None;
        }
        let text = crate::i18n::formats::read_text(&path).ok()?;
        with_code(&path, &text, |semantic, program| {
            let place = Place {
                path: &path,
                text: &text,
                resolver: self.resolver,
                steps,
            };
            place.exports(semantic, program, name, read)
        })
        .flatten()
    }

    fn exports<'a, T: Send>(
        &self,
        semantic: &Semantic<'a>,
        program: &'a Program<'a>,
        name: &str,
        read: &Read<'_, T>,
    ) -> Option<T> {
        let scoping = semantic.scoping();
        let named = |name: &str| {
            let id = scoping.get_binding(scoping.root_scope_id(), name.into())?;
            self.held(semantic, id, read)
        };
        let mut wholes = Vec::new();
        for statement in &program.body {
            match statement {
                Statement::ExportFromDeclaration(export) => {
                    let mut listed = export.specifiers.iter();
                    if let Some(found) = listed.find(|each| each.exported.name() == name) {
                        let from = plain(export.source.value);
                        return self.exported(&from, found.local.name().as_str(), read);
                    }
                }
                Statement::ExportNamedDeclaration(export) => {
                    let mut listed = export.specifiers.iter();
                    if let Some(found) = listed.find(|each| each.exported.name() == name) {
                        return named(found.local.name().as_str());
                    }
                }
                Statement::ExportAllDeclaration(export) if export.exported.is_none() => {
                    wholes.push(plain(export.source.value));
                }
                Statement::ExportDefaultDeclaration(export) if name == "default" => {
                    return match &export.declaration {
                        ExportDefaultDeclarationKind::FunctionDeclaration(function) => {
                            read(self, semantic, Held::Function(function))
                        }
                        ExportDefaultDeclarationKind::Identifier(local) => {
                            self.held(semantic, symbol(semantic, local)?, read)
                        }
                        other => read(self, semantic, Held::Value(other.as_expression()?)),
                    };
                }
                _ => {}
            }
        }
        named(name).or_else(|| {
            let mut wholes = wholes.iter();
            wholes.find_map(|from| self.exported(from, name, read))
        })
    }
}

fn choices_of(choices: &TSEnumDeclaration<'_>) -> Option<Value> {
    let members = choices.body.members.iter();
    let named = members.map(|member| match member.initializer.as_ref()? {
        Expression::StringLiteral(text) => {
            Some((plain(member.id.static_name()), json!(plain(text.value))))
        }
        _ => None,
    });
    named.collect::<Option<Map<_, _>>>().map(Value::Object)
}

fn picked(function: &Expression<'_>) -> Option<Vec<String>> {
    let Expression::ArrowFunctionExpression(function) = function.get_inner_expression() else {
        return None;
    };
    let mut at = function.body.as_expression()?.get_inner_expression();
    let mut steps = Vec::new();
    while let Expression::StaticMemberExpression(member) = at {
        steps.push(member.property.name.to_string());
        at = member.object.get_inner_expression();
    }
    steps.reverse();
    let Expression::Identifier(read) = at else {
        return None;
    };
    match &function.params.items.first()?.pattern {
        BindingPattern::BindingIdentifier(name) if name.name == read.name => Some(steps),
        BindingPattern::ObjectPattern(pattern) => {
            let property = pattern.properties.iter().find(|each| {
                matches!(&each.value, BindingPattern::BindingIdentifier(name) if name.name == read.name)
            })?;
            steps.insert(0, plain(property.key.static_name()?.as_js_str()));
            Some(steps)
        }
        _ => None,
    }
}

fn whole(number: f64) -> Option<Value> {
    let text = number.to_string();
    text.parse::<i64>().ok().map(|number| json!(number))
}
