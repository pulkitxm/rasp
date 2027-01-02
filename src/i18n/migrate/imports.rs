use std::collections::{BTreeMap, BTreeSet};

use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingPattern, ExportFromDeclaration, ImportDeclaration, ImportDeclarationSpecifier,
    ImportOrExportKind, Program, Statement,
};
use oxc_semantic::{NodeId, Semantic, SymbolId};
use oxc_span::{GetSpan as _, Span};

use super::code::{Mover, is_next_intl, maker};
use super::value::plain;

pub(super) const HOOKS: &str = "#i18n";
pub(super) const SERVER: &str = "#i18n/server";
pub(super) const ROUTING: &str = "#i18n/routing";
pub(super) const PROXY: &str = "#i18n/proxy";
pub(super) const FORMAT: &str = "#i18n/format";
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
    "Formats",
    "Locale",
    "hasLocale",
    "useFormatter",
    "useLocale",
    "useMessages",
    "useNow",
    "useTimeZone",
    "useTranslations",
];
const PROVIDER: &str = "NextIntlClientProvider";
const MOCKS: &[&str] = &[
    "doMock",
    "doUnmock",
    "importActual",
    "importMock",
    "mock",
    "module",
    "requireActual",
    "requireMock",
    "unmock",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Target {
    pub(super) package: &'static str,
    pub(super) name: &'static str,
}

#[derive(Debug)]
pub(super) struct Part {
    pub(super) span: Span,
    pub(super) name: String,
    written: String,
    pub(super) symbol: Option<SymbolId>,
    is_type: bool,
    pub(super) package: Option<&'static str>,
}

#[derive(Debug)]
pub(super) struct Import {
    pub(super) span: Span,
    source: Span,
    pub(super) package: String,
    is_type: bool,
    pub(super) parts: Vec<Part>,
}

pub(super) fn target(package: &str, name: &str, is_client: bool) -> Option<Target> {
    let new = name.trim_start_matches("unstable_");
    let held = |package, names: &[&'static str]| {
        let name = names.iter().find(|name| **name == new)?;
        Some(Target { package, name })
    };
    match package {
        "next-intl" if new == PROVIDER => Some(Target {
            package: if is_client { HOOKS } else { SERVER },
            name: "I18nProvider",
        }),
        "next-intl" if matches!(new, "AbstractIntlMessages" | "Messages") => Some(Target {
            package: HOOKS,
            name: "Messages",
        }),
        "next-intl" => held(HOOKS, HELD_BY_HOOKS),
        "next-intl/server" => held(SERVER, HELD_BY_SERVER),
        "next-intl/link" if name == "default" => Some(Target {
            package: HOOKS,
            name: "Link",
        }),
        "next-intl/client" => held(HOOKS, &["usePathname", "useRouter"]),
        _ => None,
    }
}

impl<'a> Mover<'_, 'a> {
    pub(super) fn read_imports(&mut self, program: &'a Program<'a>) {
        for statement in &program.body {
            match statement {
                Statement::ImportDeclaration(import)
                    if is_next_intl(&plain(import.source.value)) =>
                {
                    let import = self.import(import);
                    self.imports.push(import);
                }
                Statement::ExportFromDeclaration(export)
                    if is_next_intl(&plain(export.source.value)) =>
                {
                    self.passed_on(export);
                }
                Statement::ExportAllDeclaration(export)
                    if is_next_intl(&plain(export.source.value)) =>
                {
                    self.moved.keeps_package = true;
                    self.lose(
                        export.span.start,
                        "`export *` of next-intl: name what is exported",
                    );
                }
                _ => {}
            }
        }
    }

    fn import(&mut self, import: &ImportDeclaration<'a>) -> Import {
        let package = plain(import.source.value);
        let is_type = import.import_kind == ImportOrExportKind::Type;
        let mut parts = Vec::new();
        for specifier in import.specifiers.iter().flatten() {
            let (name, local, is_type) = match specifier {
                ImportDeclarationSpecifier::ImportSpecifier(each) => (
                    each.imported.name().to_string(),
                    &each.local,
                    is_type || each.import_kind == ImportOrExportKind::Type,
                ),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(each) => {
                    ("default".to_owned(), &each.local, is_type)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(each) => {
                    ("*".to_owned(), &each.local, is_type)
                }
            };
            let symbol = local.symbol_id.get();
            if let (Some(kind), Some(symbol)) = (maker(&package, &name), symbol) {
                self.makers.push((symbol, kind));
            }
            let found = target(&package, &name, self.is_client);
            let written = if let Some(found) = found {
                let is_renamed = name != found.name && local.name == name.as_str();
                if local.name == found.name || is_renamed && self.rename(symbol, found.name) {
                    found.name.to_owned()
                } else {
                    format!("{} as {}", found.name, local.name)
                }
            } else {
                let text = self.text_of(specifier.span());
                text.trim_start_matches("type ").to_owned()
            };
            parts.push(Part {
                span: specifier.span(),
                name,
                written,
                symbol,
                is_type,
                package: found.map(|found| found.package),
            });
        }
        Import {
            span: import.span,
            source: import.source.span,
            package,
            is_type,
            parts,
        }
    }

    fn rename(&mut self, symbol: Option<SymbolId>, new: &str) -> bool {
        let Some(symbol) = symbol else {
            return false;
        };
        let nodes = self.semantic.nodes();
        let places: Vec<NodeId> = self
            .semantic
            .symbol_references(symbol)
            .map(oxc_semantic::Reference::node_id)
            .collect();
        let is_bound = places.iter().any(|place| match nodes.parent_kind(*place) {
            AstKind::ObjectProperty(property) => property.shorthand,
            AstKind::ExportSpecifier(_) => true,
            _ => false,
        });
        let mut names = self.semantic.scoping().symbol_names();
        if is_bound || names.any(|name| name == new) {
            return false;
        }
        for place in places {
            self.replace(nodes.kind(place).span(), new);
        }
        true
    }

    fn passed_on(&mut self, export: &ExportFromDeclaration<'a>) {
        let package = plain(export.source.value);
        let is_client = self.is_client;
        let of = |name: &str| target(&package, name, is_client);
        let unknown = export
            .specifiers
            .iter()
            .find(|each| of(&each.local.name()).is_none());
        if let Some(unknown) = unknown {
            self.moved.keeps_package = true;
            let what = format!("`{}` of {package} has no counterpart", unknown.local.name());
            self.lose(unknown.span.start, what);
            return;
        }
        let quote = self.quote();
        let is_text = |name: &str| name == "Locale" && !self.project.names_locale;
        if export
            .specifiers
            .iter()
            .any(|each| is_text(&each.local.name()))
        {
            let (types, others): (Vec<_>, Vec<_>) = export
                .specifiers
                .iter()
                .partition(|each| is_text(&each.local.name()));
            let mut lines: Vec<String> = types
                .iter()
                .map(|each| format!("export type {} = string{}", each.exported.name(), self.end))
                .collect();
            if !others.is_empty() {
                let names: Vec<&str> = others.iter().map(|each| self.text_of(each.span)).collect();
                let keyword = if export.export_kind == ImportOrExportKind::Type {
                    "export type"
                } else {
                    "export"
                };
                let names = names.join(", ");
                lines.insert(
                    0,
                    format!(
                        "{keyword} {{ {names} }} from {quote}{HOOKS}{quote}{}",
                        self.end
                    ),
                );
            }
            self.replace(export.span, lines.join("\n"));
            return;
        }
        let mut is_server = false;
        for specifier in &export.specifiers {
            let name = specifier.local.name().to_string();
            let Some(found) = of(&name) else {
                continue;
            };
            is_server |= found.package == SERVER;
            if name != found.name {
                let text = format!("{} as {}", found.name, specifier.exported.name());
                self.replace(specifier.span, text);
            }
        }
        let target = if is_server { SERVER } else { HOOKS };
        self.replace(export.source.span, format!("{quote}{target}{quote}"));
    }

    fn is_gone(&self, part: &Part) -> bool {
        let is_read = part
            .symbol
            .is_some_and(|symbol| self.semantic.symbol_references(symbol).next().is_some());
        self.dropped.contains(&part.span) || part.package.is_none() && !is_read
    }

    pub(super) fn write_imports(&mut self, program: &Program<'a>) {
        let imports = std::mem::take(&mut self.imports);
        let mut needed: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        for (package, name) in std::mem::take(&mut self.needed) {
            _ = needed.entry(package).or_default().insert(name);
        }
        let moved = |import: &Import| -> Vec<(Option<&'static str>, String, Span)> {
            let parts = import.parts.iter().filter(|part| !self.is_gone(part));
            parts
                .map(|part| {
                    let text = if part.package.is_none() {
                        self.text_of(part.span).to_owned()
                    } else if part.is_type {
                        format!("type {}", part.written)
                    } else {
                        part.written.clone()
                    };
                    (part.package, text, part.span)
                })
                .collect()
        };
        let mut parts: Vec<_> = imports.iter().map(moved).collect();
        let is_server = parts.iter().flatten().any(|part| part.0 == Some(SERVER));
        if is_server {
            for part in parts.iter_mut().flatten() {
                part.0 = part
                    .0
                    .map(|package| if package == HOOKS { SERVER } else { package });
            }
        }
        let holders = |package: &str, needed: &BTreeMap<&str, BTreeSet<String>>| {
            let of = |list: &&Vec<_>| {
                let mut list: std::slice::Iter<'_, (Option<&str>, String, Span)> = list.iter();
                list.any(|part| part.0 == Some(package))
            };
            parts.iter().filter(of).count() + usize::from(needed.contains_key(package))
        };
        let mut stay = Vec::new();
        for (import, parts) in imports.iter().zip(&parts) {
            let is_named = import.parts.iter().all(|part| part.name != "default");
            let is_whole = !parts.is_empty() && is_named && parts.len() == import.parts.len();
            let first = parts.first().and_then(|part| part.0);
            if let Some(package) = first
                && is_whole
                && parts.iter().all(|part| part.0 == Some(package))
                && holders(package, &needed) == 1
            {
                stay.push((import, package));
                continue;
            }
            for (package, text, _) in parts {
                if let Some(package) = package {
                    _ = needed.entry(package).or_default().insert(text.clone());
                }
            }
        }
        let stay: Vec<(Span, &str)> = stay
            .into_iter()
            .map(|(import, package)| (import.span, package))
            .collect();
        for (import, parts) in imports.iter().zip(&parts) {
            self.name_unknown(import);
            if let Some((_, package)) = stay.iter().find(|(span, _)| *span == import.span) {
                self.in_place(import, parts, package);
                continue;
            }
            let own: Vec<&str> = parts
                .iter()
                .filter(|part| part.0.is_none())
                .map(|part| part.1.as_str())
                .collect();
            if own.len() == import.parts.len() {
                continue;
            }
            let statements = self.statements(&std::mem::take(&mut needed));
            let own = (!own.is_empty()).then(|| {
                let keyword = if import.is_type {
                    "import type"
                } else {
                    "import"
                };
                let (named, whole): (Vec<&str>, Vec<&str>) =
                    own.iter().copied().partition(|text| {
                        import.parts.iter().any(|part| {
                            self.text_of(part.span) == *text
                                && !matches!(part.name.as_str(), "default" | "*")
                        })
                    });
                let named = (!named.is_empty()).then(|| format!("{{ {} }}", named.join(", ")));
                let list: Vec<String> = whole.into_iter().map(str::to_owned).chain(named).collect();
                let source = self.text_of(import.source);
                format!("{keyword} {} from {source}{}", list.join(", "), self.end)
            });
            let text: Vec<String> = statements.into_iter().chain(own).collect();
            if text.is_empty() {
                self.drop_statement(import.span);
            } else {
                self.replace(import.span, text.join("\n"));
            }
        }
        let statements = self.statements(&needed);
        if !statements.is_empty() {
            let at = imports.first().map_or_else(
                || program.directives.last().map_or(0, |last| last.span.end),
                |import| import.span.start,
            );
            let text = statements.join("\n");
            let text = if imports.is_empty() && at > 0 {
                format!("\n\n{text}")
            } else {
                format!("{text}\n")
            };
            self.edits.push((at as usize, at as usize, text));
        }
        self.has_imports = self.has_imports || !stay.is_empty();
    }

    fn name_unknown(&mut self, import: &Import) {
        for part in import.parts.iter().filter(|part| part.package.is_none()) {
            if self.is_gone(part) {
                continue;
            }
            self.moved.keeps_package = true;
            if self.stuck.contains(&part.span) {
                continue;
            }
            let what = match part.name.as_str() {
                "*" => format!("`import *` of {}: import the names you use", import.package),
                name => format!("`{name}` of {} has no counterpart", import.package),
            };
            self.lose(part.span.start, what);
        }
    }

    fn in_place(
        &mut self,
        import: &Import,
        parts: &[(Option<&'static str>, String, Span)],
        package: &str,
    ) {
        for (_, text, span) in parts {
            let text = if import.is_type {
                text.trim_start_matches("type ")
            } else {
                text
            };
            if self.text_of(*span) != text {
                self.replace(*span, text);
            }
        }
        let quote = self.text_of(import.source).chars().next().unwrap_or('"');
        self.replace(import.source, format!("{quote}{package}{quote}"));
    }

    fn statements(&mut self, needed: &BTreeMap<&str, BTreeSet<String>>) -> Vec<String> {
        self.has_imports |= !needed.is_empty();
        let quote = self.quote();
        let end = self.end;
        let write = |(package, names): (&&str, &BTreeSet<String>)| {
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
            format!("{keyword} {{ {names} }} from {quote}{package}{quote}{end}")
        };
        needed.iter().map(write).collect()
    }

    pub(super) fn named_elsewhere(&mut self) {
        let nodes = self.semantic.nodes();
        for node in nodes.iter() {
            let AstKind::StringLiteral(text) = node.kind() else {
                continue;
            };
            let value = plain(text.value);
            let is_header = value.eq_ignore_ascii_case("x-next-intl-locale");
            if !is_next_intl(&value) && !is_header || self.is_done(text.span) {
                continue;
            }
            let quote = self.text_of(text.span).chars().next().unwrap_or('"');
            if is_header {
                self.replace(text.span, format!("{quote}x-i18n-locale{quote}"));
                continue;
            }
            let target = match value.as_str() {
                "next-intl" => Some(HOOKS),
                "next-intl/server" => Some(SERVER),
                _ => None,
            };
            let at = text.span.start;
            match target {
                Some(target) if self.can_follow(node.id(), &value) => {
                    self.replace(text.span, format!("{quote}{target}{quote}"));
                }
                _ if is_loaded(self.semantic, node.id()) => {
                    self.moved.keeps_package = true;
                    self.lose(at, format!("`{value}` is still loaded here"));
                }
                _ => {
                    let what = format!(
                        "`{value}` is named here in a text: take it out if it stands for the package"
                    );
                    self.tell(at, what);
                }
            }
        }
    }
}

pub(super) fn is_loaded(semantic: &Semantic<'_>, id: NodeId) -> bool {
    match semantic.nodes().parent_kind(id) {
        AstKind::ImportExpression(_)
        | AstKind::TSImportType(_)
        | AstKind::TSExternalModuleReference(_)
        | AstKind::ImportDeclaration(_)
        | AstKind::ExportFromDeclaration(_)
        | AstKind::TSExternalModuleDeclaration(_) => true,
        AstKind::CallExpression(call) => call
            .callee_name()
            .is_some_and(|name| MOCKS.contains(&name) || matches!(name, "require" | "resolve")),
        _ => false,
    }
}

impl Mover<'_, '_> {
    fn can_follow(&mut self, id: NodeId, package: &str) -> bool {
        let nodes = self.semantic.nodes();
        match nodes.parent_kind(id) {
            AstKind::CallExpression(call)
                if call.callee_name().is_some_and(|name| MOCKS.contains(&name)) =>
            {
                let within = call.span;
                for node in nodes.iter() {
                    if let AstKind::ObjectProperty(property) = node.kind()
                        && within.start <= property.span.start
                        && property.span.end <= within.end
                        && property.key.is_specific_static_name(PROVIDER)
                    {
                        let value = self.text_of(property.value.span()).to_owned();
                        self.replace(property.span, format!("I18nProvider: {value}"));
                    }
                }
                true
            }
            AstKind::TSImportType(_) => true,
            AstKind::CallExpression(_) | AstKind::ImportExpression(_) => {
                let is_held = |name: &str| {
                    target(package, name, true).is_some_and(|found| found.name == name)
                };
                let taken = nodes.ancestor_kinds(id).skip(1).find(|kind| {
                    !matches!(
                        kind,
                        AstKind::AwaitExpression(_) | AstKind::ParenthesizedExpression(_)
                    )
                });
                match taken {
                    Some(AstKind::StaticMemberExpression(member)) => is_held(&member.property.name),
                    Some(AstKind::VariableDeclarator(declarator)) => {
                        let BindingPattern::ObjectPattern(pattern) = &declarator.id else {
                            return false;
                        };
                        pattern.properties.iter().all(|property| {
                            let name = property.key.static_name();
                            name.is_some_and(|name| is_held(&plain(name.as_js_str())))
                        })
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn is_done(&self, at: Span) -> bool {
        let is_dropped = self
            .dropped
            .iter()
            .any(|span| span.start <= at.start && at.end <= span.end);
        let is_kept = self.semantic.nodes().iter().any(|node| match node.kind() {
            AstKind::ImportDeclaration(import) => import.source.span == at,
            AstKind::ExportFromDeclaration(export) => export.source.span == at,
            AstKind::ExportAllDeclaration(export) => export.source.span == at,
            _ => false,
        });
        is_dropped || is_kept
    }
}
