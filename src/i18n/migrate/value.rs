use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrayExpressionElement, BindingPattern, Expression, IdentifierReference, ObjectPropertyKind,
    Program, Statement,
};
use oxc_parser::Parser;
use oxc_resolver::Resolver;
use oxc_semantic::{Semantic, SemanticBuilder, SymbolId};
use oxc_span::SourceType;
use serde_json::{Map, Value, json};

const FARTHEST: usize = 6;

pub(super) struct Place<'s> {
    pub(super) path: &'s Path,
    pub(super) resolver: &'s Resolver,
    pub(super) steps: usize,
}

pub(super) fn with_code<T: Send>(
    path: &Path,
    text: &str,
    read: impl for<'a> Fn(&Semantic<'a>, &'a Program<'a>) -> T + Sync,
) -> Option<T> {
    let kind = SourceType::from_path(path).ok()?;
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

pub(super) fn plain(text: oxc_str::JSStr<'_>) -> String {
    text.as_str().unwrap_or_default().to_owned()
}

impl Place<'_> {
    pub(super) fn find(&self, specifier: &str) -> Option<PathBuf> {
        let folder = self.path.parent()?;
        let found = self.resolver.resolve(folder, specifier).ok()?;
        Some(found.into_path_buf())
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
                            let name = plain(property.key.static_name()?.as_js_str());
                            drop(values.insert(name, self.value(semantic, &property.value)?));
                        }
                    }
                }
                Value::Object(values)
            }
            Expression::StaticMemberExpression(member) => {
                let object = self.value(semantic, &member.object)?;
                object.get(member.property.name.as_str())?.clone()
            }
            Expression::Identifier(name) => self.named(semantic, symbol(semantic, name)?)?,
            _ => return None,
        })
    }

    fn named(&self, semantic: &Semantic<'_>, id: SymbolId) -> Option<Value> {
        let declaration = semantic.symbol_declaration(id);
        match declaration.kind() {
            AstKind::VariableDeclarator(declarator) => {
                if !matches!(declarator.id, BindingPattern::BindingIdentifier(_)) {
                    return None;
                }
                let init = declarator.init.as_ref()?.get_inner_expression();
                match init {
                    Expression::CallExpression(call)
                        if call.callee_name() == Some("defineRouting") =>
                    {
                        self.value(semantic, call.arguments.first()?.as_expression()?)
                    }
                    init => self.value(semantic, init),
                }
            }
            AstKind::ImportSpecifier(specifier) => {
                let AstKind::ImportDeclaration(import) =
                    semantic.nodes().parent_kind(declaration.id())
                else {
                    return None;
                };
                self.exported(
                    &plain(import.source.value),
                    specifier.imported.name().as_str(),
                )
            }
            _ => None,
        }
    }

    fn exported(&self, specifier: &str, name: &str) -> Option<Value> {
        let steps = self.steps + 1;
        let path = self.find(specifier).filter(|_| steps < FARTHEST)?;
        let text = crate::i18n::formats::read_text(&path).ok()?;
        with_code(&path, &text, |semantic, program| {
            let place = Place {
                path: &path,
                resolver: self.resolver,
                steps,
            };
            let from_elsewhere = program.body.iter().find_map(|statement| match statement {
                Statement::ExportFromDeclaration(export) => {
                    let mut names = export.specifiers.iter();
                    let found = names.find(|each| each.exported.name() == name)?;
                    place.exported(&plain(export.source.value), found.local.name().as_str())
                }
                _ => None,
            });
            from_elsewhere.or_else(|| {
                let scoping = semantic.scoping();
                let id = scoping.get_binding(scoping.root_scope_id(), name.into())?;
                place.named(semantic, id)
            })
        })
        .flatten()
    }
}

fn whole(number: f64) -> Option<Value> {
    let text = number.to_string();
    text.parse::<i64>().ok().map(|number| json!(number))
}
