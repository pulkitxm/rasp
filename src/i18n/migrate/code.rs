use std::collections::BTreeSet;
use std::path::Path;

use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, BindingPattern, CallExpression, Expression, ImportDeclarationSpecifier,
    ImportOrExportKind, JSXAttributeItem, JSXAttributeName, JSXAttributeValue, JSXElementName,
    JSXOpeningElement, ObjectPropertyKind, Program, Statement,
};
use oxc_resolver::Resolver;
use oxc_semantic::{NodeId, Semantic, SymbolId};
use oxc_span::{GetSpan, Span};
use serde_json::{Map, Value};

use super::Lost;
use super::callers::{ONLY_OURS, Origin, origin};
use super::imports::{HOOKS, Import, PROXY, ROUTING};
use super::request::{self, Request};
use super::value::{Place, plain, with_code};

const NAVIGATION: &[&str] = &[
    "Link",
    "getPathname",
    "permanentRedirect",
    "redirect",
    "usePathname",
    "useRouter",
];
const KEPT_PROPS: &[&str] = &["children", "key", "locale", "now", "timeZone"];
const KEPT_BY_CLIENTS: &[&str] = &["getMessageFallback", "messages", "onError"];

#[derive(Debug, Default)]
pub(super) struct Moved {
    pub(super) text: Option<String>,
    pub(super) is_empty: bool,
    pub(super) settings: Map<String, Value>,
    pub(super) request: Option<Request>,
    pub(super) is_typed: bool,
    pub(super) keeps_package: bool,
    pub(super) makes: Vec<Maker>,
    pub(super) lost: Vec<Lost>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Maker {
    Routing,
    Navigation,
    Proxy,
    Request,
    Plugin,
    Provider,
}

pub(super) struct Mover<'s, 'a> {
    pub(super) text: &'s str,
    pub(super) semantic: &'s Semantic<'a>,
    pub(super) place: Place<'s>,
    pub(super) is_client: bool,
    pub(super) edits: Vec<(usize, usize, String)>,
    pub(super) imports: Vec<Import>,
    pub(super) needed: Vec<(&'static str, String)>,
    pub(super) makers: Vec<(SymbolId, Maker)>,
    pub(super) dropped: Vec<Span>,
    pub(super) has_imports: bool,
    pub(super) end: &'static str,
    pub(super) moved: Moved,
}

pub(super) fn concerns(text: &str) -> bool {
    text.contains("next-intl")
        || text.contains("IntlMessages")
        || text.to_ascii_lowercase().contains("x-next-intl-locale")
}

pub(super) fn names_package(text: &str) -> bool {
    ["\"next-intl", "'next-intl"]
        .iter()
        .any(|start| text.contains(start))
}

pub(super) fn moved(
    path: &Path,
    text: &str,
    resolver: &Resolver,
    is_client: bool,
) -> Option<Moved> {
    with_code(path, text, |semantic, program| {
        let mut statements = program.body.iter();
        let has_no_end = statements.any(|statement| {
            let span = statement.span();
            let text = text.get(span.start as usize..span.end as usize);
            matches!(statement, Statement::ImportDeclaration(_))
                && text.is_some_and(|text| !text.ends_with(';'))
        });
        let mut mover = Mover {
            text,
            semantic,
            place: Place {
                path,
                text,
                resolver,
                steps: 0,
            },
            is_client,
            edits: Vec::new(),
            imports: Vec::new(),
            needed: Vec::new(),
            makers: Vec::new(),
            dropped: Vec::new(),
            has_imports: false,
            end: if has_no_end { "" } else { ";" },
            moved: Moved::default(),
        };
        mover.whole(program);
        mover.moved
    })
}

pub(super) fn maker(package: &str, name: &str) -> Option<Maker> {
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
    pub(super) fn lose(&mut self, at: u32, what: impl Into<String>) {
        let line = self.place.line(at);
        self.moved
            .lost
            .push(Lost::open(self.place.path, line, what));
    }

    pub(super) fn tell(&mut self, at: u32, what: impl Into<String>) {
        let line = self.place.line(at);
        self.moved
            .lost
            .push(Lost::told(self.place.path, line, what));
    }

    pub(super) fn replace(&mut self, span: Span, text: impl Into<String>) {
        self.edits
            .push((span.start as usize, span.end as usize, text.into()));
    }

    pub(super) fn drop_statement(&mut self, span: Span) {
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
        self.needed.push((package, name.into()));
    }

    fn whole(&mut self, program: &'a Program<'a>) {
        self.read_imports(program);
        self.written_types();
        self.required();
        for (made, kind) in std::mem::take(&mut self.makers) {
            self.moved.makes.push(kind);
            for (id, call) in self.calls_of(made) {
                self.made(id, call, kind);
            }
        }
        self.providers(program);
        self.types(program);
        self.unused(program);
        self.read_messages();
        self.named_elsewhere();
        self.still_used();
        self.write_imports(program);
        self.finish(program);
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

    fn statement(&mut self, id: NodeId) -> Span {
        let nodes = self.semantic.nodes();
        let mut at = id;
        loop {
            let span = nodes.kind(at).span();
            match nodes.kind(at) {
                AstKind::VariableDeclaration(declaration) => {
                    if declaration.declarations.len() > 1 {
                        self.lose(
                            span.start,
                            "other names are declared in this statement: give next-intl its own one first",
                        );
                    }
                    return match nodes.parent_kind(at) {
                        AstKind::ExportDeclaration(export) => export.span,
                        _ => span,
                    };
                }
                AstKind::ExpressionStatement(_)
                | AstKind::ReturnStatement(_)
                | AstKind::ExportDefaultDeclaration(_)
                | AstKind::Program(_) => return span,
                _ => at = nodes.parent_id(at),
            }
        }
    }

    fn still_used(&mut self) {
        let provided: BTreeSet<&str> = self
            .needed
            .iter()
            .map(|(_, name)| name.rsplit(' ').next().unwrap_or(name))
            .collect();
        let nodes = self.semantic.nodes();
        let is_gone = |at: Span| {
            self.dropped
                .iter()
                .any(|span| span.start <= at.start && at.end <= span.end)
        };
        let mut found = Vec::new();
        for symbol in self.semantic.scoping().symbol_ids() {
            let name = self.semantic.scoping().symbol_name(symbol);
            let declaration = self.semantic.symbol_declaration(symbol);
            let is_import = matches!(
                declaration.kind(),
                AstKind::ImportSpecifier(_)
                    | AstKind::ImportDefaultSpecifier(_)
                    | AstKind::ImportNamespaceSpecifier(_)
            );
            let span = declaration.kind().span();
            if is_import || provided.contains(name) || !is_gone(span) {
                continue;
            }
            let mut references = self.semantic.symbol_references(symbol);
            if references.any(|each| !is_gone(nodes.kind(each.node_id()).span())) {
                found.push((span.start, name.to_owned()));
            }
        }
        for (at, name) in found {
            self.lose(
                at,
                format!("`{name}` goes with next-intl, and is still used here"),
            );
        }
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
                let request = request::read(&self.place, self.semantic, call);
                self.moved.request = Some(request);
                let statement = self.statement(id);
                self.drop_statement(statement);
            }
            Maker::Plugin => self.plugin(id, call),
            Maker::Provider => {}
        }
    }

    fn options(&mut self, call: &CallExpression<'a>) {
        for argument in &call.arguments {
            let Some(expression) = argument.as_expression() else {
                self.lose(call.span.start, "the settings are not a plain object");
                continue;
            };
            if let Expression::Identifier(name) = expression.get_inner_expression()
                && self.place.is_made_by(self.semantic, name, "defineRouting")
            {
                continue;
            }
            let Expression::ObjectExpression(object) = expression.get_inner_expression() else {
                match self.place.value(self.semantic, expression) {
                    Some(Value::Object(values)) => self.set(call.span.start, values),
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
                        Some(Value::Object(values)) => self.set(span.start, values),
                        _ => self.lose(span.start, "a setting is not a plain value"),
                    }
                    continue;
                };
                match self.place.value(self.semantic, value) {
                    Some(value) => self.set(span.start, std::iter::once((name, value)).collect()),
                    None => self.lose(span.start, format!("`{name}` is not a plain value")),
                }
            }
        }
    }

    fn set(&mut self, at: u32, values: Map<String, Value>) {
        let domains = values.get("domains").and_then(Value::as_array);
        let has_prefixes = domains.into_iter().flatten().any(|domain| {
            let prefix = domain.get("localePrefix");
            prefix.is_some_and(|prefix| prefix.get("prefixes").is_some())
        });
        if has_prefixes {
            let what = "a domain with own `prefixes` has no counterpart, so its addresses change";
            self.lose(at, what);
        }
        self.moved.settings.extend(values);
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

    pub(super) fn text_of(&self, span: Span) -> &str {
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

    pub(super) fn quote(&self) -> char {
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
                let name = name.map_or_else(String::new, |name| plain(name.as_js_str()));
                let only_types = property.as_property().is_some_and(|each| {
                    matches!(each.value.get_inner_expression(), Expression::ObjectExpression(options)
                        if options.properties.iter().all(|each| each.as_property().is_some_and(|each| {
                            each.key.is_specific_static_name("createMessagesDeclaration")
                        })))
                });
                let at = property.span().start;
                match name.as_str() {
                    "requestConfig" => {}
                    "experimental" if only_types => self.tell(
                        at,
                        "`createMessagesDeclaration` is dropped: the generated files hold the types",
                    ),
                    _ => self.lose(at, format!("`{name}` of the plugin is dropped")),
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
        let Some(inner) = call.arguments.first().map(GetSpan::span) else {
            self.dropped.push(call.span);
            self.replace(call.span, "{}");
            return;
        };
        self.dropped.push(Span::new(call.span.start, inner.start));
        self.replace(Span::new(call.span.start, inner.start), "");
        self.replace(Span::new(inner.end, call.span.end), "");
    }

    fn providers(&mut self, program: &Program<'a>) {
        let imports = program.body.iter().filter_map(|statement| match statement {
            Statement::ImportDeclaration(import) if is_next_intl(&plain(import.source.value)) => {
                import.specifiers.as_ref()
            }
            _ => None,
        });
        let names: Vec<String> = imports
            .flatten()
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
            if self.is_client && name == "messages" {
                self.messages(attribute);
            }
            let is_kept = KEPT_PROPS.contains(&name.as_str())
                || self.is_client && KEPT_BY_CLIENTS.contains(&name.as_str());
            if is_kept {
                continue;
            }
            let value = match attribute {
                JSXAttributeItem::Attribute(each) => value_of(each.value.as_ref()),
                JSXAttributeItem::SpreadAttribute(_) => None,
            };
            let value = value.and_then(|value| self.place.value(self.semantic, value));
            match (name.as_str(), value) {
                ("messages", _) => {}
                ("formats", Some(value @ Value::Object(_))) => {
                    drop(self.moved.settings.insert(name, value));
                }
                ("formats", _) => self.lose(
                    span.start,
                    "`formats` of the provider are no plain values: set them in [i18n.generate.formats]",
                ),
                _ => self.tell(span.start, format!("`{name}` of the provider is dropped")),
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

    fn messages(&mut self, attribute: &JSXAttributeItem<'a>) {
        let JSXAttributeItem::Attribute(attribute) = attribute else {
            return;
        };
        let found = value_of(attribute.value.as_ref())
            .map_or(Origin::Other, |value| origin(self.semantic, value));
        match found {
            Origin::Ours => {}
            Origin::Given => self.moved.makes.push(Maker::Provider),
            Origin::Data(symbol) if self.is_only_given(symbol) && self.compiled(symbol) => {}
            Origin::Data(_) | Origin::Other => self.lose(attribute.span.start, ONLY_OURS),
        }
    }

    fn is_only_given(&self, symbol: SymbolId) -> bool {
        let nodes = self.semantic.nodes();
        self.semantic.symbol_references(symbol).all(|reference| {
            nodes
                .ancestor_kinds(reference.node_id())
                .take(2)
                .any(|kind| matches!(kind, AstKind::JSXExpressionContainer(_)))
        })
    }

    fn compiled(&mut self, symbol: SymbolId) -> bool {
        let id = self.semantic.symbol_declaration(symbol).id();
        let AstKind::ImportDeclaration(import) = self.semantic.nodes().parent_kind(id) else {
            return false;
        };
        let source = plain(import.source.value);
        let name = source.rsplit('/').next().unwrap_or(&source);
        let locale = name.trim_end_matches(".json");
        if !crate::i18n::plural::is_locale(locale) {
            return false;
        }
        if !self
            .edits
            .iter()
            .any(|(start, _, _)| *start == import.source.span.start as usize)
        {
            let quote = self.quote();
            let text = format!("{quote}{HOOKS}/messages/{locale}{quote}");
            self.replace(import.source.span, text);
        }
        true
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
                    let Some(types) = types.map(GetSpan::span) else {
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
                    && references.all(|each| {
                        let at = nodes.kind(each.node_id()).span();
                        is_inside(&self.dropped, at) || is_inside(&[span], at)
                    })
                {
                    found.push((declaration.id(), span));
                }
            }
            if found.is_empty() {
                return;
            }
            for (id, span) in found {
                self.dropped.push(span);
                match nodes.kind(id) {
                    AstKind::VariableDeclarator(_) => {
                        let statement = nodes.parent_kind(id).span();
                        self.drop_statement(statement);
                    }
                    AstKind::Function(_)
                    | AstKind::TSTypeAliasDeclaration(_)
                    | AstKind::TSInterfaceDeclaration(_) => self.drop_statement(span),
                    _ => {}
                }
            }
            self.imports_without(program);
        }
    }

    fn read_messages(&mut self) {
        let nodes = self.semantic.nodes();
        for node in nodes.iter() {
            let at = match node.kind() {
                AstKind::StaticMemberExpression(member)
                    if origin(self.semantic, &member.object) == Origin::Ours =>
                {
                    member.span
                }
                AstKind::ComputedMemberExpression(member)
                    if origin(self.semantic, &member.object) == Origin::Ours =>
                {
                    member.span
                }
                _ => continue,
            };
            let is_gone = self
                .dropped
                .iter()
                .any(|span| span.start <= at.start && at.end <= span.end);
            if !is_gone {
                let what = "the texts of getMessages() are no longer nested: read this one with t() or t.raw()";
                self.lose(at.start, what);
            }
        }
    }

    fn removable(&self, id: NodeId, kind: AstKind<'a>) -> Option<Span> {
        let nodes = self.semantic.nodes();
        let is_top = |id: NodeId| matches!(nodes.parent_kind(id), AstKind::Program(_));
        match kind {
            AstKind::ImportSpecifier(each) => Some(each.span),
            AstKind::ImportDefaultSpecifier(each) => Some(each.span),
            AstKind::TSTypeAliasDeclaration(each) if is_top(id) => Some(each.span),
            AstKind::TSInterfaceDeclaration(each) if is_top(id) => Some(each.span),
            AstKind::Function(each) if is_top(id) && self.moved.request.is_some() => {
                Some(each.span)
            }
            AstKind::VariableDeclarator(each) => {
                let AstKind::VariableDeclaration(statement) = nodes.parent_kind(id) else {
                    return None;
                };
                let is_plain = matches!(
                    each.init.as_ref()?.get_inner_expression(),
                    Expression::ArrowFunctionExpression(_)
                        | Expression::FunctionExpression(_)
                        | Expression::StringLiteral(_)
                        | Expression::ArrayExpression(_)
                        | Expression::ObjectExpression(_)
                );
                let is_helper = self.moved.request.is_some()
                    && is_plain
                    && is_top(nodes.parent_id(id))
                    && statement.declarations.len() == 1;
                if is_helper {
                    return Some(each.span);
                }
                let init = match each.init.as_ref()?.get_inner_expression() {
                    Expression::AwaitExpression(waited) => waited.argument.get_inner_expression(),
                    init => init,
                };
                let is_messages = match init {
                    Expression::CallExpression(call) => {
                        let mut given = call.arguments.iter().filter_map(Argument::as_expression);
                        origin(self.semantic, init) == Origin::Ours
                            || given.any(|given| origin(self.semantic, given) == Origin::Ours)
                    }
                    _ => false,
                };
                (statement.declarations.len() == 1 && is_messages).then_some(each.span)
            }
            _ => None,
        }
    }

    fn imports_without(&mut self, program: &Program<'a>) {
        for statement in &program.body {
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

    fn finish(&mut self, program: &Program<'a>) {
        if self.edits.is_empty() {
            return;
        }
        let is_gone = |statement: &Statement<'a>| {
            let span = statement.span();
            self.dropped.contains(&span)
        };
        let adds_nothing = self.edits.iter().all(|(_, _, text)| text.is_empty());
        self.moved.is_empty = !self.has_imports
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

fn value_of<'v, 'a>(value: Option<&'v JSXAttributeValue<'a>>) -> Option<&'v Expression<'a>> {
    match value? {
        JSXAttributeValue::ExpressionContainer(value) => value.expression.as_expression(),
        _ => None,
    }
}

pub(super) fn is_next_intl(package: &str) -> bool {
    package == "next-intl" || package.starts_with("next-intl/")
}
