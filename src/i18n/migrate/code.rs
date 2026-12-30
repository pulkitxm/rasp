use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, BindingPattern, CallExpression, Expression, ImportDeclaration,
    ImportDeclarationSpecifier, ImportOrExportKind, JSXAttributeItem, JSXAttributeName,
    JSXElementName, JSXOpeningElement, ObjectPropertyKind, Program, Statement,
};
use oxc_resolver::Resolver;
use oxc_semantic::{NodeId, Semantic, SymbolId};
use oxc_span::{GetSpan as _, Span};
use serde_json::{Map, Value};

use super::request::{self, Request};
use super::value::{Place, plain, symbol, with_code};
use crate::i18n::formats::line_at;

const HOOKS: &str = "#i18n";
const SERVER: &str = "#i18n/server";
const ROUTING: &str = "#i18n/routing";
const PROXY: &str = "#i18n/proxy";
const NAVIGATION: &[&str] = &[
    "Link",
    "getPathname",
    "permanentRedirect",
    "redirect",
    "usePathname",
    "useRouter",
];
const HELD_BY_SERVER: &[&str] = &[
    "getFormatter",
    "getLocale",
    "getMessages",
    "getNow",
    "getTimeZone",
    "getTranslations",
    "setRequestLocale",
];
const HELD_BY_HOOKS: &[&str] = &[
    "Locale",
    "hasLocale",
    "useFormatter",
    "useLocale",
    "useMessages",
    "useNow",
    "useTimeZone",
    "useTranslations",
];
const KEPT_PROPS: &[&str] = &["children", "key", "locale"];

#[derive(Debug, Default)]
pub(super) struct Moved {
    pub(super) text: Option<String>,
    pub(super) is_empty: bool,
    pub(super) settings: Map<String, Value>,
    pub(super) request: Option<Request>,
    pub(super) is_typed: bool,
    pub(super) lost: Vec<(usize, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Maker {
    Routing,
    Navigation,
    Proxy,
    Request,
    Plugin,
}

struct Mover<'s, 'a> {
    text: &'s str,
    semantic: &'s Semantic<'a>,
    place: Place<'s>,
    is_client: bool,
    edits: Vec<(usize, usize, String)>,
    needed: Vec<(&'static str, String, Option<Span>)>,
    makers: Vec<(SymbolId, Maker)>,
    dropped: Vec<Span>,
    needs_nothing: bool,
    moved: Moved,
}

pub(super) fn concerns(text: &str) -> bool {
    text.contains("next-intl") || text.contains("IntlMessages")
}

pub(super) fn moved(path: &Path, text: &str, resolver: &Resolver) -> Option<Moved> {
    with_code(path, text, |semantic, program| {
        let has = |name: &str| program.directives.iter().any(|each| each.directive == name);
        let mut mover = Mover {
            text,
            semantic,
            place: Place {
                path,
                resolver,
                steps: 0,
            },
            is_client: has("use client"),
            edits: Vec::new(),
            needed: Vec::new(),
            makers: Vec::new(),
            dropped: Vec::new(),
            needs_nothing: false,
            moved: Moved::default(),
        };
        mover.whole(program);
        mover.moved
    })
}

fn maker(package: &str, name: &str) -> Option<Maker> {
    Some(match (package, name) {
        ("next-intl/routing", "defineRouting") => Maker::Routing,
        (
            "next-intl/navigation",
            "createNavigation"
            | "createSharedPathnamesNavigation"
            | "createLocalizedPathnamesNavigation",
        ) => Maker::Navigation,
        ("next-intl/middleware", "default") => Maker::Proxy,
        ("next-intl/server", "getRequestConfig") => Maker::Request,
        ("next-intl/plugin", "default") => Maker::Plugin,
        _ => return None,
    })
}

impl<'a> Mover<'_, 'a> {
    fn line(&self, at: u32) -> usize {
        line_at(self.text, at as usize)
    }

    fn lose(&mut self, at: u32, what: impl Into<String>) {
        let line = self.line(at);
        self.moved.lost.push((line, what.into()));
    }

    fn replace(&mut self, span: Span, text: impl Into<String>) {
        self.edits
            .push((span.start as usize, span.end as usize, text.into()));
    }

    fn drop_statement(&mut self, span: Span) {
        let bytes = self.text.as_bytes();
        let mut start = span.start as usize;
        while start > 0 && matches!(bytes.get(start - 1), Some(b' ' | b'\t')) {
            start -= 1;
        }
        let line_end = |from: usize| {
            let rest = bytes.get(from..).unwrap_or(&[]);
            let blank = rest
                .iter()
                .take_while(|byte| matches!(byte, b' ' | b'\t' | b'\r'));
            from + blank.count()
        };
        let mut end = line_end(span.end as usize);
        let is_whole = start == 0 || bytes.get(start - 1) == Some(&b'\n');
        if is_whole && bytes.get(end) == Some(&b'\n') {
            end += 1;
        } else {
            start = span.start as usize;
        }
        self.dropped.push(span);
        self.edits.push((start, end, String::new()));
    }

    fn need(&mut self, package: &'static str, name: impl Into<String>) {
        self.needed.push((package, name.into(), None));
    }

    fn whole(&mut self, program: &'a Program<'a>) {
        let imports: Vec<&ImportDeclaration<'a>> = program
            .body
            .iter()
            .filter_map(|statement| match statement {
                Statement::ImportDeclaration(import) => Some(&**import),
                _ => None,
            })
            .filter(|import| is_next_intl(&plain(import.source.value)))
            .collect();
        for import in &imports {
            self.import(import);
        }
        self.required();
        for (made, kind) in std::mem::take(&mut self.makers) {
            for (id, call) in self.calls_of(made) {
                self.made(id, call, kind);
            }
        }
        self.providers(&imports);
        self.types(program);
        self.unused(program);
        self.written(&imports);
        self.leftovers(&imports);
        self.finish(program);
    }

    fn import(&mut self, import: &ImportDeclaration<'a>) {
        let package = plain(import.source.value);
        let is_all_type = import.import_kind == ImportOrExportKind::Type;
        for specifier in import.specifiers.iter().flatten() {
            let (name, local, is_type) = match specifier {
                ImportDeclarationSpecifier::ImportSpecifier(each) => (
                    each.imported.name().to_string(),
                    &each.local,
                    is_all_type || each.import_kind == ImportOrExportKind::Type,
                ),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(each) => {
                    ("default".to_owned(), &each.local, is_all_type)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(each) => {
                    let what = format!("`import * as {}` of {package}", each.local.name);
                    self.lose(import.span.start, what);
                    continue;
                }
            };
            if let Some(kind) = maker(&package, &name) {
                self.makers
                    .extend(local.symbol_id.get().map(|symbol| (symbol, kind)));
                continue;
            }
            let new = name.trim_start_matches("unstable_");
            let (target, new) = match package.as_str() {
                "next-intl" if new == "NextIntlClientProvider" => {
                    (if self.is_client { HOOKS } else { SERVER }, "I18nProvider")
                }
                "next-intl" if matches!(new, "AbstractIntlMessages" | "Messages") => {
                    (HOOKS, "Messages")
                }
                "next-intl" if HELD_BY_HOOKS.contains(&new) => (HOOKS, new),
                "next-intl/server" if HELD_BY_SERVER.contains(&new) => (SERVER, new),
                _ => {
                    self.lose(
                        import.span.start,
                        format!("`{name}` of {package} has no counterpart"),
                    );
                    continue;
                }
            };
            let mark = if is_type { "type " } else { "" };
            let alias = if name != new && local.name == name.as_str() {
                self.rename(local.symbol_id.get(), new);
                String::new()
            } else if local.name == new {
                String::new()
            } else {
                format!(" as {}", local.name)
            };
            let names = format!("{mark}{new}{alias}");
            self.needed.push((target, names, Some(specifier.span())));
        }
    }

    fn rename(&mut self, symbol: Option<SymbolId>, new: &str) {
        let Some(symbol) = symbol else {
            return;
        };
        let references = self.semantic.symbol_references(symbol);
        let spans: Vec<Span> = references
            .map(|each| self.semantic.nodes().kind(each.node_id()).span())
            .collect();
        for span in spans {
            self.replace(span, new);
        }
    }

    fn required(&mut self) {
        for node in self.semantic.nodes().iter() {
            let AstKind::CallExpression(call) = node.kind() else {
                continue;
            };
            let Some(Argument::StringLiteral(name)) = call.arguments.first() else {
                continue;
            };
            if call.callee_name() != Some("require") || plain(name.value) != "next-intl/plugin" {
                continue;
            }
            match self.semantic.nodes().parent_kind(node.id()) {
                AstKind::VariableDeclarator(declarator) => {
                    if let BindingPattern::BindingIdentifier(local) = &declarator.id
                        && let Some(symbol) = local.symbol_id.get()
                    {
                        self.makers.push((symbol, Maker::Plugin));
                        let statement = self.statement(node.id());
                        self.drop_statement(statement);
                    }
                }
                AstKind::CallExpression(outer) => {
                    let id = self.semantic.nodes().parent_id(node.id());
                    self.plugin(id, outer);
                }
                _ => {}
            }
        }
    }

    fn statement(&self, id: NodeId) -> Span {
        let nodes = self.semantic.nodes();
        let mut at = id;
        while !matches!(nodes.parent_kind(at), AstKind::Program(_)) {
            at = nodes.parent_id(at);
            if matches!(nodes.kind(at), AstKind::Program(_)) {
                break;
            }
        }
        nodes.kind(at).span()
    }

    fn calls_of(&self, symbol: SymbolId) -> Vec<(NodeId, &'a CallExpression<'a>)> {
        let nodes = self.semantic.nodes();
        let references = self.semantic.symbol_references(symbol);
        references
            .filter_map(|each| {
                let name = each.node_id();
                let parent = nodes.parent_id(name);
                match nodes.kind(parent) {
                    AstKind::CallExpression(call)
                        if call.callee.span() == nodes.kind(name).span() =>
                    {
                        Some((parent, call))
                    }
                    _ => None,
                }
            })
            .collect()
    }

    fn made(&mut self, id: NodeId, call: &CallExpression<'a>, kind: Maker) {
        match kind {
            Maker::Routing => {
                self.options(call);
                self.routing(id, call);
            }
            Maker::Navigation => {
                self.options(call);
                self.navigation(id, call);
            }
            Maker::Proxy => {
                self.options(call);
                let is_taken = self
                    .semantic
                    .scoping()
                    .symbol_names()
                    .any(|name| name == "proxy");
                let name = if is_taken { "i18nProxy" } else { "proxy" };
                self.need(
                    PROXY,
                    if is_taken {
                        "proxy as i18nProxy"
                    } else {
                        "proxy"
                    },
                );
                self.dropped.push(call.span);
                self.replace(call.span, name);
            }
            Maker::Request => {
                let request = request::read(&self.place, self.semantic, self.text, call);
                self.moved.request = Some(request);
                let statement = self.statement(id);
                self.drop_statement(statement);
            }
            Maker::Plugin => self.plugin(id, call),
        }
    }

    fn options(&mut self, call: &CallExpression<'a>) {
        for argument in &call.arguments {
            let Some(expression) = argument.as_expression() else {
                self.lose(call.span.start, "the settings are not a plain object");
                continue;
            };
            let Expression::ObjectExpression(object) = expression.get_inner_expression() else {
                match self.place.value(self.semantic, expression) {
                    Some(Value::Object(values)) => self.moved.settings.extend(values),
                    _ => self.lose(call.span.start, "the settings are not a plain object"),
                }
                continue;
            };
            for property in &object.properties {
                let span = property.span();
                let known = property.as_property().and_then(|each| {
                    Some((plain(each.key.static_name()?.as_js_str()), &each.value))
                });
                let Some((name, value)) = known else {
                    let spread = match property {
                        ObjectPropertyKind::SpreadProperty(each) => {
                            self.place.value(self.semantic, &each.argument)
                        }
                        _ => None,
                    };
                    match spread {
                        Some(Value::Object(values)) => self.moved.settings.extend(values),
                        _ => self.lose(span.start, "a setting is not a plain value"),
                    }
                    continue;
                };
                match self.place.value(self.semantic, value) {
                    Some(value) => {
                        if matches!(name.as_str(), "pathnames" | "domains") {
                            self.lose(
                                span.start,
                                format!("`{name}` has no counterpart, so these addresses change"),
                            );
                        }
                        drop(self.moved.settings.insert(name, value));
                    }
                    None => self.lose(span.start, format!("`{name}` is not a plain value")),
                }
            }
        }
    }

    fn routing(&mut self, id: NodeId, call: &CallExpression<'a>) {
        let nodes = self.semantic.nodes();
        self.dropped.push(call.span);
        let bound = match nodes.parent_kind(id) {
            AstKind::VariableDeclarator(declarator) => match &declarator.id {
                BindingPattern::BindingIdentifier(name) => {
                    Some((name.name.to_string(), name.symbol_id.get()))
                }
                _ => None,
            },
            _ => None,
        };
        let Some((name, _)) = bound.clone() else {
            self.need(ROUTING, "routing");
            self.replace(call.span, "routing");
            return;
        };
        let alias = if name == "routing" {
            name.clone()
        } else {
            format!("routing as {name}")
        };
        let statement = self.statement(id);
        if !self.text_of(statement).starts_with("export") {
            self.need(ROUTING, alias);
            self.drop_statement(statement);
            return;
        }
        let is_read = bound.is_some_and(|(_, symbol)| {
            symbol.is_some_and(|symbol| self.semantic.symbol_references(symbol).next().is_some())
        });
        self.dropped.push(statement);
        let text = if is_read {
            self.need(ROUTING, alias);
            format!("export {{ {name} }};")
        } else {
            let quote = self.quote();
            format!("export {{ {alias} }} from {quote}{ROUTING}{quote};")
        };
        self.replace(statement, text);
    }

    fn text_of(&self, span: Span) -> &str {
        self.text
            .get(span.start as usize..span.end as usize)
            .unwrap_or("")
    }

    fn navigation(&mut self, id: NodeId, call: &CallExpression<'a>) {
        let nodes = self.semantic.nodes();
        let AstKind::VariableDeclarator(declarator) = nodes.parent_kind(id) else {
            self.lose(
                call.span.start,
                "the result of createNavigation is not taken apart here",
            );
            return;
        };
        let BindingPattern::ObjectPattern(pattern) = &declarator.id else {
            self.lose(
                call.span.start,
                "the result of createNavigation is not taken apart here",
            );
            return;
        };
        let statement = self.statement(id);
        let is_exported = self.text_of(statement).starts_with("export");
        let mut names = Vec::new();
        for property in &pattern.properties {
            let name = property
                .key
                .static_name()
                .map(|name| plain(name.as_js_str()));
            let (Some(name), BindingPattern::BindingIdentifier(local)) = (name, &property.value)
            else {
                self.lose(
                    property.span.start,
                    "a name of createNavigation is not plain",
                );
                continue;
            };
            if !NAVIGATION.contains(&name.as_str()) {
                self.lose(
                    property.span.start,
                    format!("`{name}` of createNavigation has no counterpart"),
                );
                continue;
            }
            let alias = if local.name == name.as_str() {
                name
            } else {
                format!("{name} as {}", local.name)
            };
            let is_read = local
                .symbol_id
                .get()
                .is_some_and(|symbol| self.semantic.symbol_references(symbol).next().is_some());
            if is_read || !is_exported {
                self.need(HOOKS, alias.clone());
            }
            names.push(alias);
        }
        self.dropped.push(call.span);
        if is_exported && !names.is_empty() {
            let quote = self.quote();
            self.replace(
                statement,
                format!(
                    "export {{ {} }} from {quote}{HOOKS}{quote};",
                    names.join(", ")
                ),
            );
        } else {
            self.drop_statement(statement);
        }
    }

    fn quote(&self) -> char {
        let doubles = self.text.matches(" from \"").count();
        if doubles > self.text.matches(" from '").count() {
            '"'
        } else {
            '\''
        }
    }

    fn plugin(&mut self, id: NodeId, call: &CallExpression<'a>) {
        let nodes = self.semantic.nodes();
        if let Some(Expression::ObjectExpression(options)) = call
            .arguments
            .iter()
            .filter_map(Argument::as_expression)
            .next_back()
        {
            for property in &options.properties {
                let name = property
                    .as_property()
                    .and_then(|each| each.key.static_name());
                let name = name.map(|name| plain(name.as_js_str())).unwrap_or_default();
                if name != "requestConfig" {
                    self.lose(
                        property.span().start,
                        format!("`{name}` of the plugin is dropped"),
                    );
                }
            }
        }
        match nodes.parent_kind(id) {
            AstKind::CallExpression(outer) if outer.callee.span() == call.span => {
                self.unwrap(outer);
            }
            AstKind::VariableDeclarator(declarator) => {
                let BindingPattern::BindingIdentifier(name) = &declarator.id else {
                    return;
                };
                let Some(symbol) = name.symbol_id.get() else {
                    return;
                };
                let every = self.semantic.symbol_references(symbol).count();
                let calls = self.calls_of(symbol);
                if calls.len() < every {
                    self.lose(
                        call.span.start,
                        "the plugin of next-intl is passed on, so remove it by hand",
                    );
                    return;
                }
                for (_, outer) in calls {
                    self.unwrap(outer);
                }
                let statement = self.statement(id);
                self.drop_statement(statement);
            }
            _ => self.lose(
                call.span.start,
                "the plugin of next-intl is passed on, so remove it by hand",
            ),
        }
    }

    fn unwrap(&mut self, call: &CallExpression<'a>) {
        let Some(inner) = call.arguments.first().map(|argument| argument.span()) else {
            self.replace(call.span, "{}");
            return;
        };
        self.replace(Span::new(call.span.start, inner.start), "");
        self.replace(Span::new(inner.end, call.span.end), "");
    }

    fn providers(&mut self, imports: &[&ImportDeclaration<'a>]) {
        let names: Vec<String> = imports
            .iter()
            .flat_map(|import| import.specifiers.iter().flatten())
            .filter_map(|specifier| match specifier {
                ImportDeclarationSpecifier::ImportSpecifier(each)
                    if each.imported.name() == "NextIntlClientProvider" =>
                {
                    Some(each.local.name.to_string())
                }
                _ => None,
            })
            .collect();
        for node in self.semantic.nodes().iter() {
            if let AstKind::JSXOpeningElement(element) = node.kind()
                && let JSXElementName::IdentifierReference(name) = &element.name
                && names.iter().any(|each| name.name == each.as_str())
            {
                self.provider(element);
            }
        }
    }

    fn provider(&mut self, element: &JSXOpeningElement<'a>) {
        let mut found = BTreeSet::new();
        for attribute in &element.attributes {
            let span = attribute.span();
            let name = match attribute {
                JSXAttributeItem::Attribute(each) => match &each.name {
                    JSXAttributeName::Identifier(name) => name.name.to_string(),
                    JSXAttributeName::NamespacedName(_) => continue,
                },
                JSXAttributeItem::SpreadAttribute(_) => {
                    self.lose(span.start, "properties are spread into the provider");
                    continue;
                }
            };
            _ = found.insert(name.clone());
            let is_kept = KEPT_PROPS.contains(&name.as_str())
                || self.is_client && matches!(name.as_str(), "messages" | "timeZone");
            if is_kept {
                continue;
            }
            match name.as_str() {
                "messages" => {}
                "timeZone" => self.lose(
                    span.start,
                    "`timeZone` of the provider: set `time-zone` in [i18n.generate]",
                ),
                "formats" => self.lose(
                    span.start,
                    "`formats` of the provider: set them in [i18n.generate.formats]",
                ),
                _ => self.lose(span.start, format!("`{name}` of the provider is dropped")),
            }
            let before = self.text.get(..span.start as usize).unwrap_or("");
            let start = before.trim_end().len();
            self.dropped.push(span);
            self.edits.push((start, span.end as usize, String::new()));
        }
        if self.is_client {
            for name in ["locale", "messages"] {
                if !found.contains(name) {
                    self.lose(
                        element.span.start,
                        format!("<I18nProvider> of a client component needs `{name}`"),
                    );
                }
            }
        }
    }

    fn types(&mut self, program: &Program<'a>) {
        for statement in &program.body {
            match statement {
                Statement::TSExternalModuleDeclaration(module)
                    if is_next_intl(&plain(module.id.value)) =>
                {
                    self.moved.is_typed |= self.text_of(module.span).contains("Messages");
                    self.drop_statement(module.span);
                }
                Statement::TSInterfaceDeclaration(each) if each.id.name == "IntlMessages" => {
                    self.moved.is_typed = true;
                    self.drop_statement(each.span);
                }
                Statement::TSGlobalDeclaration(global) => {
                    let mut inside = global.body.body.iter();
                    let types = inside.clone().find(|each| {
                        matches!(each, Statement::TSInterfaceDeclaration(each) if each.id.name == "IntlMessages")
                    });
                    let Some(types) = types.map(|types| types.span()) else {
                        continue;
                    };
                    self.moved.is_typed = true;
                    let is_only = inside.all(|each| each.span() == types);
                    self.drop_statement(if is_only { global.span } else { types });
                }
                _ => {}
            }
        }
    }

    fn unused(&mut self, program: &Program<'a>) {
        let is_inside = |spans: &[Span], at: Span| {
            spans
                .iter()
                .any(|span| span.start <= at.start && at.end <= span.end)
        };
        let nodes = self.semantic.nodes();
        loop {
            let mut found = Vec::new();
            for symbol in self.semantic.scoping().symbol_ids() {
                let declaration = self.semantic.symbol_declaration(symbol);
                let Some(span) = self.removable(declaration.id(), declaration.kind()) else {
                    continue;
                };
                if is_inside(&self.dropped, span) {
                    continue;
                }
                let mut references = self.semantic.symbol_references(symbol).peekable();
                let is_read = references.peek().is_some();
                if is_read
                    && references
                        .all(|each| is_inside(&self.dropped, nodes.kind(each.node_id()).span()))
                {
                    found.push((declaration.id(), span));
                }
            }
            if found.is_empty() {
                return;
            }
            for (id, span) in found {
                self.dropped.push(span);
                if matches!(nodes.kind(id), AstKind::VariableDeclarator(_)) {
                    let statement = nodes.parent_kind(id).span();
                    self.drop_statement(statement);
                }
            }
            self.imports_without(program);
        }
    }

    fn removable(&self, id: NodeId, kind: AstKind<'a>) -> Option<Span> {
        match kind {
            AstKind::ImportSpecifier(each) => Some(each.span),
            AstKind::ImportDefaultSpecifier(each) => Some(each.span),
            AstKind::TSTypeAliasDeclaration(each) => Some(each.span),
            AstKind::VariableDeclarator(each) => {
                let AstKind::VariableDeclaration(statement) = self.semantic.nodes().parent_kind(id)
                else {
                    return None;
                };
                let init = match each.init.as_ref()?.get_inner_expression() {
                    Expression::AwaitExpression(waited) => waited.argument.get_inner_expression(),
                    init => init,
                };
                let Expression::CallExpression(call) = init else {
                    return None;
                };
                let is_messages = matches!(call.callee_name(), Some("getMessages" | "useMessages"));
                (statement.declarations.len() == 1 && is_messages).then_some(each.span)
            }
            _ => None,
        }
    }

    fn imports_without(&mut self, program: &Program<'a>) {
        for statement in &program.body {
            if let Statement::TSTypeAliasDeclaration(each) = statement
                && self.dropped.contains(&each.span)
            {
                self.drop_statement(each.span);
            }
            let Statement::ImportDeclaration(import) = statement else {
                continue;
            };
            let Some(specifiers) = &import.specifiers else {
                continue;
            };
            if is_next_intl(&plain(import.source.value)) || specifiers.is_empty() {
                continue;
            }
            let is_kept =
                |each: &&ImportDeclarationSpecifier<'a>| !self.dropped.contains(&each.span());
            let kept: Vec<&ImportDeclarationSpecifier<'a>> =
                specifiers.iter().filter(is_kept).collect();
            if kept.len() == specifiers.len() || self.dropped.contains(&import.span) {
                continue;
            }
            if kept.is_empty() {
                self.edits.retain(|(start, end, _)| {
                    *start < import.span.start as usize || *end > import.span.end as usize
                });
                self.drop_statement(import.span);
                continue;
            }
            let first = kept
                .iter()
                .filter(|each| !matches!(each, ImportDeclarationSpecifier::ImportSpecifier(_)));
            let first = first.map(|each| self.text_of(each.span()).to_owned());
            let named = kept
                .iter()
                .filter(|each| matches!(each, ImportDeclarationSpecifier::ImportSpecifier(_)));
            let named: Vec<&str> = named.map(|each| self.text_of(each.span())).collect();
            let named = (!named.is_empty()).then(|| format!("{{ {} }}", named.join(", ")));
            let list: Vec<String> = first.chain(named).collect();
            let from = specifiers
                .first()
                .map_or(import.span.start, |_| import.span.start);
            let keyword = if import.import_kind == ImportOrExportKind::Type {
                "import type"
            } else {
                "import"
            };
            let text = format!("{keyword} {} from ", list.join(", "));
            let span = Span::new(from, import.source.span.start);
            self.edits.retain(|(start, end, _)| {
                (*start, *end) != (span.start as usize, span.end as usize)
            });
            self.replace(span, text);
        }
    }

    fn written(&mut self, imports: &[&ImportDeclaration<'a>]) {
        let mut needed: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        for (package, name, span) in std::mem::take(&mut self.needed) {
            if span.is_none_or(|span| !self.dropped.contains(&span)) {
                _ = needed.entry(package).or_default().insert(name);
            }
        }
        if needed.contains_key(SERVER)
            && let Some(names) = needed.remove(HOOKS)
        {
            needed.entry(SERVER).or_default().extend(names);
        }
        let quote = self.quote();
        let statements: Vec<String> = needed
            .iter()
            .map(|(package, names)| {
                let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
                names.sort_by_key(|name| name.trim_start_matches("type ").to_ascii_lowercase());
                let types: Vec<&str> = names
                    .iter()
                    .filter_map(|name| name.strip_prefix("type "))
                    .collect();
                let (keyword, names) = if types.len() == names.len() {
                    ("import type", types)
                } else {
                    ("import", names)
                };
                let names = names.join(", ");
                format!("{keyword} {{ {names} }} from {quote}{package}{quote};")
            })
            .collect();
        self.needs_nothing = statements.is_empty();
        let mut statements = Some(statements.join("\n")).filter(|text| !text.is_empty());
        for import in imports {
            match statements.take() {
                Some(text) => self.replace(import.span, text),
                None => self.drop_statement(import.span),
            }
        }
        if let Some(text) = statements {
            self.edits.push((0, 0, format!("{text}\n")));
        }
    }

    fn leftovers(&mut self, imports: &[&ImportDeclaration<'a>]) {
        let nodes = self.semantic.nodes();
        for node in nodes.iter() {
            let AstKind::StringLiteral(text) = node.kind() else {
                continue;
            };
            let value = plain(text.value);
            let is_header = value.to_ascii_lowercase().contains("x-next-intl-locale");
            if !is_next_intl(&value) && !is_header {
                continue;
            }
            let is_done = imports.iter().any(|import| {
                import.span.start <= text.span.start && text.span.end <= import.span.end
            }) || self
                .dropped
                .iter()
                .any(|span| span.start <= text.span.start && text.span.end <= span.end)
                || self.edits.iter().any(|(start, end, _)| {
                    *start <= text.span.start as usize && text.span.end as usize <= *end
                });
            if !is_done {
                self.lose(text.span.start, format!("`{value}` is still named here"));
            }
        }
        for node in nodes.iter() {
            if let AstKind::CallExpression(call) = node.kind()
                && matches!(
                    call.callee_name(),
                    Some("redirect" | "permanentRedirect" | "getPathname")
                )
                && matches!(
                    call.arguments.first(),
                    Some(Argument::StringLiteral(_) | Argument::TemplateLiteral(_))
                )
                && let Expression::Identifier(name) = &call.callee
                && let Some(symbol) = symbol(self.semantic, name)
                && self.is_navigation(symbol)
            {
                self.lose(
                    call.span.start,
                    format!("`{}` needs {{ href, locale }}", name.name),
                );
            }
        }
    }

    fn is_navigation(&self, symbol: SymbolId) -> bool {
        let id = self.semantic.symbol_declaration(symbol).id();
        matches!(self.semantic.nodes().parent_kind(id), AstKind::ImportDeclaration(import)
            if plain(import.source.value) != "next/navigation")
    }

    fn finish(&mut self, program: &Program<'a>) {
        if self.edits.is_empty() {
            return;
        }
        let is_gone = |statement: &Statement<'a>| {
            let span = statement.span();
            self.dropped.contains(&span)
        };
        let adds_nothing = self.edits.iter().all(|(_, _, text)| text.is_empty());
        self.moved.is_empty = self.needs_nothing
            && adds_nothing
            && program.body.iter().all(|statement| match statement {
                Statement::ImportDeclaration(import) => {
                    is_next_intl(&plain(import.source.value)) || import.specifiers.is_some()
                }
                Statement::ExportNamedDeclaration(export) => export.specifiers.is_empty(),
                Statement::TSTypeAliasDeclaration(_) => true,
                statement => is_gone(statement),
            });
        self.edits.sort_by_key(|(start, end, _)| (*start, *end));
        let mut out = String::with_capacity(self.text.len());
        let mut from = 0;
        for (start, end, text) in &self.edits {
            if *start < from {
                continue;
            }
            out.push_str(self.text.get(from..*start).unwrap_or(""));
            out.push_str(text);
            from = *end;
            let is_after_blank = out.is_empty() || out.ends_with("\n\n");
            let rest = self.text.get(from..).unwrap_or("");
            if text.is_empty() && is_after_blank {
                from += rest.len() - rest.trim_start_matches(['\n', '\r']).len();
            }
        }
        out.push_str(self.text.get(from..).unwrap_or(""));
        self.moved.text = Some(out);
    }
}

pub(super) fn is_next_intl(package: &str) -> bool {
    package == "next-intl" || package.starts_with("next-intl/")
}
