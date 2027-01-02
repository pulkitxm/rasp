use std::collections::HashSet;
use std::path::PathBuf;

use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingPattern, CallExpression, Expression, ImportDeclarationSpecifier, JSXAttributeItem,
    JSXAttributeName, JSXAttributeValue, JSXElementName, Program, Statement,
};
use oxc_semantic::{Semantic, SymbolId};
use oxc_span::{GetSpan as _, Span};

use super::Lost;
use super::imports::is_loaded;
use super::texts::is_data;
use super::value::{Place, plain, symbol};

const NEEDS_OBJECT: &[&str] = &["getPathname", "permanentRedirect", "redirect"];
const KEPT_ROUTING: &[&str] = &["defaultLocale", "locales"];
pub(super) const ONLY_OURS: &str =
    "the `messages` of a provider in a client component have to come from getMessages()";

#[derive(Debug, Default)]
pub(super) struct Made {
    pub(super) navigation: HashSet<PathBuf>,
    pub(super) routing: HashSet<PathBuf>,
    pub(super) providers: HashSet<PathBuf>,
    pub(super) gone: HashSet<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Ours,
    Given,
    Data(SymbolId),
    Other,
}

pub(super) fn origin(semantic: &Semantic<'_>, value: &Expression<'_>) -> Origin {
    match value.get_inner_expression() {
        Expression::AwaitExpression(waited) => origin(semantic, &waited.argument),
        Expression::CallExpression(call) => called(semantic, call),
        Expression::StaticMemberExpression(member) => match origin(semantic, &member.object) {
            Origin::Given => Origin::Given,
            _ => Origin::Other,
        },
        Expression::Identifier(name) => {
            let Some(symbol) = symbol(semantic, name) else {
                return Origin::Other;
            };
            let declaration = semantic.symbol_declaration(symbol);
            match declaration.kind() {
                AstKind::VariableDeclarator(declarator) => {
                    let Some(init) = &declarator.init else {
                        return Origin::Other;
                    };
                    match (&declarator.id, origin(semantic, init)) {
                        (BindingPattern::BindingIdentifier(_), found) => found,
                        (_, Origin::Given) => Origin::Given,
                        _ => Origin::Other,
                    }
                }
                AstKind::ImportDefaultSpecifier(_) => {
                    match semantic.nodes().parent_kind(declaration.id()) {
                        AstKind::ImportDeclaration(import)
                            if is_data(&plain(import.source.value)) =>
                        {
                            Origin::Data(symbol)
                        }
                        _ => Origin::Other,
                    }
                }
                AstKind::ImportSpecifier(_)
                | AstKind::ImportNamespaceSpecifier(_)
                | AstKind::Function(_)
                | AstKind::Class(_) => Origin::Other,
                _ => Origin::Given,
            }
        }
        _ => Origin::Other,
    }
}

fn called(semantic: &Semantic<'_>, call: &CallExpression<'_>) -> Origin {
    let Expression::Identifier(callee) = &call.callee else {
        return Origin::Other;
    };
    let Some(symbol) = symbol(semantic, callee) else {
        return Origin::Other;
    };
    let declaration = semantic.symbol_declaration(symbol);
    let (AstKind::ImportSpecifier(specifier), AstKind::ImportDeclaration(import)) = (
        declaration.kind(),
        semantic.nodes().parent_kind(declaration.id()),
    ) else {
        return Origin::Other;
    };
    let source = plain(import.source.value);
    let is_ours = super::code::is_next_intl(&source) || source.starts_with("#i18n");
    let name = specifier.imported.name();
    if is_ours && matches!(name.as_str(), "getMessages" | "useMessages") {
        Origin::Ours
    } else {
        Origin::Other
    }
}

pub(super) fn check(
    place: &Place<'_>,
    semantic: &Semantic<'_>,
    program: &Program<'_>,
    made: &Made,
) -> Vec<Lost> {
    let mut lost = Vec::new();
    let mut report = |at: Span, what: String| {
        lost.push(Lost::open(place.path, place.line(at.start), what));
    };
    for node in semantic.nodes().iter() {
        let AstKind::StringLiteral(text) = node.kind() else {
            continue;
        };
        let name = plain(text.value);
        if !made.gone.is_empty()
            && is_loaded(semantic, node.id())
            && name.contains('/')
            && place
                .find(&name)
                .is_some_and(|path| made.gone.contains(&path))
        {
            report(
                text.span,
                format!("{name} held only settings of next-intl, and is removed by the move"),
            );
        }
    }
    for statement in &program.body {
        let Statement::ImportDeclaration(import) = statement else {
            continue;
        };
        let Some(from) = place.find(&plain(import.source.value)) else {
            continue;
        };
        for specifier in import.specifiers.iter().flatten() {
            let (name, local) = match specifier {
                ImportDeclarationSpecifier::ImportSpecifier(each) => {
                    (each.imported.name().to_string(), &each.local)
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(each) => {
                    ("default".to_owned(), &each.local)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => continue,
            };
            let Some(symbol) = local.symbol_id.get() else {
                continue;
            };
            if made.navigation.contains(&from) && NEEDS_OBJECT.contains(&name.as_str()) {
                for at in calls_with_text(semantic, symbol) {
                    report(at, format!("`{name}` needs {{ href, locale }}"));
                }
            }
            if made.routing.contains(&from) {
                for (at, read) in members(semantic, symbol) {
                    if is_routing(place, semantic, symbol) && !KEPT_ROUTING.contains(&read.as_str())
                    {
                        report(at, format!("`{}.{read}` is not there any more", local.name));
                    }
                }
            }
            if made.providers.contains(&from) {
                for at in foreign_messages(semantic, symbol) {
                    report(at, ONLY_OURS.to_owned());
                }
            }
        }
    }
    lost
}

fn is_routing(place: &Place<'_>, semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
    let found = place.held(semantic, symbol, &|_, _, held| match held {
        super::value::Held::Value(value) => {
            let value = value.get_inner_expression();
            matches!(value, Expression::CallExpression(call) if call.callee_name() == Some("defineRouting"))
                .then_some(())
        }
        _ => None,
    });
    found.is_some()
}

fn calls_with_text(semantic: &Semantic<'_>, symbol: SymbolId) -> Vec<Span> {
    let nodes = semantic.nodes();
    let references = semantic.symbol_references(symbol);
    references
        .filter_map(|reference| {
            let at = nodes.kind(reference.node_id()).span();
            let AstKind::CallExpression(call) = nodes.parent_kind(reference.node_id()) else {
                return None;
            };
            let first = call.arguments.first()?.as_expression()?;
            let is_text = matches!(
                first.get_inner_expression(),
                Expression::StringLiteral(_)
                    | Expression::TemplateLiteral(_)
                    | Expression::BinaryExpression(_)
            );
            (call.callee.span() == at && is_text).then_some(call.span)
        })
        .collect()
}

fn members(semantic: &Semantic<'_>, symbol: SymbolId) -> Vec<(Span, String)> {
    let nodes = semantic.nodes();
    let mut found = Vec::new();
    for reference in semantic.symbol_references(symbol) {
        match nodes.parent_kind(reference.node_id()) {
            AstKind::StaticMemberExpression(member) => {
                found.push((member.span, member.property.name.to_string()));
            }
            AstKind::VariableDeclarator(declarator) => {
                if let BindingPattern::ObjectPattern(pattern) = &declarator.id {
                    let names = pattern.properties.iter();
                    found.extend(names.filter_map(|each| {
                        Some((each.span, plain(each.key.static_name()?.as_js_str())))
                    }));
                }
            }
            _ => {}
        }
    }
    found
}

fn foreign_messages(semantic: &Semantic<'_>, symbol: SymbolId) -> Vec<Span> {
    let nodes = semantic.nodes();
    let places: Vec<Span> = semantic
        .symbol_references(symbol)
        .map(|reference| nodes.kind(reference.node_id()).span())
        .collect();
    let mut found = Vec::new();
    for node in nodes.iter() {
        let AstKind::JSXOpeningElement(element) = node.kind() else {
            continue;
        };
        let JSXElementName::IdentifierReference(name) = &element.name else {
            continue;
        };
        if !places.contains(&name.span) {
            continue;
        }
        for attribute in &element.attributes {
            if let JSXAttributeItem::Attribute(attribute) = attribute
                && let JSXAttributeName::Identifier(name) = &attribute.name
                && name.name == "messages"
                && let Some(JSXAttributeValue::ExpressionContainer(value)) = &attribute.value
                && let Some(value) = value.expression.as_expression()
                && matches!(origin(semantic, value), Origin::Other | Origin::Data(_))
            {
                found.push(attribute.span);
            }
        }
    }
    found
}
