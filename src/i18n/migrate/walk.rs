use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, BindingPattern, CallExpression, Expression, IdentifierReference, PropertyKey,
};
use oxc_semantic::{NodeId, Semantic, SymbolId};
use oxc_span::{GetSpan as _, Span};
use serde_json::Value;

use super::texts::{TextFile, Wrap};
use super::value::{Place, is_foreign, plain, source_of, symbol};
use crate::i18n::plural;

const HARMLESS: &[&str] = &[
    "@formatjs/intl-localematcher",
    "deepmerge",
    "defu",
    "es-toolkit",
    "just-merge",
    "lodash",
    "lodash-es",
    "lodash.merge",
    "negotiator",
    "next",
    "next-intl",
    "path",
    "node:path",
    "react",
    "server-only",
    "ts-deepmerge",
    "use-intl",
];

#[derive(Debug, Default)]
pub(super) struct Seen {
    pub(super) texts: Vec<TextFile>,
    pub(super) cookies: BTreeSet<String>,
    pub(super) accepts: bool,
    pub(super) reads_store: bool,
    headers: Option<(PathBuf, usize, String)>,
    pub(super) reads_main: bool,
    pub(super) foreign: BTreeSet<(PathBuf, usize, String)>,
    pub(super) choices: BTreeSet<String>,
    entered: HashSet<(PathBuf, Span)>,
}

pub(super) struct Walk {
    main: Option<Span>,
    seen: Mutex<Seen>,
}

impl Walk {
    pub(super) fn new(main: Option<Span>) -> Self {
        Self {
            main,
            seen: Mutex::default(),
        }
    }

    pub(super) fn seen(self) -> Seen {
        let mut seen = self
            .seen
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        if !seen.accepts && seen.foreign.is_empty() {
            seen.foreign.extend(seen.headers.take());
        }
        seen
    }

    fn note<T>(&self, change: impl FnOnce(&mut Seen) -> T) -> T {
        change(&mut self.seen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn follow(&self, place: &Place<'_>, semantic: &Semantic<'_>, span: Span) {
        if !self.note(|seen| seen.entered.insert((place.path.to_path_buf(), span))) {
            return;
        }
        for node in semantic.nodes().iter() {
            let at = node.kind().span();
            if at.start < span.start || span.end < at.end {
                continue;
            }
            match node.kind() {
                AstKind::ImportExpression(import) => {
                    let source = pieces(place, &import.source);
                    self.text(place, semantic, node.id(), source, import.span);
                }
                AstKind::CallExpression(call) => self.call(place, semantic, call),
                AstKind::LogicalExpression(choice) => self.choice(place, semantic, &choice.right),
                AstKind::ConditionalExpression(choice) => {
                    self.choice(place, semantic, &choice.consequent);
                    self.choice(place, semantic, &choice.alternate);
                }
                AstKind::ReturnStatement(statement) => {
                    if let Some(argument) = &statement.argument {
                        self.choice(place, semantic, argument);
                    }
                }
                AstKind::StaticMemberExpression(member) => {
                    let is_env =
                        member.property.name == "env" && member.object.is_specific_id("process");
                    if is_env {
                        self.unknown(place, member.span, "process.env");
                    }
                }
                AstKind::IdentifierReference(name) => self.name(place, semantic, node.id(), name),
                _ => {}
            }
        }
    }

    pub(super) fn choice(&self, place: &Place<'_>, semantic: &Semantic<'_>, of: &Expression<'_>) {
        if let Some(Value::String(text)) = place.value(semantic, of)
            && plural::is_locale(&text)
        {
            _ = self.note(|seen| seen.choices.insert(text));
        }
    }

    fn unknown(&self, place: &Place<'_>, at: Span, name: &str) {
        let found = (
            place.path.to_path_buf(),
            place.line(at.start),
            format!("`{name}`"),
        );
        _ = self.note(|seen| seen.foreign.insert(found));
    }

    fn call(&self, place: &Place<'_>, semantic: &Semantic<'_>, call: &CallExpression<'_>) {
        let Expression::StaticMemberExpression(member) = &call.callee else {
            return;
        };
        if member.property.name != "get" || call.arguments.len() != 1 {
            return;
        }
        let name = call.arguments.first().and_then(Argument::as_expression);
        let name = name.and_then(|name| place.value(semantic, name));
        let name = name.as_ref().and_then(Value::as_str);
        if name.is_some_and(|name| name.eq_ignore_ascii_case("accept-language")) {
            self.note(|seen| seen.accepts = true);
            return;
        }
        let store = Self::new(None);
        store.follow(place, semantic, member.object.span());
        let store = store.seen();
        if !store.reads_store {
            return;
        }
        let is_cookie = store.foreign.is_empty();
        match name {
            Some(name) if is_cookie => _ = self.note(|seen| seen.cookies.insert(name.to_owned())),
            Some(name) => self.unknown(place, call.span, name),
            None => self.unknown(place, call.span, "a cookie or header"),
        }
    }

    fn name(
        &self,
        place: &Place<'_>,
        semantic: &Semantic<'_>,
        id: NodeId,
        name: &IdentifierReference<'_>,
    ) {
        let is_type = name
            .reference_id
            .get()
            .is_some_and(|reference| semantic.scoping().get_reference(reference).is_type());
        if is_type {
            return;
        }
        let Some(symbol) = symbol(semantic, name) else {
            if name.name == "fetch" {
                self.unknown(place, name.span, "fetch");
            }
            return;
        };
        let nodes = semantic.nodes();
        let declaration = semantic.symbol_declaration(symbol);
        match declaration.kind() {
            AstKind::VariableDeclarator(declarator) => {
                if let Some(init) = &declarator.init {
                    self.choice(place, semantic, init);
                    self.follow(place, semantic, init.span());
                }
                self.assigned(place, semantic, symbol);
            }
            AstKind::Function(function) => self.follow(place, semantic, function.span),
            AstKind::ImportSpecifier(_)
            | AstKind::ImportDefaultSpecifier(_)
            | AstKind::ImportNamespaceSpecifier(_) => {
                self.imported(place, semantic, id, name, symbol);
            }
            _ => {
                let owner = nodes
                    .ancestor_kinds(declaration.id())
                    .chain([declaration.kind()])
                    .find(|kind| {
                        matches!(
                            kind,
                            AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                        )
                    });
                let is_main =
                    place.steps == 0 && owner.is_some_and(|owner| Some(owner.span()) == self.main);
                self.note(|seen| seen.reads_main |= is_main);
            }
        }
    }

    fn assigned(&self, place: &Place<'_>, semantic: &Semantic<'_>, symbol: SymbolId) {
        let nodes = semantic.nodes();
        for reference in semantic.symbol_references(symbol) {
            if !reference.is_write() {
                continue;
            }
            if let AstKind::AssignmentExpression(assignment) = nodes
                .ancestor_kinds(reference.node_id())
                .find(|kind| {
                    matches!(
                        kind,
                        AstKind::AssignmentExpression(_) | AstKind::ExpressionStatement(_)
                    )
                })
                .unwrap_or_else(|| nodes.parent_kind(reference.node_id()))
            {
                self.choice(place, semantic, &assignment.right);
                self.follow(place, semantic, assignment.right.span());
            }
        }
    }

    fn imported(
        &self,
        place: &Place<'_>,
        semantic: &Semantic<'_>,
        id: NodeId,
        name: &IdentifierReference<'_>,
        symbol: SymbolId,
    ) {
        let Some(source) = source_of(semantic, symbol) else {
            return;
        };
        if source == "next/headers" {
            self.note(|seen| seen.reads_store = true);
            if name.name != "cookies" {
                let line = place.line(name.span.start);
                let found = (
                    place.path.to_path_buf(),
                    line,
                    "`headers` of next/headers".to_owned(),
                );
                self.note(|seen| seen.headers = Some(found));
            }
            return;
        }
        if source == "next/root-params" {
            self.note(|seen| seen.reads_main = true);
            return;
        }
        let package = package_of(&source);
        if HARMLESS.contains(&package) {
            self.note(|seen| seen.accepts |= package == "negotiator");
            return;
        }
        let is_data = [".json", ".yaml", ".yml"]
            .iter()
            .any(|end| source.ends_with(end));
        if is_data {
            self.text(
                place,
                semantic,
                id,
                Some((vec![source], Vec::new())),
                name.span,
            );
            return;
        }
        let is_ours = place.find(&source).is_some_and(|path| !is_foreign(&path));
        let found = is_ours.then(|| {
            place.held(semantic, symbol, &|place, semantic, held| {
                self.follow(place, semantic, held.span());
                Some(())
            })
        });
        if found.flatten().is_none() {
            self.unknown(place, name.span, &name.name);
        }
    }

    fn text(
        &self,
        place: &Place<'_>,
        semantic: &Semantic<'_>,
        id: NodeId,
        source: Option<(Vec<String>, Vec<String>)>,
        at: Span,
    ) {
        let Some((pieces, holes)) = source else {
            self.unknown(place, at, "an import with a name that is made elsewhere");
            return;
        };
        let file = TextFile {
            path: place.path.to_path_buf(),
            line: place.line(at.start),
            pieces,
            holes,
            wrap: wrap_of(semantic, id, 0),
        };
        self.note(|seen| {
            if !seen.texts.contains(&file) {
                seen.texts.push(file);
            }
        });
    }
}

fn package_of(source: &str) -> &str {
    let mut ends = source.match_indices('/').map(|(at, _)| at);
    let end = if source.starts_with('@') {
        ends.nth(1)
    } else {
        ends.next()
    };
    end.and_then(|end| source.get(..end)).unwrap_or(source)
}

fn pieces(place: &Place<'_>, source: &Expression<'_>) -> Option<(Vec<String>, Vec<String>)> {
    match source.get_inner_expression() {
        Expression::StringLiteral(text) => Some((vec![plain(text.value)], Vec::new())),
        Expression::TemplateLiteral(template) => {
            let quasis = template.quasis.iter();
            let pieces: Option<Vec<String>> =
                quasis.map(|quasi| quasi.value.cooked.map(plain)).collect();
            let holes = template.expressions.iter().map(|hole| {
                let span = hole.span();
                let text = place.text.get(span.start as usize..span.end as usize);
                text.unwrap_or_default().to_owned()
            });
            Some((pieces?, holes.collect()))
        }
        _ => None,
    }
}

const DEEPEST: usize = 4;

fn wrap_of(semantic: &Semantic<'_>, id: NodeId, depth: usize) -> Wrap {
    let nodes = semantic.nodes();
    let mut below = nodes.kind(id).span();
    let mut place = None;
    let mut above = nodes.ancestor_kinds(id).peekable();
    while let Some(kind) = above.next() {
        match kind {
            AstKind::SpreadElement(_) => return Wrap::Spread,
            AstKind::CallExpression(call)
                if call.callee_name() == Some("assign") && call.callee.span() != below =>
            {
                return Wrap::Spread;
            }
            AstKind::ObjectProperty(property) => {
                if property.key.is_expression() {
                    return Wrap::Computed;
                }
                return match &property.key {
                    PropertyKey::StaticIdentifier(name) if name.name == "messages" => Wrap::Whole,
                    key => key
                        .static_name()
                        .map_or(Wrap::Computed, |name| Wrap::Key(plain(name.as_js_str()))),
                };
            }
            AstKind::ArrayExpression(list) => {
                let is_all = matches!(above.peek(), Some(AstKind::CallExpression(call))
                    if call.callee_name() == Some("all"));
                if !is_all && list.elements.len() == 2 {
                    return Wrap::Computed;
                }
                place = list.elements.iter().position(|each| {
                    let span = each.span();
                    span.start <= below.start && below.end <= span.end
                });
                below = list.span;
            }
            AstKind::AssignmentExpression(assignment) => {
                let left = assignment.left.span();
                let is_member = nodes.iter().any(|node| {
                    node.kind().span() == left
                        && matches!(node.kind(), AstKind::ComputedMemberExpression(_))
                });
                return if is_member {
                    Wrap::Computed
                } else {
                    Wrap::Whole
                };
            }
            AstKind::VariableDeclarator(declarator) => {
                let names = match (&declarator.id, place) {
                    (BindingPattern::ArrayPattern(pattern), Some(at)) => pattern
                        .elements
                        .get(at)
                        .and_then(|each| each.as_binding_pattern())
                        .map_or_else(Vec::new, |each| {
                            each.get_binding_identifiers().into_iter().collect()
                        }),
                    _ => declarator
                        .id
                        .get_binding_identifiers()
                        .into_iter()
                        .collect(),
                };
                let symbols = names.iter().filter_map(|name| name.symbol_id.get());
                let mut wraps = symbols
                    .flat_map(|symbol| semantic.symbol_references(symbol))
                    .filter(|_| depth < DEEPEST)
                    .map(|reference| wrap_of(semantic, reference.node_id(), depth + 1));
                return wraps
                    .find(|wrap| *wrap != Wrap::Whole)
                    .unwrap_or(Wrap::Whole);
            }
            AstKind::ReturnStatement(_)
            | AstKind::ExpressionStatement(_)
            | AstKind::ImportDeclaration(_) => return Wrap::Whole,
            other => below = other.span(),
        }
    }
    Wrap::Whole
}
