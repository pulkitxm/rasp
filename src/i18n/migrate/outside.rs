use std::path::{Path, PathBuf};

use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, BindingPattern, CallExpression, Expression, IdentifierReference, ObjectExpression,
    ObjectProperty,
};
use oxc_semantic::{NodeId, SymbolId};
use oxc_span::{GetSpan, Span};

use super::callers::{Origin, origin};
use super::code::Mover;
use super::imports::FORMAT;
use super::texts::{LOCALE, NAMESPACE};
use super::value::{plain, symbol};
use crate::i18n::config::I18nConfig;

const TRANSLATOR: &str = "createTranslator";
const FORMATTER: &str = "createFormatter";
const KEPT: &[&str] = &["getMessageFallback", "locale", "now", "onError", "timeZone"];
const NOT_ASYNC: &str =
    "`createTranslator` loads its texts and has to be awaited: make the function around it async";
const NOT_THE_TEXTS: &str = "`createTranslator` loads the texts of its `locale` itself, and rasp cannot see that `messages` are the same";

#[derive(Debug, Default)]
pub(super) struct Catalogs {
    root: PathBuf,
    paths: Vec<String>,
    source: Option<String>,
}

impl Catalogs {
    pub(super) fn new(root: &Path, i18n: &I18nConfig) -> Self {
        Self {
            root: root.to_path_buf(),
            paths: i18n.paths.clone(),
            source: i18n.source.clone(),
        }
    }

    fn holds(&self, path: &Path, locale: &str) -> bool {
        let mut paths = self
            .paths
            .iter()
            .filter(|path| !path.contains(NAMESPACE));
        paths.any(|each| {
            let each = self.root.join(each.replace(LOCALE, locale));
            each.canonicalize().is_ok_and(|each| each == path)
        })
    }
}

enum Wanted {
    Known(String),
    Written(String),
}

impl<'a> Mover<'_, 'a> {
    pub(super) fn outside(&mut self) {
        let names: Vec<(usize, usize, &'static str, Span, Option<SymbolId>)> = self
            .imports
            .iter()
            .enumerate()
            .filter(|(_, import)| import.package == "next-intl")
            .flat_map(|(at, import)| {
                import
                    .parts
                    .iter()
                    .enumerate()
                    .filter_map(move |(of, part)| {
                        let name = [TRANSLATOR, FORMATTER]
                            .into_iter()
                            .find(|name| part.name == *name)?;
                        Some((at, of, name, part.span, part.symbol))
                    })
            })
            .collect();
        for (at, of, name, span, symbol) in names {
            let Some(symbol) = symbol else {
                continue;
            };
            let before = self.edits.len();
            let nodes = self.semantic.nodes();
            let places: Vec<NodeId> = self
                .semantic
                .symbol_references(symbol)
                .map(oxc_semantic::Reference::node_id)
                .collect();
            let mut given = Vec::new();
            let mut stuck = Vec::new();
            for place in places {
                match self.outside_at(place, name) {
                    Ok(messages) => given.extend(messages),
                    Err(what) => stuck.push((nodes.kind(place).span().start, what)),
                }
            }
            if stuck.is_empty() {
                self.dropped
                    .extend(given.iter().map(|property| property.span));
                for property in given {
                    self.drop_texts(&property.value);
                }
                if let Some(part) = self
                    .imports
                    .get_mut(at)
                    .and_then(|import| import.parts.get_mut(of))
                {
                    part.package = Some(FORMAT);
                }
                continue;
            }
            self.edits.truncate(before);
            self.stuck.push(span);
            for (at, what) in stuck {
                self.lose(at, what);
            }
        }
    }

    fn outside_at(
        &mut self,
        place: NodeId,
        name: &str,
    ) -> Result<Option<&'a ObjectProperty<'a>>, String> {
        let nodes = self.semantic.nodes();
        let parent = nodes.parent_id(place);
        let call = match nodes.kind(parent) {
            AstKind::CallExpression(call) if call.callee.span() == nodes.kind(place).span() => call,
            AstKind::TSTypeQuery(_) => return self.outside_type(parent, name).map(|()| None),
            _ => {
                return Err(format!(
                    "`{name}` is passed on here: call it with an object"
                ));
            }
        };
        let options = match call.arguments.first().and_then(Argument::as_expression) {
            Some(Expression::ObjectExpression(options)) if call.arguments.len() == 1 => options,
            _ => return Err(format!("`{name}` is called without a plain object here")),
        };
        let mut locale = None;
        let mut messages = None;
        for property in &options.properties {
            let found = property
                .as_property()
                .and_then(|each| Some((each, plain(each.key.static_name()?.as_js_str()))));
            let Some((each, key)) = found else {
                return Err(format!("`{name}` is called without a plain object here"));
            };
            match key.as_str() {
                "locale" => locale = Some(&each.value),
                "messages" if name == TRANSLATOR => messages = Some(each),
                "namespace" if name == TRANSLATOR => {}
                "formats" => {
                    return Err(format!(
                        "`formats` of `{name}`: set them in [i18n.generate.formats] and take them out here"
                    ));
                }
                key if KEPT.contains(&key) => {}
                key => return Err(format!("`{key}` of `{name}` has no counterpart")),
            }
        }
        let locale = locale.ok_or_else(|| format!("`{name}` needs a `locale`"))?;
        if name == FORMATTER {
            return Ok(None);
        }
        if !self.can_wait(parent, call) {
            return Err(NOT_ASYNC.to_owned());
        }
        let wanted = self
            .place
            .value(self.semantic, locale)
            .and_then(|locale| locale.as_str().map(str::to_owned))
            .map_or_else(
                || {
                    Wanted::Written(
                        self.text_of(locale.get_inner_expression().span())
                            .to_owned(),
                    )
                },
                Wanted::Known,
            );
        let messages = messages
            .filter(|messages| self.are_texts(&messages.value, &wanted))
            .ok_or(NOT_THE_TEXTS)?;
        self.wait_for(parent, call);
        self.take_out(options, messages.span);
        Ok(Some(messages))
    }

    fn outside_type(&mut self, query: NodeId, name: &str) -> Result<(), String> {
        let nodes = self.semantic.nodes();
        let result = nodes.parent_id(nodes.parent_id(query));
        let AstKind::TSTypeReference(result) = nodes.kind(result) else {
            return Err(format!("the type of `{name}` is read here"));
        };
        if self.text_of(result.type_name.span()) != "ReturnType" {
            return Err(format!("the type of `{name}` is read here"));
        }
        if name == TRANSLATOR {
            let (start, end) = (result.span.start as usize, result.span.end as usize);
            self.edits.push((start, start, "Awaited<".to_owned()));
            self.edits.push((end, end, ">".to_owned()));
        }
        Ok(())
    }

    fn can_wait(&self, id: NodeId, call: &CallExpression<'a>) -> bool {
        let owner = self.semantic.nodes().ancestor_kinds(id).find(|kind| {
            matches!(
                kind,
                AstKind::ArrowFunctionExpression(_)
                    | AstKind::Function(_)
                    | AstKind::PropertyDefinition(_)
                    | AstKind::StaticBlock(_)
            )
        });
        let is_inside = |body: Span| body.start <= call.span.start && call.span.end <= body.end;
        match owner {
            Some(AstKind::ArrowFunctionExpression(each)) => {
                each.r#async && is_inside(each.body.span())
            }
            Some(AstKind::Function(each)) => {
                each.r#async && each.body.as_ref().is_some_and(|body| is_inside(body.span))
            }
            Some(_) => false,
            None => self
                .place
                .path
                .extension()
                .is_none_or(|end| end != "cjs" && end != "cts"),
        }
    }

    fn wait_for(&mut self, id: NodeId, call: &CallExpression<'a>) {
        let nodes = self.semantic.nodes();
        let is_waited = matches!(nodes.parent_kind(id), AstKind::AwaitExpression(_));
        if is_waited {
            return;
        }
        let is_used = match nodes.parent_kind(id) {
            AstKind::CallExpression(outer) => outer.callee.span() == call.span,
            AstKind::StaticMemberExpression(_) | AstKind::TSNonNullExpression(_) => true,
            AstKind::ComputedMemberExpression(member) => member.object.span() == call.span,
            _ => false,
        };
        let (start, end) = (call.span.start as usize, call.span.end as usize);
        let before = if is_used { "(await " } else { "await " };
        self.edits.push((start, start, before.to_owned()));
        if is_used {
            self.edits.push((end, end, ")".to_owned()));
        }
    }

    fn take_out(&mut self, options: &ObjectExpression<'a>, span: Span) {
        let spans: Vec<Span> = options.properties.iter().map(GetSpan::span).collect();
        let at = spans.iter().position(|each| *each == span).unwrap_or(0);
        let gone = match (
            spans.get(at + 1),
            at.checked_sub(1).and_then(|at| spans.get(at)),
        ) {
            (Some(next), _) => Span::new(span.start, next.start),
            (None, Some(before)) => Span::new(before.end, span.end),
            (None, None) => span,
        };
        self.replace(gone, "");
    }

    fn declared(
        &self,
        name: &IdentifierReference<'a>,
    ) -> Option<(SymbolId, NodeId, &'a Expression<'a>)> {
        let symbol = symbol(self.semantic, name)?;
        let declaration = self.semantic.symbol_declaration(symbol);
        let AstKind::VariableDeclarator(declarator) = declaration.kind() else {
            return None;
        };
        let is_whole = match &declarator.id {
            BindingPattern::BindingIdentifier(_) => true,
            BindingPattern::ObjectPattern(pattern) => {
                pattern.properties.len() == 1
                    && pattern
                        .properties
                        .iter()
                        .all(|each| each.key.is_specific_static_name("default"))
            }
            _ => false,
        };
        let is_fixed = matches!(
            self.semantic.nodes().parent_kind(declaration.id()),
            AstKind::VariableDeclaration(each) if each.kind.is_const()
        );
        (is_whole && is_fixed).then_some((symbol, declaration.id(), declarator.init.as_ref()?))
    }

    fn are_texts(&self, value: &Expression<'a>, wanted: &Wanted) -> bool {
        let value = value.get_inner_expression();
        match value {
            Expression::AwaitExpression(each) => self.are_texts(&each.argument, wanted),
            Expression::StaticMemberExpression(member) if member.property.name == "default" => {
                self.are_texts(&member.object, wanted)
            }
            Expression::ImportExpression(import) => self.is_loaded_for(&import.source, wanted),
            Expression::CallExpression(call) => {
                origin(self.semantic, value) == Origin::Ours
                    && (call.arguments.is_empty()
                        || matches!(wanted, Wanted::Written(name)
                            if self.text_of(call.span).contains(name.as_str())))
            }
            Expression::ComputedMemberExpression(member) => {
                let is_same = matches!(wanted, Wanted::Written(name)
                    if self.text_of(member.expression.get_inner_expression().span()) == name);
                let Expression::Identifier(name) = member.object.get_inner_expression() else {
                    return false;
                };
                let Some((_, _, list)) = self.declared(name) else {
                    return false;
                };
                let Expression::ObjectExpression(list) = list.get_inner_expression() else {
                    return false;
                };
                is_same
                    && list.properties.iter().all(|each| {
                        each.as_property().is_some_and(|each| {
                            let locale = each.key.static_name();
                            locale.is_some_and(|locale| {
                                let locale = Wanted::Known(plain(locale.as_js_str()));
                                self.are_texts(&each.value, &locale)
                            })
                        })
                    })
            }
            Expression::Identifier(name) => {
                if let Some((_, _, init)) = self.declared(name) {
                    return self.are_texts(init, wanted);
                }
                let (Origin::Data(symbol), Wanted::Known(locale)) =
                    (origin(self.semantic, value), wanted)
                else {
                    return false;
                };
                super::value::source_of(self.semantic, symbol)
                    .and_then(|source| self.place.find(&source))
                    .is_some_and(|path| self.catalogs.holds(&path, locale))
            }
            _ => false,
        }
    }

    fn is_loaded_for(&self, source: &Expression<'a>, wanted: &Wanted) -> bool {
        let (specifier, locale) = match (source.get_inner_expression(), wanted) {
            (Expression::StringLiteral(path), Wanted::Known(locale)) => {
                (plain(path.value), locale.clone())
            }
            (Expression::TemplateLiteral(path), Wanted::Written(name)) => {
                let is_same = path.expressions.len() == 1
                    && path
                        .expressions
                        .iter()
                        .all(|each| self.text_of(each.get_inner_expression().span()) == name);
                let Some(locale) = self.catalogs.source.clone().filter(|_| is_same) else {
                    return false;
                };
                let pieces: Vec<String> = path
                    .quasis
                    .iter()
                    .map(|each| each.value.cooked.map_or_else(String::new, plain))
                    .collect();
                (pieces.join(&locale), locale)
            }
            _ => return false,
        };
        self.place
            .find(&specifier)
            .is_some_and(|path| self.catalogs.holds(&path, &locale))
    }

    fn drop_texts(&mut self, value: &Expression<'a>) {
        let name = match value.get_inner_expression() {
            Expression::ComputedMemberExpression(member) => member.object.get_inner_expression(),
            value => value,
        };
        let Expression::Identifier(name) = name else {
            return;
        };
        let Some((symbol, id, _)) = self.declared(name) else {
            return;
        };
        let nodes = self.semantic.nodes();
        let is_unread = self.semantic.symbol_references(symbol).all(|each| {
            let at = nodes.kind(each.node_id()).span();
            self.dropped
                .iter()
                .any(|span| span.start <= at.start && at.end <= span.end)
        });
        let AstKind::VariableDeclaration(statement) = nodes.parent_kind(id) else {
            return;
        };
        let is_exported = matches!(
            nodes.parent_kind(nodes.parent_id(id)),
            AstKind::ExportDeclaration(_)
        );
        if is_unread
            && !is_exported
            && statement.declarations.len() == 1
            && !self.dropped.contains(&statement.span)
        {
            self.drop_statement(statement.span);
        }
    }
}
