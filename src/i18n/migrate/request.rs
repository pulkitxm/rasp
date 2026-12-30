use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, ArrowFunctionExpression, CallExpression, Expression, ObjectExpression,
    ObjectPropertyKind,
};
use oxc_semantic::Semantic;
use oxc_span::{GetSpan as _, Span};
use serde_json::Value;

use super::value::{Place, plain, with_code};
use crate::i18n::formats::line_at;

#[derive(Debug, Default)]
pub(super) struct Request {
    pub(super) time_zone: Option<String>,
    pub(super) formats: Option<Value>,
    pub(super) texts: Vec<TextFile>,
    pub(super) cookie: Option<String>,
    pub(super) fallback: Option<String>,
    pub(super) locale: Option<String>,
    pub(super) reads_segment: bool,
    pub(super) lost: Vec<(usize, String)>,
}

#[derive(Debug)]
pub(super) struct TextFile {
    pub(super) specifier: Vec<String>,
    pub(super) is_spread: bool,
}

pub(super) fn read<'a>(
    place: &Place<'_>,
    semantic: &Semantic<'a>,
    text: &str,
    call: &CallExpression<'a>,
) -> Request {
    let mut request = Request::default();
    let span = call.span;
    let is_inside = |at: Span| span.start <= at.start && at.end <= span.end;
    let whole = text
        .get(span.start as usize..span.end as usize)
        .unwrap_or("");
    request.reads_segment = whole.contains("requestLocale") || whole.contains("rootParams");
    let returned = returned(semantic, call, &is_inside);
    if returned.is_empty() {
        let line = line_at(text, span.start as usize);
        let what = "getRequestConfig returns no plain object";
        request.lost.push((line, what.to_owned()));
    }
    for object in returned {
        options(&mut request, place, semantic, text, object);
    }
    for node in semantic.nodes().iter() {
        if let AstKind::ImportExpression(import) = node.kind() {
            let specifier = pieces(&import.source);
            let is_spread = semantic
                .nodes()
                .ancestor_kinds(node.id())
                .take_while(|kind| !matches!(kind, AstKind::ObjectProperty(_)))
                .any(|kind| matches!(kind, AstKind::SpreadElement(_)));
            request.texts.extend(specifier.map(|specifier| TextFile {
                specifier,
                is_spread,
            }));
        }
    }
    cookie(&mut request, place, semantic);
    if request.cookie.is_none() && !request.reads_segment {
        for import in imports(semantic) {
            let Some(path) = place.find(&import) else {
                continue;
            };
            if path
                .components()
                .any(|part| part.as_os_str() == "node_modules")
            {
                continue;
            }
            beside(&mut request, place, &path);
        }
    }
    request
}

fn beside(request: &mut Request, place: &Place<'_>, path: &Path) {
    let Ok(text) = crate::i18n::formats::read_text(path) else {
        return;
    };
    let found = with_code(path, &text, |semantic, _| {
        let mut found = Request::default();
        let place = Place {
            path,
            resolver: place.resolver,
            steps: place.steps + 1,
        };
        cookie(&mut found, &place, semantic);
        found
    });
    if let Some(found) = found
        && request.cookie.is_none()
    {
        request.cookie = found.cookie;
        request.fallback = request.fallback.take().or(found.fallback);
    }
}

fn imports(semantic: &Semantic<'_>) -> BTreeSet<String> {
    let nodes = semantic.nodes().iter();
    nodes
        .filter_map(|node| match node.kind() {
            AstKind::ImportDeclaration(import) => Some(plain(import.source.value)),
            _ => None,
        })
        .collect()
}

fn returned<'a>(
    semantic: &Semantic<'a>,
    call: &CallExpression<'a>,
    is_inside: &dyn Fn(Span) -> bool,
) -> Vec<&'a ObjectExpression<'a>> {
    let mut found = Vec::new();
    let main = call.arguments.first().map(|argument| argument.span());
    for node in semantic.nodes().iter() {
        let object = match node.kind() {
            AstKind::ArrowFunctionExpression(function) if Some(function.span) == main => {
                body_object(function)
            }
            AstKind::ReturnStatement(statement) if is_inside(statement.span) => {
                let nodes = semantic.nodes();
                let owner = nodes.ancestor_kinds(node.id()).find(|kind| {
                    matches!(
                        kind,
                        AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                    )
                });
                let is_main = owner.is_some_and(|owner| Some(owner.span()) == main);
                statement
                    .argument
                    .as_ref()
                    .filter(|_| is_main)
                    .and_then(object_of)
            }
            _ => None,
        };
        found.extend(object);
    }
    found
}

fn body_object<'a>(function: &'a ArrowFunctionExpression<'a>) -> Option<&'a ObjectExpression<'a>> {
    object_of(function.body.as_expression()?)
}

fn object_of<'a>(expression: &'a Expression<'a>) -> Option<&'a ObjectExpression<'a>> {
    match expression.get_inner_expression() {
        Expression::ObjectExpression(object) => Some(object),
        _ => None,
    }
}

fn options(
    request: &mut Request,
    place: &Place<'_>,
    semantic: &Semantic<'_>,
    text: &str,
    object: &ObjectExpression<'_>,
) {
    for property in &object.properties {
        let line = line_at(text, property.span().start as usize);
        let ObjectPropertyKind::ObjectProperty(property) = property else {
            let what = "a setting of getRequestConfig is spread in".to_owned();
            request.lost.push((line, what));
            continue;
        };
        let name = property.key.static_name();
        let name = name.map(|name| plain(name.as_js_str())).unwrap_or_default();
        let value = place.value(semantic, &property.value);
        match (name.as_str(), value) {
            ("messages", _) => {}
            ("locale", value) => {
                request.locale = value.and_then(|value| value.as_str().map(str::to_owned));
            }
            ("timeZone", Some(Value::String(zone))) => request.time_zone = Some(zone),
            ("formats", Some(value @ Value::Object(_))) => request.formats = Some(value),
            ("now", _) => request
                .lost
                .push((line, "`now` is dropped, so the current time is used".to_owned())),
            ("onError" | "getMessageFallback", _) => request.lost.push((
                line,
                format!("`{name}` is dropped: a missing text is written to the console, and the text of the source language or the key is shown"),
            )),
            _ => request
                .lost
                .push((line, format!("`{name}` is not a plain value"))),
        }
    }
}

fn pieces(source: &Expression<'_>) -> Option<Vec<String>> {
    let Expression::TemplateLiteral(template) = source.get_inner_expression() else {
        return None;
    };
    if template.expressions.is_empty() {
        return None;
    }
    let quasis = template.quasis.iter();
    quasis.map(|quasi| quasi.value.cooked.map(plain)).collect()
}

fn cookie(request: &mut Request, place: &Place<'_>, semantic: &Semantic<'_>) {
    if !imports(semantic).contains("next/headers") {
        return;
    }
    let nodes = semantic.nodes();
    for node in nodes.iter() {
        let AstKind::CallExpression(call) = node.kind() else {
            continue;
        };
        let Expression::StaticMemberExpression(member) = &call.callee else {
            continue;
        };
        if member.property.name != "get" || call.arguments.len() != 1 {
            continue;
        }
        let name = call.arguments.first().and_then(Argument::as_expression);
        let name = name.and_then(|name| place.value(semantic, name));
        let Some(Value::String(name)) = name else {
            continue;
        };
        if name.eq_ignore_ascii_case("accept-language") {
            continue;
        }
        request.cookie = Some(name);
        let around = nodes.ancestor_kinds(node.id());
        let choice = around
            .take_while(|kind| {
                !matches!(
                    kind,
                    AstKind::VariableDeclarator(_) | AstKind::ReturnStatement(_)
                )
            })
            .find_map(|kind| match kind {
                AstKind::LogicalExpression(choice) => place.value(semantic, &choice.right),
                _ => None,
            });
        request.fallback = choice.and_then(|value| value.as_str().map(str::to_owned));
        return;
    }
}

fn folder_of(place: &Place<'_>, root: &Path, written: &str) -> Option<String> {
    let below = |path: &Path| {
        Some(crate::i18n::discover::normalize(
            path.strip_prefix(root).ok()?,
        ))
    };
    if written.starts_with('.') {
        return below(&place.path.parent()?.join(written).canonicalize().ok()?);
    }
    let bare = written.trim_start_matches(['@', '~', '/']);
    let places = [root.join("src").join(bare), root.join(bare)];
    below(places.iter().find(|folder| folder.is_dir())?)
}

impl TextFile {
    pub(super) fn template(
        &self,
        place: &Place<'_>,
        root: &Path,
        locales: &[String],
    ) -> Option<String> {
        let tail = |piece: &str| {
            let plain = piece.trim_start_matches(['.', '/', '@', '~', '#']);
            plain.to_owned()
        };
        let locale = locales.first()?;
        let holes = self.specifier.len() - 1;
        let first = self.specifier.first()?;
        let written = |fill: &dyn Fn(usize) -> String, head: &str| {
            let mut out = head.to_owned();
            for (at, piece) in self.specifier.iter().enumerate().skip(1) {
                out.push_str(&fill(at));
                out.push_str(piece);
            }
            out
        };
        if holes > 1 {
            let folder = folder_of(place, root, first.trim_end_matches('/'))?;
            let tokens = |at: usize| if at == 1 { "{locale}" } else { "{namespace}" }.to_owned();
            return Some(written(&tokens, &format!("{folder}/")));
        }
        let path: PathBuf = place.find(&written(&|_| locale.clone(), first))?;
        let below = crate::i18n::discover::normalize(path.strip_prefix(root).ok()?);
        let end = written(&|_| locale.clone(), &tail(first));
        let start = below.strip_suffix(&end)?;
        Some(format!(
            "{start}{}",
            written(&|_| "{locale}".to_owned(), &tail(first))
        ))
    }
}
