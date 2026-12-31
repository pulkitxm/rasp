use std::path::{Path, PathBuf};

use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, CallExpression, Expression, ObjectExpression, ObjectPropertyKind,
};
use oxc_semantic::{NodeId, Semantic};
use oxc_span::{GetSpan as _, Span};
use serde_json::Value;

use super::Lost;
use super::texts::TextFile;
use super::value::{Place, plain, source_of, symbol};
use super::walk::{Seen, Walk};

#[derive(Debug, Default)]
pub(super) struct Request {
    pub(super) path: PathBuf,
    pub(super) line: usize,
    pub(super) time_zone: Option<String>,
    pub(super) formats: Option<Value>,
    pub(super) texts: Vec<TextFile>,
    pub(super) cookie: Option<String>,
    pub(super) reads_accepted: bool,
    pub(super) fallback: Option<String>,
    pub(super) locale: Option<String>,
    pub(super) reads_segment: bool,
    pub(super) refuses: Option<usize>,
    pub(super) lost: Vec<Lost>,
}

pub(super) fn read<'a>(
    place: &Place<'_>,
    semantic: &Semantic<'a>,
    call: &CallExpression<'a>,
) -> Request {
    let line = place.line(call.span.start);
    let mut request = Request {
        path: place.path.to_path_buf(),
        line,
        refuses: refused_at(place, semantic),
        ..Request::default()
    };
    let main = main_of(semantic, call);
    let returned = main.map_or_else(Vec::new, |main| returned(semantic, main));
    if returned.is_empty() {
        let what = "getRequestConfig returns no plain object, so its settings are unknown";
        request.lose(place.path, line, what);
        return request;
    }
    let language = Walk::new(main);
    let texts = Walk::new(main);
    let mut names_language = false;
    for object in &returned {
        for property in &object.properties {
            let Some(property) = property.as_property() else {
                continue;
            };
            if property.key.is_specific_static_name("messages") {
                texts.follow(place, semantic, property.value.span());
            } else if property.key.is_specific_static_name("locale") {
                names_language = true;
                request.locale = place
                    .value(semantic, &property.value)
                    .and_then(|value| value.as_str().map(str::to_owned));
                language.choice(place, semantic, &property.value);
                language.follow(place, semantic, property.value.span());
            }
        }
        request.options(place, semantic, object);
    }
    let language = language.seen();
    let texts = texts.seen();
    request.reads_segment = language.reads_main || !names_language;
    request.language(place, &language);
    for (path, line, name) in texts.foreign.difference(&language.foreign) {
        let what = format!("the texts come from {name}, which rasp cannot read");
        request.lose(path, *line, what);
    }
    request.texts = texts.texts;
    request
}

fn refused_at(place: &Place<'_>, semantic: &Semantic<'_>) -> Option<usize> {
    semantic.nodes().iter().find_map(|node| {
        let AstKind::CallExpression(call) = node.kind() else {
            return None;
        };
        let Expression::Identifier(name) = &call.callee else {
            return None;
        };
        let source = source_of(semantic, symbol(semantic, name)?)?;
        let is_refusal = name.name == "notFound" && source == "next/navigation";
        is_refusal.then(|| place.line(call.span.start))
    })
}

fn main_of(semantic: &Semantic<'_>, call: &CallExpression<'_>) -> Option<Span> {
    let first = call.arguments.first()?.as_expression()?;
    match first.get_inner_expression() {
        function @ (Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)) => {
            Some(function.span())
        }
        Expression::Identifier(name) => {
            let declaration = semantic.symbol_declaration(symbol(semantic, name)?);
            match declaration.kind() {
                AstKind::Function(function) => Some(function.span),
                AstKind::VariableDeclarator(declarator) => {
                    let init = declarator.init.as_ref()?.get_inner_expression();
                    matches!(init, Expression::ArrowFunctionExpression(_)).then(|| init.span())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn returned<'a>(semantic: &Semantic<'a>, main: Span) -> Vec<&'a ObjectExpression<'a>> {
    let nodes = semantic.nodes();
    let is_in_main = |id: NodeId| {
        let owner = nodes.ancestor_kinds(id).find(|kind| {
            matches!(
                kind,
                AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
            )
        });
        owner.is_some_and(|owner| owner.span() == main)
    };
    let mut found = Vec::new();
    for node in nodes.iter() {
        match node.kind() {
            AstKind::ArrowFunctionExpression(function) if function.span == main => {
                found.extend(body_object(semantic, function));
            }
            AstKind::ReturnStatement(statement) if is_in_main(node.id()) => {
                let argument = statement.argument.as_ref();
                found.extend(argument.and_then(|argument| object_of(semantic, argument)));
            }
            _ => {}
        }
    }
    found
}

fn body_object<'a>(
    semantic: &Semantic<'a>,
    function: &'a ArrowFunctionExpression<'a>,
) -> Option<&'a ObjectExpression<'a>> {
    object_of(semantic, function.body.as_expression()?)
}

fn object_of<'a>(
    semantic: &Semantic<'a>,
    expression: &'a Expression<'a>,
) -> Option<&'a ObjectExpression<'a>> {
    match expression.get_inner_expression() {
        Expression::ObjectExpression(object) => Some(object),
        Expression::Identifier(name) => {
            let declaration = semantic.symbol_declaration(symbol(semantic, name)?);
            let AstKind::VariableDeclarator(declarator) = declaration.kind() else {
                return None;
            };
            match declarator.init.as_ref()?.get_inner_expression() {
                Expression::ObjectExpression(object) => Some(object),
                _ => None,
            }
        }
        _ => None,
    }
}

fn is_current_time(value: &Expression<'_>) -> bool {
    matches!(value.get_inner_expression(), Expression::NewExpression(made)
        if made.callee.is_specific_id("Date") && made.arguments.is_empty())
}

impl Request {
    fn lose(&mut self, path: &Path, line: usize, what: impl Into<String>) {
        self.lost.push(Lost::open(path, line, what));
    }

    fn tell(&mut self, path: &Path, line: usize, what: impl Into<String>) {
        self.lost.push(Lost::told(path, line, what));
    }

    fn language(&mut self, place: &Place<'_>, seen: &Seen) {
        let foreign = seen.foreign.iter().next();
        if self.reads_segment {
            if let Some((path, line, name)) = foreign {
                let what = format!(
                    "{name} also chose the language here; now only the address and the settings in [i18n.generate] do"
                );
                self.tell(path, *line, what);
            }
            return;
        }
        if self.locale.is_some() {
            return;
        }
        if let Some((path, line, name)) = foreign {
            let what = format!("the language is chosen by {name}, which rasp cannot read");
            self.lose(path, *line, what);
            return;
        }
        let mut cookies = seen.cookies.iter();
        self.cookie = cookies.next().cloned();
        self.reads_accepted = seen.accepts;
        let is_unknown = self.cookie.is_none() && (!seen.accepts || seen.reads_store);
        if is_unknown || cookies.next().is_some() {
            let what = "rasp cannot see how the language is chosen here";
            self.lose(place.path, self.line, what);
            return;
        }
        let mut choices = seen.choices.iter();
        if let (Some(only), None) = (choices.next(), choices.next()) {
            self.fallback = Some(only.clone());
        } else {
            let what =
                "rasp cannot see which language is the default; set `source` in [i18n] first";
            self.lose(place.path, self.line, what);
        }
        if seen.accepts {
            let what = "the first visit now picks the language from Accept-Language with the matching of rasp, not with your own code";
            self.tell(place.path, self.line, what);
        }
    }

    fn options(
        &mut self,
        place: &Place<'_>,
        semantic: &Semantic<'_>,
        object: &ObjectExpression<'_>,
    ) {
        for property in &object.properties {
            let line = place.line(property.span().start);
            let ObjectPropertyKind::ObjectProperty(property) = property else {
                let what = "a setting of getRequestConfig is spread in, so it is unknown";
                self.lose(place.path, line, what);
                continue;
            };
            let name = property.key.static_name();
            let name = name.map_or_else(String::new, |name| plain(name.as_js_str()));
            let value = place.value(semantic, &property.value);
            match (name.as_str(), value) {
                ("messages" | "locale", _) => {}
                ("timeZone", Some(Value::String(zone))) => self.time_zone = Some(zone),
                ("formats", Some(value @ Value::Object(_))) => self.formats = Some(value),
                ("now", _) if is_current_time(&property.value) => {}
                ("now", _) => self.tell(
                    place.path,
                    line,
                    "`now` is dropped, so the current time is used",
                ),
                ("onError" | "getMessageFallback", _) => self.tell(
                    place.path,
                    line,
                    format!("`{name}` is dropped: a missing text is written to the console, and the text of the source language or the key is shown"),
                ),
                ("timeZone", _) => self.lose(
                    place.path,
                    line,
                    "`timeZone` is worked out for each request: give it to <I18nProvider> as `timeZone`, or set `time-zone` in [i18n.generate]",
                ),
                _ => self.lose(place.path, line, format!("`{name}` is not a plain value")),
            }
        }
    }
}
