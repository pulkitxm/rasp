#![expect(
    clippy::excessive_nesting,
    reason = "AST, glob and graph walks mirror nested node shapes"
)]

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, BinaryOperator, BindingPattern, Comment, Declaration,
    ExportDefaultDeclarationKind, Expression, ImportDeclarationSpecifier, ImportOrExportKind,
    JSXMemberExpression, JSXMemberExpressionObject, ModuleExportName, ObjectPropertyKind, Program,
    PropertyKey, RegExpFlags, Statement, StaticMemberExpression, TSEnumMemberName,
    TSModuleReference, TSQualifiedName, TSType, TSTypeName, TSTypeOperatorOperator, TSTypeQuery,
    TSTypeQueryExprName, VariableDeclarator,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan as _, SourceType, Span};
use oxc_str::JSStr;
use serde_json::Value as Json;

use super::blocks::{self, Code};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportKind {
    Variable,
    Function,
    Class,
    Enum,
    Type,
    Interface,
    Namespace,
    Unknown,
}

impl ExportKind {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Variable => "variable",
            Self::Function => "function",
            Self::Class => "class",
            Self::Enum => "enum",
            Self::Type => "type",
            Self::Interface => "interface",
            Self::Namespace => "namespace",
            Self::Unknown => "unknown",
        }
    }

    pub(crate) const fn is_type(self) -> bool {
        matches!(self, Self::Type | Self::Interface)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Member {
    pub(crate) name: String,
    pub(crate) pos: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct Export {
    pub(crate) name: String,
    pub(crate) local: Option<String>,
    pub(crate) kind: ExportKind,
    pub(crate) pos: u32,
    pub(crate) members: Vec<Member>,
    pub(crate) public: bool,
    pub(crate) fix: Vec<(u32, u32)>,
    pub(crate) list: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Binding {
    pub(crate) name: String,
    pub(crate) members: Option<BTreeSet<String>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Import {
    pub(crate) specifier: String,
    pub(crate) pos: u32,
    pub(crate) names: Vec<Binding>,
    pub(crate) all: bool,
    pub(crate) type_only: bool,
    pub(crate) namespace: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ImportGlob {
    pub(crate) folder: Option<String>,
    pub(crate) patterns: Vec<String>,
    pub(crate) filter: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) enum ReExportKind {
    Named { imported: String, exported: String },
    Star,
    Namespace { exported: String },
}

#[derive(Debug, Clone)]
pub(crate) struct ReExport {
    pub(crate) specifier: String,
    pub(crate) at: u32,
    pub(crate) typed: bool,
    pub(crate) pos: u32,
    pub(crate) kind: ReExportKind,
}

#[derive(Debug, Clone)]
pub(crate) struct Input {
    pub(crate) text: String,
    pub(crate) in_files: bool,
    pub(crate) role: Role,
    pub(crate) is_outside: bool,
    pub(crate) no_source: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Role {
    Pages,
    Setup,
    Other,
}

#[derive(Debug, Default)]
pub(crate) struct Module {
    pub(crate) broken: Option<String>,
    pub(crate) digest: u128,
    pub(crate) imports: Vec<Import>,
    pub(crate) globs: Vec<ImportGlob>,
    pub(crate) urls: Vec<(u32, String)>,
    pub(crate) named: Vec<(u32, String)>,
    pub(crate) exports: Vec<Export>,
    pub(crate) reexports: Vec<ReExport>,
    pub(crate) strings: Vec<String>,
    pub(crate) augmented: Vec<String>,
    pub(crate) commands: Vec<String>,
    pub(crate) inputs: Vec<Input>,
    pub(crate) folders: Vec<String>,
    pub(crate) patterns: Vec<String>,
    pub(crate) sources: Vec<Vec<String>>,
    pub(crate) local: HashMap<String, Usage>,
    pub(crate) lines: Vec<u32>,
}

impl Module {
    pub(crate) fn line_col(&self, pos: u32) -> (usize, usize) {
        let line = self.lines.partition_point(|start| *start <= pos);
        let start = line
            .checked_sub(1)
            .and_then(|i| self.lines.get(i))
            .copied()
            .unwrap_or(0);
        (line.max(1), (pos - start) as usize + 1)
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Usage {
    pub(crate) whole: bool,
    pub(crate) typed: bool,
    pub(crate) queried: bool,
    pub(crate) members: BTreeSet<String>,
}

pub(crate) const SCRIPT_EXTENSIONS: &[&str] = &[
    "js", "mjs", "cjs", "jsx", "ts", "tsx", "mts", "cts", "vue", "svelte", "astro", "mdx", "gjs",
    "gts",
];

pub(super) fn text(value: JSStr<'_>) -> String {
    value
        .as_str()
        .map_or_else(|| value.display().to_string(), str::to_owned)
}

fn export_name(name: &ModuleExportName<'_>) -> String {
    name.name().as_str().to_owned()
}

pub(super) fn source_type(path: &Path) -> SourceType {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext {
        "gjs" | "gts" => SourceType::ts(),
        _ => oxc_linter::loader::source_type(path).map_or_else(
            |_| SourceType::tsx(),
            |st| {
                if st.is_javascript() {
                    st.with_jsx(true)
                } else {
                    st
                }
            },
        ),
    }
}

fn with_types(path: &Path) -> SourceType {
    let kind = source_type(path);
    if kind.is_javascript() {
        kind.with_typescript(true)
    } else {
        kind
    }
}

fn program<'a>(allocator: &'a Allocator, path: &Path, source: &'a str) -> Program<'a> {
    let (kind, other) = (source_type(path), with_types(path));
    let ret = Parser::new(allocator, source, kind).parse();
    if kind != other && blocks::stops_early(&ret, source) {
        let again = Parser::new(allocator, source, other).parse();
        if !blocks::stops_early(&again, source) {
            return again.program;
        }
    }
    ret.program
}

fn template_start(source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let last_close = memchr::memmem::rfind(bytes, b"*/").unwrap_or(0);
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let rest = bytes.get(at..)?;
        let skip =
            |end: &[u8]| memchr::memmem::find(rest, end).map_or(1, |found| found + end.len());
        at += match byte {
            b'<' if rest.starts_with(b"<template") => return Some(at),
            b'/' if rest.starts_with(b"//") => skip(b"\n"),
            b'/' if rest.starts_with(b"/*") && at < last_close => skip(b"*/"),
            b'/' if starts_pattern(bytes, at) => pattern_length(rest),
            b'"' | b'\'' | b'`' => quoted_length(rest, *byte),
            _ => 1,
        };
    }
    None
}

fn ends_a_tag(before: &[u8], rest: &[u8]) -> bool {
    before.ends_with(b"<") || rest.starts_with(b"/>") && before.trim_ascii_end().ends_with(b"}")
}

pub(super) fn starts_pattern(bytes: &[u8], at: usize) -> bool {
    let Some((before, rest)) = bytes.split_at_checked(at) else {
        return false;
    };
    if ends_a_tag(before, rest) {
        return false;
    }
    let before = before.trim_ascii_end();
    before
        .last()
        .is_none_or(|byte| b"(,=:[!&|?{};+-*%~^<>".contains(byte))
        || [b"return".as_slice(), b"typeof", b"case"]
            .iter()
            .any(|word| before.ends_with(word))
}

pub(super) fn pattern_length(bytes: &[u8]) -> usize {
    let mut at = 1;
    let mut class = false;
    while let Some(byte) = bytes.get(at) {
        at += 1;
        match byte {
            b'\n' => return 1,
            b'\\' => at += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return at,
            _ => {}
        }
    }
    1
}

pub(super) fn quoted_length(bytes: &[u8], quote: u8) -> usize {
    let mut at = 1;
    while let Some(byte) = bytes.get(at) {
        at += match byte {
            b'\\' => 2,
            b'\n' if quote != b'`' => return at,
            byte if *byte == quote => return at + 1,
            _ => 1,
        };
    }
    1
}

fn without_templates(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = template_start(rest) {
        let (before, template) = rest.split_at(start);
        let end = template
            .find("</template>")
            .map_or(template.len(), |at| at + "</template>".len());
        let (template, after) = template.split_at(end);
        out.push_str(before);
        out.push_str("null");
        out.push_str(&blocks::blank(template.get(4..).unwrap_or(""), &[]));
        rest = after;
    }
    out.push_str(rest);
    out
}

fn code_of(path: &Path, source: &str) -> Code {
    blocks::code(path, source).unwrap_or_else(|| {
        let is_ember = path
            .extension()
            .is_some_and(|ext| ext == "gjs" || ext == "gts");
        Code {
            text: if is_ember {
                without_templates(source)
            } else {
                source.to_owned()
            },
            kinds: [source_type(path), with_types(path)],
            named: Vec::new(),
        }
    })
}

pub(crate) fn config_aliases(path: &Path, source: &str) -> Vec<(String, String)> {
    blocks::with_room(source, || aliases(path, source))
}

fn aliases(path: &Path, source: &str) -> Vec<(String, String)> {
    let allocator = Allocator::default();
    let source = shallow(path, source);
    let mut finder = AliasFinder::default();
    finder.visit_program(&program(&allocator, path, source));
    finder.found
}

#[derive(Default)]
struct AliasFinder {
    found: Vec<(String, String)>,
    texts: Texts,
}

fn mapped_module(pattern: &str, target: &str) -> Option<(String, String)> {
    let name = pattern.strip_prefix('^')?;
    let target = target.strip_prefix("<rootDir>/")?;
    if let Some(name) = name
        .strip_suffix("(/.*)$")
        .or_else(|| name.strip_suffix("/(.*)$"))
        .or_else(|| name.strip_suffix("/(.*)"))
    {
        let folder = target.strip_suffix("$1")?.trim_end_matches('/');
        return is_plain(name).then(|| (name.to_owned(), folder.to_owned()));
    }
    let name = name.strip_suffix('$')?;
    (is_plain(name) && !target.contains('$')).then(|| (format!("{name}$"), target.to_owned()))
}

fn is_plain(name: &str) -> bool {
    !name.is_empty() && !name.contains(['(', ')', '[', ']', '*', '+', '?', '|', '\\', '^', '$'])
}

impl AliasFinder {
    fn target(&self, expression: &Expression<'_>) -> Option<String> {
        named_path(expression, &self.texts)
    }

    fn read(&mut self, name: &str, value: &Expression<'_>) {
        let mapper = name == "moduleNameMapper";
        if !mapper && name != "alias" && name != "aliases" {
            return;
        }
        match value.get_inner_expression() {
            Expression::ObjectExpression(object) => {
                for (key, value) in properties(object) {
                    let targets: Vec<String> = match value.get_inner_expression() {
                        Expression::ArrayExpression(list) => list
                            .elements
                            .iter()
                            .filter_map(|item| self.target(item.as_expression()?))
                            .collect(),
                        value => self.target(value).into_iter().collect(),
                    };
                    self.found.extend(targets.into_iter().filter_map(|target| {
                        if mapper {
                            mapped_module(&key, &target)
                        } else {
                            Some((key.clone(), target))
                        }
                    }));
                }
            }
            Expression::ArrayExpression(items) => {
                for item in items.elements.iter().filter_map(|e| e.as_expression()) {
                    let Expression::ObjectExpression(object) = item.get_inner_expression() else {
                        continue;
                    };
                    let fields = properties(object);
                    let field = |name: &str| {
                        fields
                            .iter()
                            .find(|(key, _)| key == name)
                            .and_then(|(_, value)| self.target(value))
                    };
                    let alias = field("find").zip(field("replacement"));
                    self.found.extend(alias);
                }
            }
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for AliasFinder {
    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        if let (BindingPattern::BindingIdentifier(id), Some(value)) = (&it.id, &it.init) {
            self.read(id.name.as_str(), value);
            if let Some(text) = self.target(value) {
                drop(self.texts.insert(id.name.as_str().to_owned(), text));
            }
        }
        walk::walk_variable_declarator(self, it);
    }

    fn visit_call_expression(&mut self, it: &oxc_ast::ast::CallExpression<'a>) {
        if let Expression::StaticMemberExpression(member) = &it.callee
            && member.object.is_specific_id("Object")
            && member.property.name == "assign"
            && let [Argument::Identifier(target), values @ ..] = it.arguments.as_slice()
        {
            for value in values.iter().filter_map(Argument::as_expression) {
                self.read(target.name.as_str(), value);
            }
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_object_property(&mut self, it: &oxc_ast::ast::ObjectProperty<'a>) {
        if let Some(name) = it.key.static_name() {
            self.read(name.as_str().unwrap_or(""), &it.value);
        }
        walk::walk_object_property(self, it);
    }
}

fn properties<'e, 'a>(
    object: &'e oxc_ast::ast::ObjectExpression<'a>,
) -> Vec<(String, &'e Expression<'a>)> {
    object
        .properties
        .iter()
        .filter_map(|property| match property {
            ObjectPropertyKind::ObjectProperty(p) => {
                Some((p.key.static_name()?.as_str()?.to_owned(), &p.value))
            }
            _ => None,
        })
        .collect()
}

type Texts = HashMap<String, String>;

fn joins_paths(call: &oxc_ast::ast::CallExpression<'_>) -> bool {
    let name = match &call.callee {
        Expression::StaticMemberExpression(member) => {
            let names_module = match &member.object {
                Expression::Identifier(id) => id.name != "Promise",
                Expression::StaticMemberExpression(_) => true,
                Expression::CallExpression(call) => call.callee.is_specific_id("require"),
                _ => false,
            };
            if !names_module {
                return false;
            }
            member.property.name.as_str()
        }
        Expression::Identifier(id) => id.name.as_str(),
        _ => return false,
    };
    matches!(name, "join" | "resolve")
}

fn is_path_part(expression: &Expression<'_>) -> bool {
    match expression.get_inner_expression() {
        Expression::StringLiteral(_) | Expression::TemplateLiteral(_) => true,
        Expression::CallExpression(call) => joins_paths(call),
        _ => false,
    }
}

const PATH_LENGTH: usize = 4096;

fn is_config_folder(expression: &Expression<'_>) -> bool {
    match expression {
        Expression::Identifier(id) => id.name == "__dirname",
        Expression::StaticMemberExpression(member) => {
            matches!(member.object, Expression::ImportMeta(_)) && member.property.name == "dirname"
        }
        _ => false,
    }
}

fn below(folder: &Expression<'_>, rest: &str, texts: &Texts) -> Option<String> {
    if is_config_folder(folder) {
        return Some(rest.trim_start_matches('/').to_owned());
    }
    Some(format!("{}{rest}", named_path(folder, texts)?))
}

fn named_path(expression: &Expression<'_>, texts: &Texts) -> Option<String> {
    path_text(expression, texts).filter(|path| path.len() <= PATH_LENGTH)
}

fn path_text(expression: &Expression<'_>, texts: &Texts) -> Option<String> {
    let strings = |arguments: &[Argument<'_>]| {
        arguments
            .iter()
            .filter_map(Argument::as_expression)
            .filter_map(|argument| named_path(argument, texts))
            .collect::<Vec<_>>()
    };
    match expression.get_inner_expression() {
        Expression::Identifier(id) => texts.get(id.name.as_str()).cloned(),
        Expression::CallExpression(call) => {
            let mut parts = strings(&call.arguments);
            if joins_paths(call) && !parts.is_empty() {
                Some(parts.join("/"))
            } else {
                parts.pop()
            }
        }
        Expression::NewExpression(new) => strings(&new.arguments).pop(),
        Expression::TemplateLiteral(template) if !template.expressions.is_empty() => {
            let [first, rest] = template.quasis.as_slice() else {
                return None;
            };
            if !first.value.raw.is_empty() {
                return None;
            }
            let rest = rest.value.cooked.map(text)?;
            below(template.expressions.first()?, &rest, texts)
        }
        Expression::BinaryExpression(sum) if sum.operator == BinaryOperator::Addition => {
            below(&sum.left, &named_path(&sum.right, texts)?, texts)
        }
        other => literal_specifier(other).map(|(value, _)| value),
    }
}

fn line_starts(source: &str) -> Vec<u32> {
    let mut lines = vec![0];
    for (index, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            lines.push(u32::try_from(index + 1).unwrap_or(u32::MAX));
        }
    }
    lines
}

fn starts_at_module_scope(expression: &Expression<'_>) -> bool {
    match expression {
        Expression::CallExpression(call) => {
            call.callee.is_specific_id("require") || starts_at_module_scope(&call.callee)
        }
        Expression::StaticMemberExpression(member) => {
            member.object.is_specific_id("module")
                || member.object.is_specific_id("exports")
                || starts_at_module_scope(&member.object)
        }
        Expression::AssignmentExpression(assignment) => {
            assignment
                .left
                .as_member_expression()
                .is_some_and(|target| {
                    target.object().is_specific_id("module")
                        || target.object().is_specific_id("exports")
                        || starts_at_module_scope(target.object())
                })
                || starts_at_module_scope(&assignment.right)
        }
        _ => false,
    }
}

fn shallow<'s>(path: &Path, source: &'s str) -> &'s str {
    if nests_too_deep(path, source, source_type(path)) || has_too_long_a_chain(path, source) {
        ""
    } else {
        source
    }
}

fn nests_too_deep(path: &Path, source: &str, kind: SourceType) -> bool {
    let reason = crate::nesting::script_too_deep(source.as_bytes(), kind.is_jsx());
    is_told(path, reason.as_deref())
}

fn has_too_long_a_chain(path: &Path, source: &str) -> bool {
    is_told(path, blocks::chain_too_long(source).as_deref())
}

fn is_told(path: &Path, reason: Option<&str>) -> bool {
    if let Some(reason) = reason {
        crate::deadcode::too_deep(path, reason);
    }
    reason.is_some()
}

fn without_gaps(source: &str) -> String {
    let mut last = ' ';
    let is_kept = |letter: &char| std::mem::replace(&mut last, *letter) != ' ' || *letter != ' ';
    source.chars().filter(is_kept).collect()
}

fn refused(raw: &str, named: Vec<(u32, String)>) -> Module {
    Module {
        digest: crate::cache::content(raw.as_bytes()),
        broken: Some("it is nested too deeply".to_owned()),
        named,
        ..Module::default()
    }
}

pub(crate) fn is_module(path: &Path, raw: &str) -> bool {
    if path
        .extension()
        .is_none_or(|ext| ext != "js" && ext != "mjs")
    {
        return true;
    }
    blocks::with_room(raw, || holds_module_code(path, raw))
}

fn holds_module_code(path: &Path, raw: &str) -> bool {
    let allocator = Allocator::default();
    let raw = shallow(path, raw);
    let program = program(&allocator, path, raw);
    program.body.iter().any(|statement| match statement {
        Statement::VariableDeclaration(declaration) => declaration
            .declarations
            .iter()
            .filter_map(|declarator| declarator.init.as_ref())
            .any(starts_at_module_scope),
        Statement::ExpressionStatement(statement) => starts_at_module_scope(&statement.expression),
        statement => statement.is_module_declaration(),
    })
}

pub(crate) fn has_module_syntax(path: &Path, source: &str) -> bool {
    if blocks::code(path, source).is_some() {
        return true;
    }
    let allocator = Allocator::default();
    let program = program(&allocator, path, source);
    let mut statements = program.body.iter();
    statements.any(Statement::is_module_declaration)
}

fn environments(source: &str) -> Vec<String> {
    static NAMED: std::sync::LazyLock<Option<regex::Regex>> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"@(?:jest|vitest)-environment\s+([\w@./-]+)").ok()
    });
    if !source.contains("-environment ") {
        return Vec::new();
    }
    let named = NAMED.iter().flat_map(|named| named.captures_iter(source));
    named
        .filter_map(|found| found.get(1))
        .flat_map(|name| {
            let name = name.as_str();
            [name.to_owned(), format!("jest-environment-{name}")]
        })
        .collect()
}

pub(crate) fn parse(path: &Path, raw: &str, strings: bool) -> Module {
    blocks::with_room(raw, || module_of(path, raw, strings))
}

fn module_of(path: &Path, raw: &str, strings: bool) -> Module {
    let Code {
        text: source,
        kinds: [kind, other],
        named,
    } = code_of(path, raw);
    let is_script = source == raw;
    let source = source.as_str();
    let code = if is_script {
        Cow::Borrowed(source)
    } else {
        Cow::Owned(without_gaps(source))
    };
    let code = code.trim_ascii();
    let is_refused = if is_script {
        nests_too_deep(path, code, kind) || has_too_long_a_chain(path, code)
    } else {
        blocks::is_too_deep(code) || nests_too_deep(path, code, kind)
    };
    if is_refused {
        return refused(raw, named);
    }
    let (allocator, spare) = (Allocator::default(), Allocator::default());
    let mut ret = Parser::new(&allocator, source, kind).parse();
    let mut is_broken = blocks::stops_early(&ret, source);
    if is_broken && kind != other {
        if nests_too_deep(path, code, other) {
            return refused(raw, named);
        }
        let again = Parser::new(&spare, source, other).parse();
        if !blocks::stops_early(&again, source) {
            (ret, is_broken) = (again, false);
        }
    }
    let mut module = Module {
        digest: crate::cache::content(raw.as_bytes()),
        lines: line_starts(source),
        named,
        broken: is_broken
            .then(|| ret.diagnostics.last().map(ToString::to_string))
            .map(Option::unwrap_or_default),
        ..Module::default()
    };
    let program = &ret.program;
    let mut collector = Collector {
        uses: HashMap::new(),
        own_types: BTreeSet::new(),
        in_export: false,
        urls: Vec::new(),
        imports: Vec::new(),
        globs: Vec::new(),
        strings: Vec::new(),
        augmented: Vec::new(),
        commands: Vec::new(),
        elements: BTreeSet::new(),
        inputs: Vec::new(),
        folders: Vec::new(),
        joined: false,
        patterns: Vec::new(),
        sources: Vec::new(),
        reads: Reads::default(),
        place: Place::default(),
        keys: Vec::new(),
        collect_strings: strings,
    };
    collector.visit_program(program);
    for name in &collector.own_types {
        if let Some(usage) = collector.uses.get_mut(name) {
            usage.typed |= usage.queried;
        }
    }
    if !is_script {
        outside_scripts(program, raw, source, &mut collector.uses);
    }
    references(program, source, &mut module);
    declarations(program, source, &mut module, &collector.uses);
    module.imports.extend(collector.imports);
    module.globs = collector.globs;
    for import in module.imports.extract_if(.., |i| {
        i.specifier.starts_with('.') && i.specifier.contains('*')
    }) {
        module.globs.push(ImportGlob {
            patterns: vec![import.specifier],
            ..ImportGlob::default()
        });
    }
    module.urls = collector.urls;
    module.strings = collector.strings;
    module.augmented = collector.augmented;
    module.augmented.extend(environments(raw));
    for export in &mut module.exports {
        let name = export.local.as_ref();
        export.public |= name.is_some_and(|name| collector.elements.contains(name));
    }
    module.commands = collector.commands;
    module.inputs = collector.inputs;
    module.folders = collector.folders;
    if path
        .extension()
        .is_some_and(|ext| ext == "astro" || ext == "svelte" || ext == "mdx")
    {
        module.exports.clear();
    }
    module.patterns = collector.patterns;
    module.sources = collector.sources;
    module.local = collector
        .uses
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
    module
}

fn outside_scripts<'a>(
    program: &Program<'a>,
    raw: &str,
    source: &str,
    uses: &mut HashMap<&'a str, Usage>,
) {
    let part_of_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    for statement in &program.body {
        let Statement::ImportDeclaration(import) = statement else {
            continue;
        };
        for specifier in import.specifiers.iter().flatten() {
            let ImportDeclarationSpecifier::ImportNamespaceSpecifier(namespace) = specifier else {
                continue;
            };
            let name = namespace.local.name.as_str();
            let outside = raw.match_indices(name).any(|(at, _)| {
                let end = at + name.len();
                source.get(at..end) != Some(name)
                    && !raw
                        .get(..at)
                        .is_some_and(|before| before.ends_with(part_of_name))
                    && !raw
                        .get(end..)
                        .is_some_and(|after| after.starts_with(part_of_name))
            });
            if outside {
                uses.entry(name).or_default().whole = true;
            }
        }
    }
}

const TYPE_TAGS: &[&str] = &[
    "arg",
    "argument",
    "augments",
    "callback",
    "const",
    "constant",
    "enum",
    "exception",
    "extends",
    "implements",
    "member",
    "module",
    "namespace",
    "param",
    "prop",
    "property",
    "return",
    "returns",
    "satisfies",
    "template",
    "this",
    "throw",
    "throws",
    "type",
    "typedef",
    "var",
    "yield",
    "yields",
];

fn comment_imports(comment: &Comment, content: &str, leading: bool, out: &mut Vec<Import>) {
    let pos = comment.content_span().start;
    let mut push = |specifier: &str, names: Vec<Binding>, all: bool| {
        out.push(Import {
            specifier: specifier.to_owned(),
            pos,
            names,
            all,
            type_only: true,
            namespace: None,
        });
    };
    for (at, _) in content.match_indices('@') {
        let part = content.get(at + 1..).unwrap_or("");
        let end = part
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .unwrap_or(part.len());
        let (tag, rest) = part.split_at(end);
        let rest = rest.trim_start();
        match tag {
            "vitest-environment" | "jest-environment" if leading => {
                let name = rest
                    .split(|c: char| {
                        !c.is_ascii_alphanumeric() && !matches!(c, '@' | '_' | '.' | '/' | '-')
                    })
                    .next()
                    .unwrap_or("");
                let package = match (tag, name) {
                    ("jest-environment", "jsdom") => "jest-environment-jsdom",
                    (_, "edge-runtime") => "@edge-runtime/vm",
                    (_, "node" | "") => continue,
                    _ => name,
                };
                push(package, Vec::new(), false);
            }
            "import" if comment.is_block() && starts_line(content.get(..at).unwrap_or("")) => {
                if let Some((source, names)) = documented_import(rest) {
                    push(source, names.clone(), names.is_empty());
                }
            }
            _ => {}
        }
    }
    if comment.is_line() {
        return;
    }
    let mut from = 0;
    let mut braces = Braces::default();
    while let Some(at) = content.get(from..).and_then(|rest| rest.find("import(")) {
        let start = from + at;
        from = start + "import(".len();
        if !braces.typed(content, start) {
            continue;
        }
        let Some((inside, after)) = content.get(from..).and_then(|rest| rest.split_once(')'))
        else {
            break;
        };
        let Some(source) = first_string(inside) else {
            continue;
        };
        let name: String = after
            .strip_prefix('.')
            .unwrap_or("")
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
            .collect();
        let names = if name.is_empty() {
            Vec::new()
        } else {
            vec![Binding {
                name,
                members: None,
            }]
        };
        push(source, names.clone(), names.is_empty());
    }
}

fn documented_import(text: &str) -> Option<(&str, Vec<Binding>)> {
    let (clause, source) = text.split_at_checked(text.find(['"', '\'', '@'])?)?;
    let source = first_string(source)?;
    let clause = clause
        .split('\n')
        .enumerate()
        .map(|(at, line)| {
            let line = line.trim_start();
            if at == 0 {
                line
            } else {
                line.strip_prefix('*').unwrap_or(line)
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    if clause.trim().is_empty() {
        return Some((source, Vec::new()));
    }
    let clause = clause
        .trim_end()
        .strip_suffix("from")
        .filter(|rest| rest.ends_with(|c: char| c.is_whitespace() || c == '}'))?
        .trim();
    let (head, listed) = match clause.split_once('{') {
        Some((head, rest)) => (head, rest.strip_suffix('}')?),
        None if clause.is_empty() => return None,
        None => (clause, ""),
    };
    let words: Vec<&str> = head
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|word| !word.is_empty())
        .collect();
    let is_name = |word: &str| {
        word.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
    };
    let default = match words.as_slice() {
        ["*", "as", name] | [_, "*", "as", name] if is_name(name) => {
            return Some((source, Vec::new()));
        }
        [] | ["type"] => None,
        [name] | ["type", name] if is_name(name) => Some("default"),
        _ => return None,
    };
    let listed = listed.split(',').filter_map(|name| {
        let mut words = name.split_whitespace();
        match (words.next()?, words.next()) {
            ("type", Some(name)) if name != "as" => Some(name),
            (name, _) => Some(name),
        }
    });
    let names = default
        .into_iter()
        .chain(listed)
        .map(|name| Binding {
            name: name.to_owned(),
            members: None,
        })
        .collect();
    Some((source, names))
}

fn starts_line(before: &str) -> bool {
    before
        .rsplit('\n')
        .next()
        .is_some_and(|line| line.chars().all(|c| c.is_whitespace() || c == '*'))
}

fn first_string(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let (source, _) = text.get(1..)?.split_once(quote)?;
    (!source.is_empty() && !source.contains('\n')).then_some(source)
}

#[derive(Default)]
struct Braces {
    at: usize,
    open: Vec<bool>,
    typed_line: bool,
}

impl Braces {
    fn typed(&mut self, content: &str, until: usize) -> bool {
        let part = content.get(self.at..until).unwrap_or("");
        for (at, c) in part.char_indices() {
            match c {
                '\n' => self.typed_line = false,
                '@' => {
                    let rest = content.get(self.at + at + 1..).unwrap_or("");
                    let tag = rest.split(|c: char| !c.is_ascii_alphanumeric()).next();
                    self.typed_line |= tag.is_some_and(|tag| TYPE_TAGS.contains(&tag));
                }
                '{' => self
                    .open
                    .push(self.typed_line || self.open.last() == Some(&true)),
                '}' => _ = self.open.pop(),
                _ => {}
            }
        }
        self.at = until;
        self.open.last() == Some(&true)
    }
}

fn references(program: &Program<'_>, source: &str, module: &mut Module) {
    let first = program.body.first().map_or(u32::MAX, |s| s.span().start);
    for comment in &program.comments {
        let span = comment.content_span();
        let Some(content) = source.get(span.start as usize..span.end as usize) else {
            continue;
        };
        let content = content.trim();
        if let Some(rest) = content.strip_prefix("/ <reference") {
            for (attr, type_only) in [("types=", true), ("path=", false)] {
                if let Some(value) = quoted_after(rest, attr) {
                    let specifier = if type_only || value.starts_with('.') {
                        value.to_owned()
                    } else {
                        format!("./{value}")
                    };
                    module.imports.push(Import {
                        specifier,
                        pos: span.start,
                        names: Vec::new(),
                        all: false,
                        type_only: true,
                        namespace: None,
                    });
                }
            }
        }
        comment_imports(comment, content, span.end <= first, &mut module.imports);
        if let Some(at) = content.find("@jsxImportSource") {
            let value = content
                .get(at + "@jsxImportSource".len()..)
                .unwrap_or("")
                .split_whitespace()
                .next()
                .unwrap_or("");
            let value = value.trim_end_matches("*/");
            if !value.is_empty() {
                let specifier = if value.starts_with('.') {
                    format!("{value}/jsx-runtime")
                } else {
                    value.to_owned()
                };
                module.imports.push(Import {
                    specifier,
                    pos: span.start,
                    names: Vec::new(),
                    all: value.starts_with('.'),
                    type_only: false,
                    namespace: None,
                });
            }
        }
    }
}

fn quoted_after<'s>(text: &'s str, attr: &str) -> Option<&'s str> {
    let rest = text.get(text.find(attr)? + attr.len()..)?;
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let body = rest.get(1..)?;
    body.get(..body.find(quote)?)
}

fn has_public_tag(program: &Program<'_>, source: &str, start: u32) -> bool {
    let Some(comment) = program.comments.iter().rev().find(|c| c.span.end <= start) else {
        return false;
    };
    let between = source
        .get(comment.span.end as usize..start as usize)
        .unwrap_or("x");
    if !between.trim().is_empty() {
        return false;
    }
    let body = source
        .get(comment.span.start as usize..comment.span.end as usize)
        .unwrap_or("");
    ["@public", "@lintignore", "@knipignore"]
        .iter()
        .any(|tag| body.contains(tag))
}

fn binding_names<'a>(pattern: &'a BindingPattern<'a>) -> Vec<(String, u32)> {
    pattern
        .get_binding_identifiers()
        .into_iter()
        .map(|id| (id.name.as_str().to_owned(), id.span.start))
        .collect()
}

fn declaration_exports(
    declaration: &Declaration<'_>,
) -> Vec<(String, u32, ExportKind, Vec<Member>)> {
    match declaration {
        Declaration::VariableDeclaration(var) => var
            .declarations
            .iter()
            .flat_map(|d| binding_names(&d.id))
            .map(|(name, pos)| (name, pos, ExportKind::Variable, Vec::new()))
            .collect(),
        Declaration::FunctionDeclaration(f) => {
            f.id.iter()
                .map(|id| {
                    (
                        id.name.as_str().to_owned(),
                        id.span.start,
                        ExportKind::Function,
                        Vec::new(),
                    )
                })
                .collect()
        }
        Declaration::ClassDeclaration(c) => {
            c.id.iter()
                .map(|id| {
                    (
                        id.name.as_str().to_owned(),
                        id.span.start,
                        ExportKind::Class,
                        Vec::new(),
                    )
                })
                .collect()
        }
        Declaration::TSTypeAliasDeclaration(t) => {
            vec![(
                t.id.name.as_str().to_owned(),
                t.id.span.start,
                ExportKind::Type,
                Vec::new(),
            )]
        }
        Declaration::TSInterfaceDeclaration(t) => vec![(
            t.id.name.as_str().to_owned(),
            t.id.span.start,
            ExportKind::Interface,
            Vec::new(),
        )],
        Declaration::TSEnumDeclaration(e) => {
            let members = e
                .body
                .members
                .iter()
                .filter_map(|m| match &m.id {
                    TSEnumMemberName::Identifier(id) => Some(Member {
                        name: id.name.as_str().to_owned(),
                        pos: id.span.start,
                    }),
                    TSEnumMemberName::String(s) | TSEnumMemberName::ComputedString(s) => {
                        Some(Member {
                            name: text(s.value),
                            pos: s.span.start,
                        })
                    }
                    TSEnumMemberName::ComputedTemplateString(_) => None,
                })
                .collect();
            vec![(
                e.id.name.as_str().to_owned(),
                e.id.span.start,
                ExportKind::Enum,
                members,
            )]
        }
        Declaration::TSNamespaceDeclaration(n) => vec![(
            n.id.name.as_str().to_owned(),
            n.id.span.start,
            ExportKind::Namespace,
            Vec::new(),
        )],
        _ => Vec::new(),
    }
}

fn local_kinds(program: &Program<'_>) -> HashMap<String, (ExportKind, Vec<Member>)> {
    let mut kinds = HashMap::new();
    for statement in &program.body {
        let declaration = match statement {
            Statement::ExportDeclaration(e) => Some(&e.declaration),
            other => other.as_declaration(),
        };
        if let Some(declaration) = declaration {
            for (name, _, kind, members) in declaration_exports(declaration) {
                _ = kinds.entry(name).or_insert((kind, members));
            }
        }
    }
    kinds
}

fn import_locals(program: &Program<'_>) -> HashMap<String, (String, String, u32, bool)> {
    let mut locals = HashMap::new();
    for statement in &program.body {
        if let Statement::ImportDeclaration(import) = statement {
            let source = text(import.source.value);
            let type_only = import.import_kind == ImportOrExportKind::Type;
            for specifier in import.specifiers.iter().flatten() {
                let (local, imported) = match specifier {
                    ImportDeclarationSpecifier::ImportSpecifier(s) => {
                        (s.local.name.as_str().to_owned(), export_name(&s.imported))
                    }
                    ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => {
                        (s.local.name.as_str().to_owned(), "default".to_owned())
                    }
                    ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => {
                        (s.local.name.as_str().to_owned(), "*".to_owned())
                    }
                };
                drop(locals.insert(
                    local,
                    (
                        source.clone(),
                        imported,
                        import.source.span.start,
                        type_only,
                    ),
                ));
            }
        }
    }
    locals
}

fn binding_for(local: &str, imported: String, uses: &HashMap<&str, Usage>) -> Binding {
    let members = match uses.get(local) {
        Some(usage) if usage.whole || usage.typed => None,
        Some(usage) => Some(usage.members.clone()),
        None => Some(BTreeSet::new()),
    };
    Binding {
        name: imported,
        members,
    }
}

fn keyword_range(source: &str, start: u32) -> Option<(u32, u32)> {
    let rest = source.get(start as usize..)?.strip_prefix("export")?;
    let end = source.len() - rest.trim_ascii_start().len();
    Some((start, u32::try_from(end).ok()?))
}

#[expect(clippy::too_many_lines, reason = "one pass over the module items")]
fn declarations(
    program: &Program<'_>,
    source: &str,
    module: &mut Module,
    uses: &HashMap<&str, Usage>,
) {
    let kinds = local_kinds(program);
    let imported = import_locals(program);
    let mut seen = BTreeSet::new();
    let mut push = |module: &mut Module, export: Export| {
        if seen.insert(export.name.clone()) {
            module.exports.push(export);
        } else if let Some(known) = module
            .exports
            .iter_mut()
            .find(|e| e.name == export.name && e.list.is_none() && export.list.is_none())
        {
            known.fix.extend(export.fix);
        }
    };
    for statement in &program.body {
        match statement {
            Statement::ImportDeclaration(import) => {
                let mut entry = Import {
                    specifier: text(import.source.value),
                    pos: import.source.span.start,
                    names: Vec::new(),
                    all: false,
                    type_only: import.import_kind == ImportOrExportKind::Type,
                    namespace: None,
                };
                for specifier in import.specifiers.iter().flatten() {
                    match specifier {
                        ImportDeclarationSpecifier::ImportSpecifier(s) => entry.names.push(
                            binding_for(s.local.name.as_str(), export_name(&s.imported), uses),
                        ),
                        ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => {
                            entry.names.push(binding_for(
                                s.local.name.as_str(),
                                "default".to_owned(),
                                uses,
                            ));
                        }
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => {
                            entry.namespace = Some(s.local.name.as_str().to_owned());
                            match uses.get(s.local.name.as_str()) {
                                Some(usage) if !usage.whole => {
                                    for member in &usage.members {
                                        entry.names.push(Binding {
                                            name: member.clone(),
                                            members: None,
                                        });
                                    }
                                }
                                Some(_) => entry.all = true,
                                None => {}
                            }
                        }
                    }
                }
                module.imports.push(entry);
            }
            Statement::ExportDeclaration(export) => {
                let public = has_public_tag(program, source, export.span.start);
                let names = declaration_exports(&export.declaration);
                let keyword = keyword_range(source, export.span.start);
                let fix: Vec<_> = keyword.filter(|_| names.len() == 1).into_iter().collect();
                for (name, pos, kind, members) in names {
                    push(
                        module,
                        Export {
                            local: Some(name.clone()),
                            name,
                            kind,
                            pos,
                            members,
                            public,
                            fix: fix.clone(),
                            list: None,
                        },
                    );
                }
            }
            Statement::ExportNamedDeclaration(export) => {
                let public = has_public_tag(program, source, export.span.start);
                for specifier in &export.specifiers {
                    let local = export_name(&specifier.local);
                    let exported = export_name(&specifier.exported);
                    if let Some((from, name, pos, _)) = imported.get(&local) {
                        let kind = if name == "*" {
                            ReExportKind::Namespace { exported }
                        } else {
                            ReExportKind::Named {
                                imported: name.clone(),
                                exported,
                            }
                        };
                        module.reexports.push(ReExport {
                            specifier: from.clone(),
                            pos: *pos,
                            at: specifier.exported.span().start,
                            typed: specifier.export_kind == ImportOrExportKind::Type
                                || export.export_kind == ImportOrExportKind::Type,
                            kind,
                        });
                        continue;
                    }
                    let (kind, members) = kinds
                        .get(&local)
                        .cloned()
                        .unwrap_or((ExportKind::Unknown, Vec::new()));
                    let kind = if specifier.export_kind == ImportOrExportKind::Type
                        && kind == ExportKind::Unknown
                    {
                        ExportKind::Type
                    } else {
                        kind
                    };
                    push(
                        module,
                        Export {
                            name: exported,
                            local: Some(local),
                            kind,
                            pos: specifier.exported.span().start,
                            members,
                            public,
                            fix: vec![(specifier.span.start, specifier.span.end)],
                            list: Some((export.span.start, export.span.end)),
                        },
                    );
                }
            }
            Statement::ExportFromDeclaration(export) => {
                let from = text(export.source.value);
                for specifier in &export.specifiers {
                    module.reexports.push(ReExport {
                        specifier: from.clone(),
                        pos: export.source.span.start,
                        at: specifier.exported.span().start,
                        typed: specifier.export_kind == ImportOrExportKind::Type
                            || export.export_kind == ImportOrExportKind::Type,
                        kind: ReExportKind::Named {
                            imported: export_name(&specifier.local),
                            exported: export_name(&specifier.exported),
                        },
                    });
                }
            }
            Statement::ExportAllDeclaration(export) => {
                module.reexports.push(ReExport {
                    specifier: text(export.source.value),
                    pos: export.source.span.start,
                    at: export
                        .exported
                        .as_ref()
                        .map_or(export.source.span.start, |n| n.span().start),
                    typed: export.export_kind == ImportOrExportKind::Type,
                    kind: export.exported.as_ref().map_or(ReExportKind::Star, |name| {
                        ReExportKind::Namespace {
                            exported: export_name(name),
                        }
                    }),
                });
            }
            Statement::ExportDefaultDeclaration(export) => {
                let public = has_public_tag(program, source, export.span.start);
                let (kind, pos, local) = match &export.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(f) => (
                        ExportKind::Function,
                        f.id.as_ref().map_or(f.span.start, |id| id.span.start),
                        f.name().map(|n| n.as_str().to_owned()),
                    ),
                    ExportDefaultDeclarationKind::ClassDeclaration(c) => (
                        ExportKind::Class,
                        c.id.as_ref().map_or(c.span.start, |id| id.span.start),
                        c.id.as_ref().map(|id| id.name.as_str().to_owned()),
                    ),
                    ExportDefaultDeclarationKind::TSInterfaceDeclaration(i) => (
                        ExportKind::Interface,
                        i.id.span.start,
                        Some(i.id.name.as_str().to_owned()),
                    ),
                    other => {
                        let expression = other.to_expression();
                        let span = expression.span();
                        match expression.get_inner_expression() {
                            Expression::Identifier(id) => {
                                let name = id.name.as_str().to_owned();
                                if let Some((from, imported_name, pos, _)) = imported.get(&name) {
                                    module.reexports.push(ReExport {
                                        specifier: from.clone(),
                                        pos: *pos,
                                        at: span.start,
                                        typed: false,
                                        kind: if imported_name == "*" {
                                            ReExportKind::Namespace {
                                                exported: "default".to_owned(),
                                            }
                                        } else {
                                            ReExportKind::Named {
                                                imported: imported_name.clone(),
                                                exported: "default".to_owned(),
                                            }
                                        },
                                    });
                                    continue;
                                }
                                let kind = kinds.get(&name).map_or(ExportKind::Variable, |k| k.0);
                                (kind, span.start, Some(name))
                            }
                            _ => (ExportKind::Unknown, span.start, None),
                        }
                    }
                };
                let members = local
                    .as_ref()
                    .and_then(|l| kinds.get(l))
                    .map_or_default(|k| k.1.clone());
                push(
                    module,
                    Export {
                        name: "default".to_owned(),
                        local,
                        kind,
                        pos,
                        members,
                        public,
                        fix: Vec::new(),
                        list: None,
                    },
                );
            }
            Statement::TSExportAssignment(assign) => {
                if let Expression::Identifier(id) = assign.expression.get_inner_expression() {
                    let name = id.name.as_str().to_owned();
                    let (kind, members) = kinds
                        .get(&name)
                        .cloned()
                        .unwrap_or((ExportKind::Unknown, Vec::new()));
                    push(
                        module,
                        Export {
                            name: "default".to_owned(),
                            local: Some(name),
                            kind,
                            pos: id.span.start,
                            members,
                            public: true,
                            fix: Vec::new(),
                            list: None,
                        },
                    );
                }
            }
            Statement::TSImportEqualsDeclaration(decl) => {
                if let TSModuleReference::ExternalModuleReference(external) = &decl.module_reference
                {
                    module.imports.push(Import {
                        specifier: text(external.expression.value),
                        pos: external.expression.span.start,
                        names: Vec::new(),
                        all: true,
                        type_only: decl.import_kind == ImportOrExportKind::Type,
                        namespace: None,
                    });
                }
            }
            Statement::ExpressionStatement(stmt) => {
                for (name, pos) in commonjs_exports(&stmt.expression) {
                    push(
                        module,
                        Export {
                            local: None,
                            name,
                            kind: ExportKind::Unknown,
                            pos,
                            members: Vec::new(),
                            public: false,
                            fix: Vec::new(),
                            list: None,
                        },
                    );
                }
            }
            _ => {}
        }
    }
}

fn is_module_exports(expression: &Expression<'_>) -> bool {
    matches!(expression, Expression::StaticMemberExpression(m)
        if m.property.name == "exports" && m.object.is_specific_id("module"))
}

fn commonjs_exports(expression: &Expression<'_>) -> Vec<(String, u32)> {
    let Expression::AssignmentExpression(assign) = expression else {
        return Vec::new();
    };
    let Some(target) = assign.left.as_simple_assignment_target() else {
        return Vec::new();
    };
    let Some(member) = target.as_member_expression() else {
        return Vec::new();
    };
    if let oxc_ast::ast::MemberExpression::StaticMemberExpression(member) = member {
        if member.property.name == "exports" && member.object.is_specific_id("module") {
            if let Expression::ObjectExpression(object) = assign.right.get_inner_expression() {
                return object
                    .properties
                    .iter()
                    .filter_map(|p| match p {
                        ObjectPropertyKind::ObjectProperty(p) => p
                            .key
                            .static_name()
                            .and_then(|n| n.as_str().map(str::to_owned))
                            .map(|n| (n, p.key.span().start)),
                        _ => None,
                    })
                    .collect();
            }
            return Vec::new();
        }
        if member.object.is_specific_id("exports") || is_module_exports(&member.object) {
            return vec![(
                member.property.name.as_str().to_owned(),
                member.property.span.start,
            )];
        }
    }
    Vec::new()
}

fn has_a_type_of_its_own(variable: &VariableDeclarator<'_>) -> bool {
    let is_unique = variable.type_annotation.as_ref().is_some_and(|written| {
        matches!(&written.type_annotation, TSType::TSTypeOperatorType(operator)
            if operator.operator == TSTypeOperatorOperator::Unique)
    });
    let value = variable.init.as_ref().map(Expression::get_inner_expression);
    is_unique
        || match value {
            Some(Expression::ClassExpression(_)) => true,
            Some(Expression::CallExpression(call)) => {
                call.callee.is_specific_id("Symbol")
                    || call.callee.is_specific_member_access("Symbol", "for")
            }
            _ => false,
        }
}

#[derive(Debug)]
struct Collector<'a> {
    uses: HashMap<&'a str, Usage>,
    own_types: BTreeSet<&'a str>,
    in_export: bool,
    urls: Vec<(u32, String)>,
    imports: Vec<Import>,
    globs: Vec<ImportGlob>,
    strings: Vec<String>,
    augmented: Vec<String>,
    commands: Vec<String>,
    elements: BTreeSet<String>,
    inputs: Vec<Input>,
    folders: Vec<String>,
    joined: bool,
    patterns: Vec<String>,
    sources: Vec<Vec<String>>,
    reads: Reads,
    place: Place,
    keys: Vec<String>,
    collect_strings: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Source,
    NoSource,
    Key,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Reads {
    #[default]
    Unknown,
    ToWrite,
    ToCheck,
}

const NO_SOURCE_CALLS: &[&str] = &[
    "clean",
    "del",
    "deleteAsync",
    "deleteSync",
    "dest",
    "pipe",
    "rimraf",
    "watch",
];

const CHECK_TASKS: &[&str] = &[
    "clean",
    "csslint",
    "eslint",
    "jscs",
    "jshint",
    "stylelint",
    "tslint",
    "watch",
];

fn called_name<'e>(callee: &'e Expression<'_>) -> Option<&'e str> {
    match callee {
        Expression::Identifier(id) => Some(id.name.as_str()),
        Expression::StaticMemberExpression(member) => Some(member.property.name.as_str()),
        _ => None,
    }
}

fn names_check(name: &str) -> bool {
    name.contains("lint") || CHECK_TASKS.contains(&name)
}

fn is_check(callee: &Expression<'_>) -> bool {
    called_name(callee).is_some_and(names_check)
        || matches!(callee, Expression::StaticMemberExpression(member)
            if called_name(&member.object).is_some_and(names_check))
}

fn starts_at_mix(callee: &Expression<'_>) -> bool {
    let mut at = callee;
    while let Expression::StaticMemberExpression(member) = at {
        at = match &member.object {
            Expression::CallExpression(call) => &call.callee,
            object if object.is_specific_id("mix") => return true,
            object => object,
        };
    }
    false
}

fn literals(expression: &Expression<'_>) -> Vec<String> {
    match expression.get_inner_expression() {
        Expression::ArrayExpression(list) => list
            .elements
            .iter()
            .filter_map(|item| item.as_expression().and_then(literal_specifier))
            .map(|(value, _)| value)
            .collect(),
        other => literal_specifier(other)
            .map(|(value, _)| value)
            .into_iter()
            .collect(),
    }
}

const ENTRY_KEYS: &[&str] = &[
    "entry",
    "entries",
    "entryPoints",
    "input",
    "specPattern",
    "specs",
    "stories",
    "testMatch",
];

const ENTRY_MAPS: &[&str] = &["entry", "entries", "entryPoints", "input"];

const PAGE_KEYS: &[&str] = &["dirs", "pagesDir", "routesFolder"];

fn role(keys: &[String]) -> Role {
    let has = |names: &[&str]| keys.iter().any(|key| names.contains(&key.as_str()));
    if has(SETUP_KEYS) {
        Role::Setup
    } else if has(PAGE_KEYS) {
        Role::Pages
    } else {
        Role::Other
    }
}

const SETUP_KEYS: &[&str] = &["globalSetup", "setupFiles", "setupFilesAfterEnv"];

const TEST_RUNNERS: &[&str] = &["test", "benchmark", "typecheck"];

const FOREIGN_KEYS: &[&str] = &[
    "coverage",
    "exclude",
    "external",
    "ignore",
    "ignorePatterns",
    "ignores",
    "module",
    "optimizeDeps",
    "plugins",
    "rules",
];

const EXCLUDING_KEYS: &[&str] = &[
    "collectCoverageFrom",
    "coverage",
    "coveragePathIgnorePatterns",
    "coverageThreshold",
    "exclude",
    "excludeFiles",
    "excludedFiles",
    "forceCoverageMatch",
    "ignore",
    "ignoreFiles",
    "ignorePatterns",
    "ignores",
    "modulePathIgnorePatterns",
    "paths",
    "paths-ignore",
    "testPathIgnorePatterns",
    "transformIgnorePatterns",
    "watchPathIgnorePatterns",
];

pub(crate) fn leaves_out(key: &str) -> bool {
    EXCLUDING_KEYS.contains(&key)
}

fn is_outside_a_bundle(keys: &[String]) -> bool {
    keys.last().is_some_and(|key| key == "external")
}

fn names_entries(keys: &[String]) -> bool {
    let has = |list: &[&str], key: &String| list.contains(&key.as_str());
    if keys.iter().any(|key| has(FOREIGN_KEYS, key)) {
        return false;
    }
    match keys {
        [.., parent, last] => {
            has(ENTRY_KEYS, last)
                || has(ENTRY_MAPS, parent)
                || (last == "include" && has(TEST_RUNNERS, parent))
        }
        [last] => has(ENTRY_KEYS, last),
        [] => false,
    }
}

fn import_glob(call: &oxc_ast::ast::CallExpression<'_>) -> Option<ImportGlob> {
    let Expression::StaticMemberExpression(member) = &call.callee else {
        return None;
    };
    let argument = |index: usize| call.arguments.get(index).and_then(Argument::as_expression);
    let named = |expression: &Expression<'_>| literal_specifier(expression).map(|(name, _)| name);
    let first = argument(0)?;
    match member.property.name.as_str() {
        "glob" | "globEager" if matches!(member.object, Expression::ImportMeta(_)) => {
            let patterns = match first {
                Expression::ArrayExpression(list) => list
                    .elements
                    .iter()
                    .filter_map(|item| item.as_expression().and_then(named))
                    .collect(),
                pattern => vec![named(pattern)?],
            };
            Some(ImportGlob {
                patterns,
                ..ImportGlob::default()
            })
        }
        "context" if member.object.is_specific_id("require") => {
            let deep =
                !matches!(argument(1), Some(Expression::BooleanLiteral(deep)) if !deep.value);
            let filter = match argument(2) {
                Some(Expression::RegExpLiteral(filter)) => {
                    let case = if filter.regex.flags.contains(RegExpFlags::I) {
                        "(?i)"
                    } else {
                        ""
                    };
                    Some(format!("{case}{}", filter.regex.pattern.text))
                }
                _ => None,
            };
            Some(ImportGlob {
                folder: named(first)?.rsplit('!').next().map(str::to_owned),
                patterns: vec![if deep { "**/*" } else { "*" }.to_owned()],
                filter,
            })
        }
        _ => None,
    }
}

fn literal_specifier(expression: &Expression<'_>) -> Option<(String, u32)> {
    match expression {
        Expression::StringLiteral(s) => Some((text(s.value), s.span.start)),
        Expression::TemplateLiteral(t) if t.expressions.is_empty() => t
            .quasis
            .first()
            .and_then(|q| q.value.cooked.map(text))
            .map(|value| (value, t.span.start)),
        _ => None,
    }
}

fn bundled_names(module: &oxc_ast::ast::ArrayExpression<'_>) -> Option<BTreeSet<String>> {
    let [code, names] = module.elements.as_slice() else {
        return None;
    };
    let (Expression::FunctionExpression(function), Expression::ObjectExpression(names)) =
        (code.as_expression()?, names.as_expression()?)
    else {
        return None;
    };
    let expected = ["require", "module", "exports"];
    let params = &function.params.items;
    let is_module = params.len() == expected.len()
        && params.iter().zip(expected).all(|(param, name)| {
            param
                .pattern
                .get_identifier_name()
                .is_some_and(|param| param == name)
        });
    is_module.then(|| {
        properties(names)
            .into_iter()
            .filter(|(name, value)| match value {
                Expression::NumericLiteral(_) => true,
                Expression::StringLiteral(id) => id.value != name.as_str(),
                _ => false,
            })
            .map(|(name, _)| name)
            .collect()
    })
}

fn module_call(expression: &Expression<'_>) -> Option<(String, u32)> {
    let expression = match expression.get_inner_expression() {
        Expression::AwaitExpression(a) => a.argument.get_inner_expression(),
        other => other,
    };
    match expression {
        Expression::ImportExpression(import) => literal_specifier(&import.source),
        Expression::CallExpression(call) if call.callee.is_specific_id("require") => call
            .arguments
            .first()
            .and_then(Argument::as_expression)
            .and_then(literal_specifier),
        _ => None,
    }
}

impl<'a> Collector<'a> {
    fn usage(&mut self, name: &'a str) -> &mut Usage {
        self.uses.entry(name).or_default()
    }

    fn side_effect(&mut self, specifier: String, pos: u32, all: bool) {
        self.imports.push(Import {
            specifier,
            pos,
            names: Vec::new(),
            all,
            type_only: false,
            namespace: None,
        });
    }

    fn input(&mut self, value: &str) {
        if self.joined {
            return;
        }
        let entry = names_entries(&self.keys);
        if value.contains('*') && entry {
            self.patterns.push(value.to_owned());
        }
        if !self.keys.iter().any(|key| leaves_out(key)) {
            self.inputs.push(Input {
                text: value.to_owned(),
                in_files: self.keys.iter().any(|key| key == "files"),
                role: role(&self.keys),
                is_outside: is_outside_a_bundle(&self.keys),
                no_source: self.place == Place::Key
                    || self.place == Place::NoSource && !entry
                    || self.only_checks()
                    || self.keys.iter().any(|key| key == "dest"),
            });
        }
    }

    fn only_checks(&self) -> bool {
        self.keys.first().is_some_and(|key| names_check(key))
    }

    fn visit_call(&mut self, call: &oxc_ast::ast::CallExpression<'a>) {
        let before = self.place;
        self.visit_expression(&call.callee);
        if let Some(types) = &call.type_arguments {
            self.visit_ts_type_parameter_instantiation(types);
        }
        let name = called_name(&call.callee);
        let builds = starts_at_mix(&call.callee);
        for (index, argument) in call.arguments.iter().enumerate() {
            self.place = match name {
                Some("src") if self.reads != Reads::ToCheck => Place::Source,
                Some("src") => Place::NoSource,
                Some(name) if NO_SOURCE_CALLS.contains(&name) => Place::NoSource,
                _ if builds && index > 0 => Place::NoSource,
                _ => before,
            };
            self.visit_argument(argument);
        }
        self.place = before;
    }

    fn read_stream(&mut self, call: &oxc_ast::ast::CallExpression<'a>) {
        let argument = call.arguments.first().and_then(Argument::as_expression);
        match called_name(&call.callee) {
            Some("src") if self.reads != Reads::ToCheck => {
                self.sources.extend(argument.map(literals));
            }
            Some("pipe") if self.reads == Reads::Unknown => {
                let step = argument.and_then(|step| match step.get_inner_expression() {
                    Expression::CallExpression(step) => Some(&step.callee),
                    _ => None,
                });
                self.reads = match step {
                    Some(step) if called_name(step) == Some("dest") => Reads::ToWrite,
                    Some(step) if is_check(step) => Reads::ToCheck,
                    _ => Reads::Unknown,
                };
            }
            _ if starts_at_mix(&call.callee) => {
                self.sources.extend(argument.map(literals));
            }
            _ => {}
        }
    }

    fn task_sources(&mut self, object: &oxc_ast::ast::ObjectExpression<'a>) {
        let fields = properties(object);
        let folder = fields
            .iter()
            .find(|(key, _)| key == "cwd")
            .and_then(|(_, value)| named_path(value, &Texts::new()))
            .map(|folder| folder.trim_end_matches('/').to_owned());
        let has_source = fields.iter().any(|(key, _)| key == "src");
        let is_map = !has_source && self.keys.last().is_some_and(|key| key == "files");
        for (key, value) in fields {
            if is_map || key == "src" {
                let inside = |name: String| match (&folder, name.strip_prefix('!')) {
                    (Some(folder), Some(name)) => format!("!{folder}/{name}"),
                    (Some(folder), None) => format!("{folder}/{name}"),
                    (None, _) => name,
                };
                self.sources
                    .push(literals(value).into_iter().map(inside).collect());
            }
        }
    }

    fn plugin_keys(&mut self, it: &oxc_ast::ast::ObjectProperty<'a>) {
        if self.collect_strings
            && it.key.static_name().is_some_and(|name| name == "plugins")
            && let Expression::ObjectExpression(object) = it.value.get_inner_expression()
        {
            self.strings
                .extend(object.properties.iter().filter_map(|property| {
                    let ObjectPropertyKind::ObjectProperty(p) = property else {
                        return None;
                    };
                    p.key
                        .static_name()
                        .and_then(|name| name.as_str().map(str::to_owned))
                }));
        }
    }
}

impl<'a> Visit<'a> for Collector<'a> {
    fn visit_identifier_reference(&mut self, it: &oxc_ast::ast::IdentifierReference<'a>) {
        self.usage(it.name.as_str()).whole = true;
    }

    fn visit_static_member_expression(&mut self, it: &StaticMemberExpression<'a>) {
        if let Expression::Identifier(id) = &it.object {
            let property = it.property.name.as_str().to_owned();
            _ = self.usage(id.name.as_str()).members.insert(property);
        } else if matches!(
            it.object.get_inner_expression(),
            Expression::AwaitExpression(_)
        ) && let Some((specifier, pos)) = module_call(&it.object)
        {
            self.imports.push(Import {
                specifier,
                pos,
                names: vec![Binding {
                    name: it.property.name.as_str().to_owned(),
                    members: None,
                }],
                all: false,
                type_only: false,
                namespace: None,
            });
        } else {
            walk::walk_static_member_expression(self, it);
        }
    }

    fn visit_ts_qualified_name(&mut self, it: &TSQualifiedName<'a>) {
        if let TSTypeName::IdentifierReference(id) = &it.left {
            let property = it.right.name.as_str().to_owned();
            _ = self.usage(id.name.as_str()).members.insert(property);
        } else {
            walk::walk_ts_qualified_name(self, it);
        }
    }

    fn visit_ts_type_name(&mut self, it: &TSTypeName<'a>) {
        if let TSTypeName::IdentifierReference(id) = it {
            self.usage(id.name.as_str()).typed = true;
        } else {
            walk::walk_ts_type_name(self, it);
        }
    }

    fn visit_ts_type_query(&mut self, it: &TSTypeQuery<'a>) {
        if let TSTypeQueryExprName::IdentifierReference(id) = &it.expr_name {
            let in_export = self.in_export;
            let usage = self.usage(id.name.as_str());
            usage.whole = true;
            usage.queried = true;
            usage.typed |= in_export;
            if let Some(arguments) = &it.type_arguments {
                self.visit_ts_type_parameter_instantiation(arguments);
            }
        } else {
            walk::walk_ts_type_query(self, it);
        }
    }

    fn visit_jsx_member_expression(&mut self, it: &JSXMemberExpression<'a>) {
        if let JSXMemberExpressionObject::IdentifierReference(id) = &it.object {
            let property = it.property.name.as_str().to_owned();
            _ = self.usage(id.name.as_str()).members.insert(property);
        } else {
            walk::walk_jsx_member_expression(self, it);
        }
    }

    fn visit_export_declaration(&mut self, it: &oxc_ast::ast::ExportDeclaration<'a>) {
        self.in_export = true;
        walk::walk_export_declaration(self, it);
        self.in_export = false;
    }

    fn visit_export_named_declaration(&mut self, _it: &oxc_ast::ast::ExportNamedDeclaration<'a>) {}

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        if let BindingPattern::BindingIdentifier(id) = &it.id
            && has_a_type_of_its_own(it)
        {
            _ = self.own_types.insert(id.name.as_str());
        }
        if let (Some(init), BindingPattern::ObjectPattern(pattern)) = (&it.init, &it.id)
            && pattern.rest.is_none()
            && let Some((specifier, pos)) = module_call(init)
        {
            let names: Option<Vec<Binding>> = pattern
                .properties
                .iter()
                .map(|p| {
                    p.key
                        .static_name()
                        .and_then(|n| n.as_str().map(str::to_owned))
                        .map(|name| Binding {
                            name,
                            members: None,
                        })
                })
                .collect();
            if let Some(names) = names {
                self.imports.push(Import {
                    specifier,
                    pos,
                    names,
                    all: false,
                    type_only: false,
                    namespace: None,
                });
                self.visit_binding_pattern(&it.id);
                return;
            }
        }
        walk::walk_variable_declarator(self, it);
    }

    fn visit_class(&mut self, it: &oxc_ast::ast::Class<'a>) {
        if let Some(id) = &it.id
            && it.decorators.iter().any(|decorator| {
                matches!(&decorator.expression, Expression::CallExpression(call)
                    if call.callee.is_specific_id("customElement"))
            })
        {
            _ = self.elements.insert(id.name.as_str().to_owned());
        }
        walk::walk_class(self, it);
    }

    fn visit_ts_external_module_declaration(
        &mut self,
        it: &oxc_ast::ast::TSExternalModuleDeclaration<'a>,
    ) {
        self.augmented.push(text(it.id.value));
        walk::walk_ts_external_module_declaration(self, it);
    }

    fn visit_tagged_template_expression(
        &mut self,
        it: &oxc_ast::ast::TaggedTemplateExpression<'a>,
    ) {
        let tag = match &it.tag {
            Expression::CallExpression(call) => &call.callee,
            tag => tag,
        };
        if tag.is_specific_id("$") || tag.is_specific_id("$sync") {
            let parts = it.quasi.quasis.iter();
            let parts: Vec<String> = parts.filter_map(|q| q.value.cooked.map(text)).collect();
            self.commands.push(parts.join("$UNKNOWN"));
        }
        walk::walk_tagged_template_expression(self, it);
    }

    fn visit_import_expression(&mut self, it: &oxc_ast::ast::ImportExpression<'a>) {
        if let Some((specifier, pos)) = literal_specifier(&it.source) {
            self.side_effect(specifier, pos, true);
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_array_expression(&mut self, it: &oxc_ast::ast::ArrayExpression<'a>) {
        let before = self.imports.len();
        walk::walk_array_expression(self, it);
        if let Some(own) = bundled_names(it) {
            let imports = self.imports.split_off(before);
            let outside = |import: &Import| !own.contains(&import.specifier);
            self.imports.extend(imports.into_iter().filter(outside));
        }
    }

    fn visit_function(&mut self, it: &oxc_ast::ast::Function<'a>, flags: oxc_semantic::ScopeFlags) {
        let before = std::mem::take(&mut self.place);
        walk::walk_function(self, it, flags);
        self.place = before;
    }

    fn visit_arrow_function_expression(&mut self, it: &oxc_ast::ast::ArrowFunctionExpression<'a>) {
        let before = std::mem::take(&mut self.place);
        walk::walk_arrow_function_expression(self, it);
        self.place = before;
    }

    fn visit_call_expression(&mut self, it: &oxc_ast::ast::CallExpression<'a>) {
        self.globs.extend(import_glob(it));
        if let Expression::StaticMemberExpression(member) = &it.callee
            && member.object.is_specific_id("customElements")
            && member.property.name == "define"
            && let Some(Argument::Identifier(id)) = it.arguments.get(1)
        {
            _ = self.elements.insert(id.name.as_str().to_owned());
        }
        let reads = self.reads;
        if self.collect_strings {
            self.read_stream(it);
        }
        let first = it
            .arguments
            .first()
            .and_then(Argument::as_expression)
            .and_then(literal_specifier);
        if let Some((specifier, pos)) = first {
            if it.callee.is_specific_id("require") {
                self.side_effect(specifier, pos, true);
            } else if let Expression::StaticMemberExpression(member) = &it.callee {
                let object = &member.object;
                let property = member.property.name.as_str();
                let resolve = property == "resolve"
                    && (object.is_specific_id("require")
                        || matches!(object, Expression::ImportMeta(_)));
                let mock = matches!(property, "requireActual" | "importActual")
                    && (object.is_specific_id("vi") || object.is_specific_id("jest"));
                if resolve || mock {
                    self.side_effect(specifier, pos, true);
                }
            }
        }
        let path = (self.collect_strings && !self.joined && joins_paths(it))
            .then(|| {
                let parts = it.arguments.iter().filter_map(Argument::as_expression);
                let parts: Vec<String> = parts
                    .filter(|part| is_path_part(part))
                    .filter_map(|part| named_path(part, &Texts::new()))
                    .collect();
                (!parts.is_empty()).then(|| parts.join("/"))
            })
            .flatten();
        if let Some(path) = path {
            self.input(&path);
            self.visit_expression(&it.callee);
            for argument in &it.arguments {
                self.joined = argument.as_expression().is_some_and(is_path_part);
                self.visit_argument(argument);
                self.joined = false;
            }
        } else {
            self.visit_call(it);
        }
        self.reads = reads;
    }

    fn visit_object_expression(&mut self, it: &oxc_ast::ast::ObjectExpression<'a>) {
        if self.collect_strings && self.keys.last().is_some_and(|key| key == "stories") {
            let fields = properties(it);
            let field = |name: &str| {
                fields
                    .iter()
                    .find(|(key, _)| key == name)
                    .and_then(|(_, value)| named_path(value, &Texts::new()))
            };
            if let Some(folder) = field("directory") {
                let files = field("files")
                    .unwrap_or_else(|| "**/*.@(mdx|stories.@(js|jsx|mjs|ts|tsx))".to_owned());
                self.patterns
                    .push(format!("{}/{files}", folder.trim_end_matches('/')));
            }
        }
        if self.collect_strings && !self.only_checks() {
            self.task_sources(it);
        }
        walk::walk_object_expression(self, it);
    }

    fn visit_new_expression(&mut self, it: &oxc_ast::ast::NewExpression<'a>) {
        if it.callee.is_specific_id("URL")
            && let [file, base] = it.arguments.as_slice()
            && let Some((file, pos)) = file.as_expression().and_then(literal_specifier)
            && let Some(Expression::StaticMemberExpression(base)) = base.as_expression()
            && matches!(base.object, Expression::ImportMeta(_))
            && base.property.name == "url"
        {
            self.urls.push((pos, file));
        }
        walk::walk_new_expression(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &oxc_ast::ast::TSImportType<'a>) {
        let names = it
            .qualifier
            .as_ref()
            .map(|q| match q {
                oxc_ast::ast::TSImportTypeQualifier::Identifier(id) => id.name.as_str().to_owned(),
                oxc_ast::ast::TSImportTypeQualifier::QualifiedName(q) => {
                    let mut left = &q.left;
                    loop {
                        match left {
                            oxc_ast::ast::TSImportTypeQualifier::Identifier(id) => {
                                break id.name.as_str().to_owned();
                            }
                            oxc_ast::ast::TSImportTypeQualifier::QualifiedName(inner) => {
                                left = &inner.left;
                            }
                        }
                    }
                }
            })
            .map(|name| Binding {
                name,
                members: None,
            })
            .into_iter()
            .collect::<Vec<_>>();
        self.imports.push(Import {
            specifier: text(it.source.value),
            pos: it.source.span.start,
            all: names.is_empty(),
            names,
            type_only: true,
            namespace: None,
        });
        walk::walk_ts_import_type(self, it);
    }

    fn visit_object_property(&mut self, it: &oxc_ast::ast::ObjectProperty<'a>) {
        if !self.collect_strings {
            walk::walk_object_property(self, it);
            return;
        }
        let key = it
            .key
            .static_name()
            .and_then(|n| n.as_str().map(str::to_owned));
        self.keys.push(key.unwrap_or_default());
        self.plugin_keys(it);
        if self.keys.len() == 1
            && matches!(
                self.keys.first().map(String::as_str),
                Some("context" | "rootDir")
            )
        {
            self.folders.extend(named_path(&it.value, &Texts::new()));
        }
        let place = std::mem::replace(&mut self.place, Place::Key);
        self.visit_property_key(&it.key);
        self.place = place;
        self.visit_expression(&it.value);
        drop(self.keys.pop());
    }

    fn visit_string_literal(&mut self, it: &oxc_ast::ast::StringLiteral<'a>) {
        if self.collect_strings {
            let value = text(it.value);
            self.input(&value);
            self.strings.push(value);
        }
    }

    fn visit_binary_expression(&mut self, it: &oxc_ast::ast::BinaryExpression<'a>) {
        let path = (self.collect_strings && !self.joined && is_config_folder(&it.left))
            .then(|| named_path(&it.right, &Texts::new()))
            .flatten();
        if let Some(path) = path {
            self.input(path.trim_start_matches('/'));
            self.strings.push(path);
        } else {
            walk::walk_binary_expression(self, it);
        }
    }

    fn visit_template_literal(&mut self, it: &oxc_ast::ast::TemplateLiteral<'a>) {
        if self.collect_strings {
            for quasi in &it.quasis {
                if let Some(cooked) = quasi.value.cooked {
                    let value = text(cooked);
                    self.input(value.trim_start_matches('/'));
                    self.strings.push(value);
                }
            }
        }
        walk::walk_template_literal(self, it);
    }
}

fn named_value<'e, 'a>(
    declared: &'e VariableDeclarator<'a>,
) -> Option<(&'e str, &'e Expression<'a>)> {
    match (&declared.id, &declared.init) {
        (BindingPattern::BindingIdentifier(id), Some(init)) => Some((id.name.as_str(), init)),
        _ => None,
    }
}

pub(crate) fn config_object(path: &Path, source: &str) -> Option<Json> {
    blocks::with_room(source, || evaluated(path, source).0)
}

pub(crate) fn lines_left_unread(path: &Path, source: &str) -> Vec<usize> {
    let (_, missed, _) = blocks::with_room(source, || evaluated(path, source));
    let lines: BTreeSet<usize> = missed
        .into_iter()
        .filter_map(|at| source.get(..at as usize))
        .map(|before| before.matches('\n').count() + 1)
        .collect();
    lines.into_iter().collect()
}

pub(crate) fn config_object_and_lost(path: &Path, source: &str) -> (Option<Json>, Vec<String>) {
    let (value, _, lost) = blocks::with_room(source, || evaluated(path, source));
    (value, lost)
}

fn evaluated(path: &Path, source: &str) -> (Option<Json>, Vec<u32>, Vec<String>) {
    let missed = RefCell::default();
    let mut lost = Vec::new();
    let value = exported_object(path, source, &missed, &mut lost);
    (value, missed.into_inner(), lost)
}

fn only_declares(statement: &Statement<'_>) -> bool {
    statement.is_declaration()
        || statement.is_module_declaration()
        || matches!(statement, Statement::EmptyStatement(_))
}

fn first_name<'e>(expression: &'e Expression<'_>) -> Option<&'e str> {
    let mut node = expression.get_inner_expression();
    while let Some(member) = node.as_member_expression() {
        node = member.object().get_inner_expression();
    }
    match node {
        Expression::Identifier(id) => Some(id.name.as_str()),
        _ => None,
    }
}

fn may_change(statement: &Statement<'_>, constants: &HashMap<&str, &Expression<'_>>) -> bool {
    match statement {
        Statement::ExpressionStatement(stmt) => match &stmt.expression {
            Expression::CallExpression(call) => {
                call.callee.get_inner_expression().is_member_expression()
                    && first_name(&call.callee).is_some_and(|name| constants.contains_key(name))
            }
            Expression::AssignmentExpression(assign) => !assign
                .left
                .as_simple_assignment_target()
                .and_then(|target| target.as_member_expression())
                .is_some_and(|member| member.object().is_specific_id("module")),
            _ => false,
        },
        Statement::BlockStatement(_)
        | Statement::ForInStatement(_)
        | Statement::ForOfStatement(_)
        | Statement::ForStatement(_)
        | Statement::IfStatement(_)
        | Statement::SwitchStatement(_)
        | Statement::TryStatement(_)
        | Statement::WhileStatement(_) => true,
        _ => false,
    }
}

fn lost_settings<'e, 'a>(
    expression: &'e Expression<'a>,
    constants: &HashMap<&'e str, &'e Expression<'a>>,
) -> Vec<String> {
    let Expression::ObjectExpression(object) = expression.get_inner_expression() else {
        return Vec::new();
    };
    let is_lost = |value: &'e Expression<'a>| {
        let missed = RefCell::default();
        let scope = Scope {
            constants,
            left: &Cell::new(CONFIG_SIZE),
            missed: &missed,
            values: HashMap::new(),
        };
        drop(to_json(value, &scope, 1));
        !missed.borrow().is_empty()
    };
    let lost = object
        .properties
        .iter()
        .filter_map(|property| match property {
            ObjectPropertyKind::ObjectProperty(p) => {
                let name = p.key.static_name();
                let name = name.as_ref().and_then(|name| name.as_str());
                let Some(name) = name else {
                    return Some("a computed name".to_owned());
                };
                is_lost(&p.value).then(|| format!("`{name}`"))
            }
            ObjectPropertyKind::SpreadProperty(spread) => {
                is_lost(&spread.argument).then(|| "a spread".to_owned())
            }
            ObjectPropertyKind::MethodProperty(_) => None,
        });
    lost.collect()
}

fn exported_object(
    path: &Path,
    source: &str,
    missed: &RefCell<Vec<u32>>,
    lost: &mut Vec<String>,
) -> Option<Json> {
    let allocator = Allocator::default();
    let source = shallow(path, source);
    let program = program(&allocator, path, source);
    let mut constants: HashMap<&str, &Expression<'_>> = HashMap::new();
    let mut root: Option<&Expression<'_>> = None;
    let miss = |span: Span| missed.borrow_mut().push(span.start);
    for statement in &program.body {
        match statement {
            Statement::VariableDeclaration(var) => {
                constants.extend(var.declarations.iter().filter_map(named_value));
            }
            Statement::ExportDefaultDeclaration(export) => {
                if let Some(expression) = export.declaration.as_expression() {
                    root = Some(expression);
                }
            }
            Statement::ExpressionStatement(stmt) => {
                if let Expression::AssignmentExpression(assign) = &stmt.expression
                    && assign
                        .left
                        .as_simple_assignment_target()
                        .and_then(|t| t.as_member_expression())
                        .is_some_and(|m| {
                            matches!(m, oxc_ast::ast::MemberExpression::StaticMemberExpression(s)
                                if s.property.name == "exports" && s.object.is_specific_id("module"))
                        })
                {
                    root = Some(&assign.right);
                } else {
                    miss(stmt.span);
                }
            }
            other if !only_declares(other) => miss(other.span()),
            _ => {}
        }
    }
    let mut node = root?;
    let is_changed = program
        .body
        .iter()
        .any(|statement| may_change(statement, &constants));
    lost.extend(is_changed.then(|| "what a statement changes".to_owned()));
    for _ in 0..8 {
        let body = match node.get_inner_expression() {
            Expression::ArrowFunctionExpression(arrow) => match &arrow.body {
                body if body.is_expression() => None,
                body => body.as_function_body(),
            },
            Expression::FunctionExpression(function) => function.body.as_deref(),
            _ => None,
        };
        if let Some(body) = body {
            for statement in &body.statements {
                if let Statement::VariableDeclaration(var) = statement {
                    constants.extend(var.declarations.iter().filter_map(named_value));
                } else if !only_declares(statement)
                    && !matches!(statement, Statement::ReturnStatement(_))
                {
                    miss(statement.span());
                }
            }
            node = body
                .statements
                .iter()
                .rev()
                .find_map(|statement| match statement {
                    Statement::ReturnStatement(returned) => returned.argument.as_ref(),
                    Statement::ExpressionStatement(stmt) => match &stmt.expression {
                        Expression::CallExpression(call)
                            if matches!(&call.callee, Expression::StaticMemberExpression(member)
                                if member.property.name == "set") =>
                        {
                            Some(&stmt.expression)
                        }
                        _ => None,
                    },
                    _ => None,
                })?;
            continue;
        }
        match node.get_inner_expression() {
            Expression::CallExpression(call) => {
                if let Some(more) = call.arguments.get(1) {
                    miss(more.span());
                }
                node = call.arguments.first()?.as_expression()?;
            }
            Expression::Identifier(id) => node = constants.get(id.name.as_str())?,
            Expression::ArrowFunctionExpression(arrow) if arrow.body.is_expression() => {
                node = arrow.body.as_expression()?;
            }
            other => {
                let scope = Scope {
                    constants: &constants,
                    left: &Cell::new(CONFIG_SIZE),
                    missed,
                    values: HashMap::new(),
                };
                let known = missed.borrow().len();
                let value = to_json(other, &scope, 0);
                if missed.borrow().len() > known {
                    lost.extend(lost_settings(other, &constants));
                }
                return value;
            }
        }
    }
    None
}

const CONFIG_SIZE: usize = 100_000;

fn size(value: &Json) -> usize {
    match value {
        Json::Array(items) => 1 + items.iter().map(size).sum::<usize>(),
        Json::Object(map) => 1 + map.values().map(size).sum::<usize>(),
        _ => 1,
    }
}

struct Scope<'c, 'e, 'a> {
    constants: &'c HashMap<&'e str, &'e Expression<'a>>,
    left: &'c Cell<usize>,
    missed: &'c RefCell<Vec<u32>>,
    values: HashMap<&'e str, Option<Json>>,
}

fn list_to_json<'e, 'a>(
    array: &'e oxc_ast::ast::ArrayExpression<'a>,
    scope: &Scope<'_, 'e, 'a>,
    depth: u8,
) -> Json {
    let mut items = Vec::new();
    for element in &array.elements {
        if let ArrayExpressionElement::SpreadElement(spread) = element {
            match to_json(&spread.argument, scope, depth + 1) {
                Some(Json::Array(more)) => items.extend(more),
                Some(_) => scope.missed.borrow_mut().push(spread.span.start),
                None => {}
            }
        } else if let Some(element) = element.as_expression() {
            items.extend(to_json(element, scope, depth + 1));
        }
    }
    Json::Array(items)
}

fn to_json<'e, 'a>(
    expression: &'e Expression<'a>,
    scope: &Scope<'_, 'e, 'a>,
    depth: u8,
) -> Option<Json> {
    let known = scope.missed.borrow().len();
    let value = read_json(expression, scope, depth);
    if value.is_none()
        && scope.missed.borrow().len() == known
        && !expression.is_specific_id("undefined")
    {
        scope.missed.borrow_mut().push(expression.span().start);
    }
    value
}

fn read_json<'e, 'a>(
    expression: &'e Expression<'a>,
    scope: &Scope<'_, 'e, 'a>,
    depth: u8,
) -> Option<Json> {
    if depth > 32 {
        return None;
    }
    let miss = |span: Span| scope.missed.borrow_mut().push(span.start);
    let spend = |amount: usize| {
        scope.left.set(scope.left.get().checked_sub(amount)?);
        Some(())
    };
    spend(1)?;
    match expression.get_inner_expression() {
        Expression::StringLiteral(s) => Some(Json::String(text(s.value))),
        Expression::TemplateLiteral(t) if t.expressions.is_empty() => t
            .quasis
            .first()
            .and_then(|q| q.value.cooked.map(text))
            .map(Json::String),
        Expression::TemplateLiteral(_) | Expression::BinaryExpression(_) => {
            named_path(expression, &Texts::new()).map(Json::String)
        }
        Expression::BooleanLiteral(b) => Some(Json::Bool(b.value)),
        Expression::NumericLiteral(n) => serde_json::Number::from_f64(n.value).map(Json::Number),
        Expression::NullLiteral(_) => Some(Json::Null),
        Expression::RegExpLiteral(r) => Some(Json::String(format!("/{}/", r.regex.pattern.text))),
        Expression::Identifier(id) => {
            if let Some(value) = scope.values.get(id.name.as_str()) {
                spend(value.as_ref().map_or(0, size))?;
                value.clone()
            } else {
                let value = scope.constants.get(id.name.as_str())?;
                let outer = Scope {
                    constants: scope.constants,
                    left: scope.left,
                    missed: scope.missed,
                    values: HashMap::new(),
                };
                to_json(value, &outer, depth + 1)
            }
        }
        Expression::CallExpression(call) if joins_paths(call) => {
            named_path(expression, &Texts::new()).map(Json::String)
        }
        Expression::CallExpression(call) => {
            let Expression::Identifier(id) = call.callee.get_inner_expression() else {
                return None;
            };
            let Expression::ArrowFunctionExpression(arrow) = scope
                .constants
                .get(id.name.as_str())?
                .get_inner_expression()
            else {
                return None;
            };
            let mut inner = Scope {
                constants: scope.constants,
                left: scope.left,
                missed: scope.missed,
                values: HashMap::new(),
            };
            for (at, param) in arrow.params.items.iter().enumerate() {
                if let BindingPattern::BindingIdentifier(id) = &param.pattern {
                    let given = call.arguments.get(at).and_then(|a| a.as_expression());
                    let value = match (given, param.initializer.as_deref()) {
                        (Some(given), _) => to_json(given, scope, depth + 1),
                        (None, Some(default)) => to_json(default, &inner, depth + 1),
                        (None, None) => None,
                    };
                    drop(inner.values.insert(id.name.as_str(), value));
                }
            }
            to_json(arrow.body.as_expression()?, &inner, depth + 1)
        }
        Expression::ArrayExpression(array) => Some(list_to_json(array, scope, depth)),
        Expression::ObjectExpression(object) => {
            let mut map = serde_json::Map::new();
            for property in &object.properties {
                match property {
                    ObjectPropertyKind::ObjectProperty(p) => {
                        let key = match &p.key {
                            PropertyKey::StaticIdentifier(id) => Some(id.name.as_str().to_owned()),
                            other => other
                                .static_name()
                                .and_then(|n| n.as_str().map(str::to_owned)),
                        };
                        if key.is_none() {
                            miss(p.span);
                        }
                        if let (Some(key), Some(value)) = (key, to_json(&p.value, scope, depth + 1))
                        {
                            drop(map.insert(key, value));
                        }
                    }
                    ObjectPropertyKind::SpreadProperty(spread) => {
                        match to_json(&spread.argument, scope, depth + 1) {
                            Some(Json::Object(inner)) => map.extend(inner),
                            Some(_) => miss(spread.span),
                            None => {}
                        }
                    }
                    ObjectPropertyKind::MethodProperty(method) => miss(method.span),
                }
            }
            Some(Json::Object(map))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(source: &str) -> Module {
        parse(Path::new("x.ts"), source, false)
    }

    #[test]
    fn exports_and_imports() {
        let m = module(
            "import { a, E } from './a';\nimport * as ns from './ns';\nexport const x = a(E.One, ns.two);\nexport type T = 1;\nexport enum K { A, B }\nexport { y as z } from './y';\nexport * from './star';\n",
        );
        let names: Vec<_> = m.exports.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["x", "T", "K"], "exports");
        let first = m.imports.first().map_or_default(|i| i.names.clone());
        assert_eq!(first.len(), 2, "two bindings");
        let e = first
            .iter()
            .find(|b| b.name == "E")
            .and_then(|b| b.members.clone());
        assert_eq!(
            e,
            Some(BTreeSet::from(["One".to_owned()])),
            "enum member use"
        );
        let ns: Vec<_> = m
            .imports
            .get(1)
            .map_or_default(|i| i.names.iter().map(|b| b.name.clone()).collect());
        assert_eq!(ns, ["two"], "namespace member");
        assert_eq!(m.reexports.len(), 2, "reexports");
    }

    #[test]
    fn config_objects() {
        let json = config_object(
            Path::new("knip.ts"),
            "import type { KnipConfig } from 'knip';\nconst config: KnipConfig = { entry: ['a.ts'], ignore: [`b/**`] };\nexport default config;\n",
        );
        assert_eq!(
            json,
            Some(serde_json::json!({"entry": ["a.ts"], "ignore": ["b/**"]})),
            "static config"
        );
    }
}
