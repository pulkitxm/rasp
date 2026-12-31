use std::collections::BTreeSet;
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, ArrayPatternElement, BindingPattern, CallExpression, Expression, IdentifierReference,
    ImportDeclaration, ImportOrExportKind, JSXAttribute, JSXAttributeItem, JSXAttributeName,
    JSXAttributeValue, JSXElementName, ObjectPropertyKind, Program, PropertyKey,
};
use oxc_parser::Parser;
use oxc_semantic::{NodeId, Semantic, SemanticBuilder, SymbolId};
use oxc_span::GetSpan as _;
use oxc_str::JSStr;

use crate::i18n::formats::line_at;

const FACTORIES: &[&str] = &["useTranslations", "getTranslations", "createTranslator"];
const PACKAGES: &[&str] = &["#i18n", "next-intl"];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key {
    Exact(String),
    Prefix(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Given {
    Nothing,
    Names(BTreeSet<String>),
    Unknown,
}

#[derive(Debug, Clone)]
pub(crate) struct Use {
    pub(crate) key: Key,
    pub(crate) is_raw: bool,
    pub(crate) is_open: bool,
    pub(crate) line: usize,
    pub(crate) given: Given,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Module {
    pub(crate) is_client: bool,
    pub(crate) is_action: bool,
    pub(crate) imports: Vec<String>,
    pub(crate) uses: Vec<Use>,
    pub(crate) scopes: Vec<(Option<String>, usize)>,
    pub(crate) reads_raw_elsewhere: bool,
}

pub(crate) fn read(path: &Path, text: &str) -> Option<Module> {
    let kind = crate::i18n::ast::source_type(path)?;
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
        let mut reader = Reader {
            text,
            semantic: &semantic,
            module: Module::default(),
            raws: 0,
        };
        reader.whole(&parsed.program);
        Some(reader.module)
    })
}

struct Reader<'s, 'a> {
    text: &'s str,
    semantic: &'s Semantic<'a>,
    module: Module,
    raws: usize,
}

impl<'a> Reader<'_, 'a> {
    fn whole(&mut self, program: &Program<'a>) {
        let has = |name: &str| program.directives.iter().any(|each| each.directive == name);
        self.module.is_client = has("use client");
        self.module.is_action = has("use server");
        for node in self.semantic.nodes().iter() {
            match node.kind() {
                AstKind::ImportDeclaration(import) => self.import(import),
                AstKind::ExportFromDeclaration(export)
                    if export.export_kind != ImportOrExportKind::Type =>
                {
                    self.module.imports.push(plain(export.source.value));
                }
                AstKind::ExportAllDeclaration(export)
                    if export.export_kind != ImportOrExportKind::Type =>
                {
                    self.module.imports.push(plain(export.source.value));
                }
                AstKind::ImportExpression(import) => {
                    if let Expression::StringLiteral(source) = &import.source {
                        self.module.imports.push(plain(source.value));
                    }
                }
                AstKind::CallExpression(call) => self.call(node.id(), call),
                AstKind::JSXOpeningElement(element) => {
                    if let JSXElementName::IdentifierReference(name) = &element.name
                        && name.name == "I18nProvider"
                    {
                        let scope = scope_of(&element.attributes);
                        let line = line_at(self.text, element.span.start as usize);
                        self.module
                            .scopes
                            .extend(scope.map(|scope| (literal(scope), line)));
                    }
                }
                AstKind::StaticMemberExpression(member) if member.property.name == "raw" => {
                    self.raws += 1;
                }
                _ => {}
            }
        }
        let known = self.module.uses.iter().filter(|each| each.is_raw).count();
        self.module.reads_raw_elsewhere = self.raws > known;
    }

    fn import(&mut self, import: &ImportDeclaration<'a>) {
        let is_type = import.import_kind == ImportOrExportKind::Type;
        if !is_type {
            self.module.imports.push(plain(import.source.value));
        }
    }

    fn factory(&self, callee: &IdentifierReference<'a>) -> bool {
        if FACTORIES.contains(&callee.name.as_str()) {
            return true;
        }
        let Some(symbol) = self.symbol(callee) else {
            return false;
        };
        let declaration = self.semantic.symbol_declaration(symbol);
        let AstKind::ImportSpecifier(specifier) = declaration.kind() else {
            return false;
        };
        let parent = self.semantic.nodes().parent_kind(declaration.id());
        FACTORIES.contains(&specifier.imported.name().as_str())
            && matches!(parent, AstKind::ImportDeclaration(import)
                if PACKAGES.contains(&plain(import.source.value).split('/').next().unwrap_or("")))
    }

    fn symbol(&self, name: &IdentifierReference<'a>) -> Option<SymbolId> {
        let reference = name.reference_id.get()?;
        self.semantic.scoping().get_reference(reference).symbol_id()
    }

    fn call(&mut self, id: NodeId, call: &CallExpression<'a>) {
        let Expression::Identifier(callee) = &call.callee else {
            return;
        };
        if callee.name == "useMessages" {
            self.whole_of("", call.span.start);
        }
        if !self.factory(callee) {
            return;
        }
        let Some(namespaces) = self.namespaces(call.arguments.first()) else {
            self.whole_of("", call.span.start);
            return;
        };
        for namespace in &namespaces {
            self.translator(id, namespace);
        }
    }

    fn whole_of(&mut self, namespace: &str, at: u32) {
        self.module.uses.push(Use {
            key: Key::Prefix(joined(namespace, "")),
            is_raw: false,
            is_open: true,
            line: line_at(self.text, at as usize),
            given: Given::Unknown,
        });
    }

    fn namespaces(&self, argument: Option<&Argument<'a>>) -> Option<Vec<String>> {
        let Some(argument) = argument else {
            return Some(vec![String::new()]);
        };
        let expression = argument.as_expression()?.get_inner_expression();
        if let Expression::ObjectExpression(object) = expression {
            let mut found = vec![String::new()];
            for property in &object.properties {
                let ObjectPropertyKind::ObjectProperty(property) = property else {
                    return None;
                };
                if property.key.is_specific_static_name("namespace") {
                    found = self.texts(&property.value)?;
                }
            }
            return Some(found);
        }
        self.texts(expression)
    }

    fn texts(&self, expression: &Expression<'a>) -> Option<Vec<String>> {
        let keys = self.keys(expression, "");
        keys.into_iter()
            .map(|key| match key {
                Key::Exact(text) => Some(text),
                Key::Prefix(_) => None,
            })
            .collect()
    }

    fn keys(&self, expression: &Expression<'a>, namespace: &str) -> Vec<Key> {
        match expression.get_inner_expression() {
            Expression::StringLiteral(text) => {
                vec![Key::Exact(joined(namespace, &plain(text.value)))]
            }
            Expression::Identifier(name) if name.name == "undefined" => {
                vec![Key::Exact(joined(namespace, ""))]
            }
            Expression::Identifier(name) => self.constant(name).map_or_else(
                || vec![Key::Prefix(joined(namespace, ""))],
                |value| self.keys(value, namespace),
            ),
            Expression::TemplateLiteral(template) => {
                let head = template.quasis.first();
                let head = head
                    .and_then(|quasi| quasi.value.cooked)
                    .map_or_else(String::new, plain);
                let key = joined(namespace, &head);
                if template.expressions.is_empty() {
                    vec![Key::Exact(key)]
                } else {
                    vec![Key::Prefix(key)]
                }
            }
            Expression::ConditionalExpression(choice) => {
                let mut keys = self.keys(&choice.consequent, namespace);
                keys.extend(self.keys(&choice.alternate, namespace));
                keys
            }
            Expression::LogicalExpression(choice) => {
                let mut keys = self.keys(&choice.left, namespace);
                keys.extend(self.keys(&choice.right, namespace));
                keys
            }
            Expression::BinaryExpression(sum) if sum.operator.as_str() == "+" => {
                let start = self.keys(&sum.left, namespace).into_iter();
                start
                    .map(|key| match key {
                        Key::Exact(text) | Key::Prefix(text) => Key::Prefix(text),
                    })
                    .collect()
            }
            _ => vec![Key::Prefix(joined(namespace, ""))],
        }
    }

    fn constant(&self, name: &IdentifierReference<'a>) -> Option<&Expression<'a>> {
        let declaration = self.semantic.symbol_declaration(self.symbol(name)?);
        let AstKind::VariableDeclarator(declarator) = declaration.kind() else {
            return None;
        };
        let AstKind::VariableDeclaration(statement) =
            self.semantic.nodes().parent_kind(declaration.id())
        else {
            return None;
        };
        let init = declarator.init.as_ref()?.get_inner_expression();
        let is_text = matches!(init, Expression::StringLiteral(_));
        (statement.kind.is_const() && is_text).then_some(init)
    }

    fn translator(&mut self, id: NodeId, namespace: &str) {
        let nodes = self.semantic.nodes();
        let mut at = id;
        while let AstKind::AwaitExpression(_)
        | AstKind::ParenthesizedExpression(_)
        | AstKind::TSAsExpression(_)
        | AstKind::TSNonNullExpression(_) = nodes.parent_kind(at)
        {
            at = nodes.parent_id(at);
        }
        let bound = match nodes.parent_kind(at) {
            AstKind::VariableDeclarator(declarator) => match &declarator.id {
                BindingPattern::BindingIdentifier(name) => name.symbol_id.get(),
                _ => None,
            },
            AstKind::ArrayExpression(_) => self.gathered(at),
            _ => {
                self.used(at, namespace);
                return;
            }
        };
        let Some(symbol) = bound else {
            self.whole_of(namespace, nodes.kind(id).span().start);
            return;
        };
        let references = self.semantic.symbol_references(symbol);
        let found: Vec<NodeId> = references
            .filter(|reference| !reference.is_type())
            .map(oxc_semantic::Reference::node_id)
            .collect();
        for reference in found {
            self.used(reference, namespace);
        }
    }

    fn gathered(&self, element: NodeId) -> Option<SymbolId> {
        let nodes = self.semantic.nodes();
        let list = nodes.parent_id(element);
        let AstKind::ArrayExpression(array) = nodes.kind(list) else {
            return None;
        };
        let span = nodes.kind(element).span();
        let index = array.elements.iter().position(|each| each.span() == span)?;
        let call = nodes.parent_id(list);
        if !matches!(nodes.kind(call), AstKind::CallExpression(_)) {
            return None;
        }
        let awaited = nodes.parent_id(call);
        if !matches!(nodes.kind(awaited), AstKind::AwaitExpression(_)) {
            return None;
        }
        let AstKind::VariableDeclarator(declarator) = nodes.parent_kind(awaited) else {
            return None;
        };
        let BindingPattern::ArrayPattern(pattern) = &declarator.id else {
            return None;
        };
        match pattern.elements.get(index)? {
            ArrayPatternElement::BindingIdentifier(name) => name.symbol_id.get(),
            _ => None,
        }
    }

    fn used(&mut self, id: NodeId, namespace: &str) {
        let nodes = self.semantic.nodes();
        let span = nodes.kind(id).span();
        let parent = nodes.parent_id(id);
        let (function, is_raw) = match nodes.kind(parent) {
            AstKind::StaticMemberExpression(member) if member.object.span() == span => {
                match member.property.name.as_str() {
                    "rich" | "markup" | "has" => (parent, false),
                    "raw" => (parent, true),
                    _ => (id, false),
                }
            }
            _ => (id, false),
        };
        let callee = nodes.kind(function).span();
        match nodes.parent_kind(function) {
            AstKind::CallExpression(call) if call.callee.span() == callee => {
                self.text_call(call, namespace, is_raw);
            }
            _ => self.whole_of(namespace, span.start),
        }
    }

    fn text_call(&mut self, call: &CallExpression<'a>, namespace: &str, is_raw: bool) {
        let first = call.arguments.first().and_then(Argument::as_expression);
        let keys = first.map_or_else(Vec::new, |key| self.keys(key, namespace));
        let given = match call.arguments.get(1) {
            None => Given::Nothing,
            Some(Argument::ObjectExpression(values)) => names_of(&values.properties),
            Some(_) => Given::Unknown,
        };
        let line = line_at(self.text, call.span.start as usize);
        self.module.uses.extend(keys.into_iter().map(|key| Use {
            key,
            is_raw,
            is_open: false,
            line,
            given: given.clone(),
        }));
    }
}

fn names_of(properties: &[ObjectPropertyKind<'_>]) -> Given {
    let mut names = BTreeSet::new();
    for property in properties {
        let ObjectPropertyKind::ObjectProperty(property) = property else {
            return Given::Unknown;
        };
        let name = match &property.key {
            PropertyKey::StaticIdentifier(name) => Some(name.name.to_string()),
            key => key.static_name().map(|name| plain(name.as_js_str())),
        };
        match name {
            Some(name) => _ = names.insert(name),
            None => return Given::Unknown,
        }
    }
    Given::Names(names)
}

fn scope_of<'a>(attributes: &'a [JSXAttributeItem<'a>]) -> Option<&'a JSXAttribute<'a>> {
    attributes.iter().find_map(|attribute| {
        let JSXAttributeItem::Attribute(attribute) = attribute else {
            return None;
        };
        let JSXAttributeName::Identifier(name) = &attribute.name else {
            return None;
        };
        (name.name == "scope").then_some(&**attribute)
    })
}

fn literal(attribute: &JSXAttribute<'_>) -> Option<String> {
    match &attribute.value {
        Some(JSXAttributeValue::StringLiteral(text)) => Some(plain(text.value)),
        _ => None,
    }
}

fn plain(text: JSStr<'_>) -> String {
    text.as_str().unwrap_or_default().to_owned()
}

fn joined(namespace: &str, key: &str) -> String {
    if namespace.is_empty() {
        key.to_owned()
    } else {
        format!("{namespace}.{key}")
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Given, Key, read};

    fn keys(text: &str) -> Vec<String> {
        let module = read(Path::new("page.tsx"), text).unwrap_or_default();
        let uses = module.uses.iter();
        uses.map(|each| {
            let raw = if each.is_raw { "raw " } else { "" };
            match &each.key {
                Key::Exact(key) => format!("{raw}{key}"),
                Key::Prefix(key) => format!("{raw}{key}*"),
            }
        })
        .collect()
    }

    #[test]
    fn calls_name_the_texts_they_read() {
        for (text, expected) in [
            (
                "const t = useTranslations('a'); t('b'); t.rich('c.d', {}); t.raw('e');",
                vec!["a.b", "a.c.d", "raw a.e"],
            ),
            (
                "const t = useTranslations(); t(`x.${y}.z`); t(`w`);",
                vec!["x.*", "w"],
            ),
            (
                "const t = useTranslations('a'); t(z ? 'b' : 'c'); t('k.' + v); t(v);",
                vec!["a.b", "a.c", "a.k.*", "a.*"],
            ),
            (
                "const NS = 'a'; const t = await getTranslations({locale, namespace: NS}); t('b');",
                vec!["a.b"],
            ),
            (
                "const [t, x] = await Promise.all([getTranslations('a'), y()]); t('b');",
                vec!["a.b"],
            ),
            (
                "const t = useTranslations('a'); show(t); t('b');",
                vec!["a.*", "a.b"],
            ),
            (
                "const t = useTranslations('a'); type T = typeof t; const x = <A t={t} />;",
                vec!["a.*"],
            ),
            (
                "(await getTranslations('a'))('b'); useTranslations('c')('d');",
                vec!["a.b", "c.d"],
            ),
            (
                "const t = useTranslations(name); t('b'); const m = useMessages();",
                vec!["*", "*"],
            ),
            (
                "import {useTranslations as useT} from '#i18n'; const t = useT('a'); t('b');",
                vec!["a.b"],
            ),
            (
                "import {createTranslator} from '#i18n/format'; const t = await createTranslator({locale, namespace: 'a'}); t('b');",
                vec!["a.b"],
            ),
            (
                "function A() { const t = useTranslations('a'); return t('x') } function B() { const t = useTranslations('b'); return t('y') }",
                vec!["a.x", "b.y"],
            ),
        ] {
            assert_eq!(keys(text), expected, "{text}");
        }
    }

    #[test]
    fn a_module_knows_its_side_imports_and_scopes() {
        let text = "'use client';\nimport a from './a';\nimport type b from './b';\nexport * from './c';\nimport('./d');\nconst x = <I18nProvider scope=\"cart\" />;\nconst y = <I18nProvider />;\nconst t = useTranslations(); t('k', {n, ['m']: 1});";
        let module = read(Path::new("page.tsx"), text).unwrap_or_default();
        assert!(module.is_client && !module.is_action);
        assert_eq!(module.imports, ["./a", "./c", "./d"]);
        assert_eq!(module.scopes, [(Some("cart".to_owned()), 6)]);
        let given = module.uses.first().map(|each| each.given.clone());
        let names = ["m", "n"].map(str::to_owned).into();
        assert_eq!(given, Some(Given::Names(names)));
    }
}
