use std::cell::{Cell, LazyCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::LazyLock;

use oxc_allocator::Allocator;
use oxc_ast::ast::{Argument, AssignmentTarget, CallExpression, Declaration, Expression};
use oxc_ast::ast::{ArrowFunctionBody, FormalParameters, FunctionBody, Statement};
use oxc_ast::ast::{ObjectExpression, ObjectProperty, ObjectPropertyKind, VariableDeclarator};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_semantic::ScopeFlags;
use regex::Regex;

use super::parse::{source_type, text};

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one fact about how the names were written"
)]
pub(super) struct Group {
    pub(super) names: Vec<String>,
    pub(super) folder: Option<String>,
    pub(super) is_entry: bool,
    pub(super) is_exported: bool,
    pub(super) is_only_exported: bool,
    pub(super) is_in_call: bool,
    pub(super) is_globbed: bool,
    pub(super) is_guess: bool,
}

#[derive(Debug, Default)]
struct Groups {
    list: Vec<Group>,
    seen: HashSet<Group>,
    uses: HashSet<(String, Place)>,
}

impl Groups {
    fn add(&mut self, group: Group) {
        if self.seen.insert(group.clone()) {
            self.list.push(group);
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one place the walk can be in"
)]
struct Place {
    folder: Option<String>,
    is_left_out: bool,
    is_entry: bool,
    is_exported: bool,
    is_only_exported: bool,
    is_in_call: bool,
    is_piped: bool,
    keeps_patterns: bool,
    keeps_guesses: bool,
    names_outputs: bool,
}

#[derive(Debug, Default)]
struct Value {
    text: Option<String>,
    alias: Option<String>,
    groups: Groups,
    entries: Groups,
}

type Values = HashMap<String, Rc<RefCell<Value>>>;

#[derive(Debug, Default)]
pub(super) struct Named {
    pub(super) folders: Vec<String>,
    pub(super) runs_tasks: bool,
    pub(super) imports: Vec<String>,
    pub(super) texts: HashSet<String>,
    exports: HashSet<String>,
    pub(super) source: String,
    groups: Groups,
    values: Values,
    next: Values,
    looked_up: RefCell<HashSet<String>>,
    packages: HashMap<String, String>,
    helpers: HashMap<String, String>,
    defined: HashMap<String, usize>,
    tasks: Option<String>,
    package: serde_json::Value,
    place: Place,
    uses: Uses,
    steps: Cell<usize>,
}

const LEFT_OUT: &[&str] = &[
    "banner",
    "clean",
    "coverage",
    "del",
    "dest",
    "exclude",
    "excluded",
    "excludes",
    "external",
    "footer",
    "gulpFilter",
    "ignore",
    "ignored",
    "ignores",
    "minimatch",
    "outfile",
    "output",
    "rimraf",
    "rimrafSync",
    "watch",
];

const HOLDS_NO_FILE: &[&str] = &["banner", "define", "external", "footer"];

const CHECKS: &[&str] = &[
    "csslint",
    "documentation",
    "eslint",
    "jasmine",
    "jscs",
    "jsdoc",
    "jshint",
    "karma",
    "lint",
    "lintFiles",
    "prettier",
    "standard",
    "stylelint",
    "tslint",
    "typedoc",
    "xo",
];

const NAMES_NOTHING: &[&str] = &["error", "filter", "info", "log", "match", "rename", "warn"];

const REMOVES: &[&str] = &[
    "clean",
    "del",
    "gulp-clean",
    "gulp-rimraf",
    "rimraf",
    "vinyl-paths",
    "vinylPaths",
];

const HARMLESS: &[&str] = &[
    "cached", "changed", "count", "debug", "dest", "newer", "plumber", "size", "src",
];

const JOINS: &[&str] = &["join", "resolve"];

const GIVES_PATH: &[&str] = &["dirname", "fileURLToPath", "join", "resolve"];

const FOLDERS: &[&str] = &["context", "root"];

const WORKS_IN: &[&str] = &["absWorkingDir", "cwd"];

const ENTRIES: &[&str] = &["entries", "entry", "entryPoints", "input"];

const ADDS_ENTRY: &[&str] = &["addEntry", "addStyleEntry"];

const LONGEST_PATH: usize = 4096;

const MOST_STEPS: usize = 2_000_000;

const STEPS_FOR_A_COPY: usize = 4;

const TASKS: &str = "<%";

const GIVEN: char = '\0';

const KEYS_OF_A_TARGET: &[&str] = &["cwd", "dest", "files", "options", "src"];

const RUNS: &[&str] = &["configFile", "helpers", "specs"];

const READS_A_FILE: &[&str] = &["readFile", "readFileSync"];

const GLOBS: &[&str] = &["glob", "globSync", "globby", "globbySync"];

const NAMES_OF_GLOB: &[&str] = &["fastGlob", "fg", "glob", "globby"];

static TEMPLATE: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "the pattern is a literal")]
    Regex::new(r"<%[=-]?\s*([^%]*?)\s*%>").expect("the pattern is valid")
});

const SOURCES: &[&str] = &["files", "src"];

const MOST_ALIASES: usize = 8;

const MOST_LEVELS: usize = 4;

const MOST_PASSES: usize = 6;

pub(super) fn read(path: &Path, source: String) -> Named {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, &source, source_type(path)).parse();
    let mut uses = Uses::default();
    let runs_tasks = source.contains("gulp") || source.contains("grunt");
    if !runs_tasks {
        uses.visit_program(&parsed.program);
    }
    let mut constants = Constants(Named {
        uses,
        runs_tasks,
        package: package_beside(path, &source),
        place: start(),
        ..Named::default()
    });
    for _ in 0..MOST_PASSES {
        constants.0.imports.clear();
        constants.0.texts.clear();
        constants.0.defined.clear();
        constants.visit_program(&parsed.program);
        let Named {
            helpers, defined, ..
        } = &mut constants.0;
        helpers.retain(|name, _| defined.get(name) == Some(&1));
        let next = std::mem::take(&mut constants.0.next);
        let is_same = same(&next, &constants.0.values);
        constants.0.values = next;
        if is_same {
            break;
        }
    }
    let mut named = constants.0;
    let Named { texts, imports, .. } = &mut named;
    texts.retain(|text| imports.iter().filter(|import| *import == text).count() == 1);
    named.folders.clear();
    named.visit_program(&parsed.program);
    named.add_forgotten();
    named.source = source;
    named
}

#[derive(Debug, Default)]
struct Uses {
    elsewhere: HashSet<String>,
    as_text: HashSet<String>,
    is_text: bool,
    is_file: bool,
}

impl Uses {
    fn only_as_text(&self, name: &str) -> bool {
        self.as_text.contains(name) && !self.elsewhere.contains(name)
    }
}

impl<'a> Visit<'a> for Uses {
    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        let (was_text, was_file) = (self.is_text, self.is_file);
        let key = key_of(it);
        let key = key.as_str();
        self.is_file |= ENTRIES.contains(&key) || SOURCES.contains(&key) || key == "alias";
        self.is_text = !self.is_file && (was_text || HOLDS_NO_FILE.contains(&key));
        walk::walk_object_property(self, it);
        (self.is_text, self.is_file) = (was_text, was_file);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        let was_text = self.is_text;
        self.is_text &= gives_text(it);
        walk::walk_call_expression(self, it);
        self.is_text = was_text;
    }

    fn visit_import_expression(&mut self, it: &oxc_ast::ast::ImportExpression<'a>) {
        let was_text = std::mem::take(&mut self.is_text);
        walk::walk_import_expression(self, it);
        self.is_text = was_text;
    }

    fn visit_identifier_reference(&mut self, it: &oxc_ast::ast::IdentifierReference<'a>) {
        let uses = if self.is_text {
            &mut self.as_text
        } else {
            &mut self.elsewhere
        };
        _ = uses.insert(it.name.to_string());
    }
}

fn gives_text(call: &CallExpression<'_>) -> bool {
    let callee = dotted(&call.callee).unwrap_or_default();
    callee.starts_with("Object.")
        || matches!(callee.as_str(), "JSON.stringify" | "Number" | "String")
        || matches!(
            callee_name(&call.callee),
            Some("join" | "replace" | "toString" | "trim")
        )
}

fn package_beside(path: &Path, source: &str) -> serde_json::Value {
    source
        .contains("<%")
        .then(|| crate::skipped::text(&path.with_file_name("package.json")))
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn collecting() -> Place {
    Place {
        keeps_guesses: true,
        ..start()
    }
}

fn start() -> Place {
    Place {
        keeps_patterns: true,
        ..Place::default()
    }
}

fn same(left: &Values, right: &Values) -> bool {
    left.len() == right.len()
        && left.iter().all(|(name, value)| {
            right.get(name).is_some_and(|other| {
                let (value, other) = (value.borrow(), other.borrow());
                value.text == other.text
                    && value.groups.list == other.groups.list
                    && value.entries.list == other.entries.list
            })
        })
}

struct Constants(Named);

impl Constants {
    fn define(&mut self, name: &str) {
        *self.0.defined.entry(name.to_owned()).or_default() += 1;
    }

    fn helper(&mut self, name: &str, params: &FormalParameters<'_>, body: &Expression<'_>) {
        let rest = params.rest.as_ref().map(|rest| &rest.rest.argument);
        let names = params.items.iter().map(|param| &param.pattern).chain(rest);
        if !self.0.may_copy(self.0.values.len()) {
            return;
        }
        let before = self.0.values.clone();
        for (at, name) in names.enumerate() {
            if let Some(name) = name.get_identifier_name() {
                let more = if at < params.items.len() { "" } else { "+" };
                let value = Value {
                    text: Some(format!("{GIVEN}{more}{at}{GIVEN}")),
                    ..Value::default()
                };
                let value = Rc::new(RefCell::new(value));
                drop(self.0.values.insert(name.to_string(), value));
            }
        }
        let path = self.0.static_path(body);
        self.0.values = before;
        if let Some(path) = path.filter(|path| path.contains(GIVEN)) {
            drop(self.0.helpers.insert(name.to_owned(), path));
        }
    }
}

fn returned<'b, 'a>(body: &'b FunctionBody<'a>) -> Option<&'b Expression<'a>> {
    match body.statements.as_slice() {
        [Statement::ReturnStatement(back)] => back.argument.as_ref(),
        _ => None,
    }
}

impl<'a> Visit<'a> for Constants {
    fn visit_function(&mut self, it: &oxc_ast::ast::Function<'a>, flags: ScopeFlags) {
        if let Some(name) = &it.id {
            self.define(&name.name);
        }
        if let Some(name) = &it.id
            && let Some(body) = it.body.as_deref().and_then(returned)
        {
            self.helper(&name.name, &it.params, body);
        }
        walk::walk_function(self, it, flags);
    }

    fn visit_import_declaration(&mut self, it: &oxc_ast::ast::ImportDeclaration<'a>) {
        let package = text(it.source.value);
        let names = it.specifiers.iter().flatten();
        let holds_no_file = package.starts_with('.')
            && names.clone().next().is_some()
            && names
                .clone()
                .all(|name| self.0.uses.only_as_text(&name.name()));
        if holds_no_file {
            _ = self.0.texts.insert(package.clone());
        }
        self.0.imports.push(package.clone());
        for name in names.clone() {
            self.define(&name.name());
        }
        self.0
            .packages
            .extend(names.map(|name| (name.name().to_string(), package.clone())));
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        for name in it.id.get_binding_identifiers() {
            self.define(&name.name);
        }
        if let Some(name) = it.id.get_identifier_name()
            && let Some((params, body)) = it.init.as_ref().and_then(function)
        {
            self.helper(&name, params, body);
        }
        if let Some((name, value)) = constant(it) {
            self.0.remember(name, value, 0);
        } else if let Some(name) = it.id.get_identifier_name()
            && let Some(Expression::CallExpression(call)) = &it.init
            && call.callee.is_specific_id("require")
            && let Some(package) = call.arguments.first().and_then(Argument::as_expression)
            && let Some(package) = self.0.static_path(package)
        {
            drop(self.0.packages.insert(name.to_string(), package));
        } else if it.init.is_none()
            && let Some(name) = it.id.get_identifier_name()
        {
            _ = self.0.next.entry(name.to_string()).or_default();
        }
        walk::walk_variable_declarator(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &oxc_ast::ast::ExportFromDeclaration<'a>) {
        self.0.imports.push(text(it.source.value));
    }

    fn visit_export_all_declaration(&mut self, it: &oxc_ast::ast::ExportAllDeclaration<'a>) {
        self.0.imports.push(text(it.source.value));
    }

    fn visit_ts_external_module_reference(
        &mut self,
        it: &oxc_ast::ast::TSExternalModuleReference<'a>,
    ) {
        self.0.imports.push(text(it.expression.value));
    }

    fn visit_import_expression(&mut self, it: &oxc_ast::ast::ImportExpression<'a>) {
        self.0.imports.extend(self.0.static_path(&it.source));
        walk::walk_import_expression(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if it.callee.is_specific_id("require") || is_require_resolve(it) {
            let package = it.arguments.first().and_then(Argument::as_expression);
            let package = package.and_then(|package| self.0.static_path(package));
            self.0.imports.extend(package);
        }
        if sets_tasks(it)
            && let Some(tasks) = it.arguments.first().and_then(Argument::as_expression)
        {
            if let Some(name) = dotted(tasks) {
                self.0.tasks = Some(name);
            } else {
                self.0.tasks = Some(TASKS.to_owned());
                self.0.remember(TASKS, tasks, 0);
            }
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_assignment_expression(&mut self, it: &oxc_ast::ast::AssignmentExpression<'a>) {
        if let Some(name) = it.left.get_identifier_name() {
            self.define(name);
        }
        if let Some(name) = self.0.assigned(&it.left) {
            self.0.remember(&name, &it.right, 0);
        }
        walk::walk_assignment_expression(self, it);
    }
}

fn function<'b, 'a>(
    value: &'b Expression<'a>,
) -> Option<(&'b FormalParameters<'a>, &'b Expression<'a>)> {
    match value.get_inner_expression() {
        Expression::ArrowFunctionExpression(function) => {
            let body = match &function.body {
                ArrowFunctionBody::FunctionBody(body) => returned(body),
                body => body.as_expression(),
            };
            Some((&function.params, body?))
        }
        Expression::FunctionExpression(function) => {
            Some((&function.params, returned(function.body.as_deref()?)?))
        }
        _ => None,
    }
}

fn is_function(argument: &Argument<'_>) -> bool {
    matches!(
        argument
            .as_expression()
            .map(Expression::get_inner_expression),
        Some(Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_))
    )
}

fn is_require_resolve(call: &CallExpression<'_>) -> bool {
    dotted(&call.callee).is_some_and(|name| name == "require.resolve")
}

fn sets_tasks(call: &CallExpression<'_>) -> bool {
    let name = dotted(&call.callee).unwrap_or_default();
    name.ends_with(".initConfig") || name.ends_with(".config.merge") || name == "initConfig"
}

fn constant<'b, 'a>(it: &'b VariableDeclarator<'a>) -> Option<(&'b str, &'b Expression<'a>)> {
    let name = it.id.get_binding_identifier()?.name.as_str();
    let value = it.init.as_ref()?;
    let waits = match value.get_inner_expression() {
        Expression::StringLiteral(_)
        | Expression::TemplateLiteral(_)
        | Expression::BinaryExpression(_)
        | Expression::ArrayExpression(_)
        | Expression::ObjectExpression(_)
        | Expression::ConditionalExpression(_)
        | Expression::LogicalExpression(_)
        | Expression::Identifier(_)
        | Expression::StaticMemberExpression(_) => true,
        Expression::CallExpression(call) => {
            is_stream(call)
                || callee_name(&call.callee).is_some_and(|name| GIVES_PATH.contains(&name))
        }
        _ => false,
    };
    waits.then_some((name, value))
}

fn is_stream(call: &CallExpression<'_>) -> bool {
    let mut call = call;
    loop {
        if callee_name(&call.callee) == Some("src") {
            return true;
        }
        let Expression::StaticMemberExpression(member) = call.callee.get_inner_expression() else {
            return false;
        };
        let Expression::CallExpression(before) = member.object.get_inner_expression() else {
            return false;
        };
        call = before;
    }
}

fn dotted(expression: &Expression<'_>) -> Option<String> {
    match expression.get_inner_expression() {
        Expression::Identifier(name) => Some(name.name.to_string()),
        Expression::StaticMemberExpression(member) => Some(format!(
            "{}.{}",
            dotted(&member.object)?,
            member.property.name
        )),
        Expression::ComputedMemberExpression(member) => {
            let object = dotted(&member.object)?;
            Some(match member.expression.get_inner_expression() {
                Expression::StringLiteral(name) => format!("{object}.{}", text(name.value)),
                _ => format!("{object}.*"),
            })
        }
        _ => None,
    }
}

fn key_of(property: &ObjectProperty<'_>) -> String {
    let name = property.key.static_name();
    let name = name.as_ref().and_then(|name| name.as_str());
    name.unwrap_or_default().to_owned()
}

fn value_of<'b, 'a>(
    object: &'b ObjectExpression<'a>,
    names: &[&str],
) -> Option<&'b Expression<'a>> {
    object
        .properties
        .iter()
        .find_map(|property| match property {
            ObjectPropertyKind::ObjectProperty(property)
                if names.contains(&key_of(property).as_str()) =>
            {
                Some(&property.value)
            }
            _ => None,
        })
}

fn is_left_out(name: &str) -> bool {
    LEFT_OUT.contains(&name) || (!name.contains(['/', '.']) && is_check(name))
}

pub(super) fn is_pattern(name: &str) -> bool {
    name.contains(['*', '?', '{'])
}

fn target(target: &AssignmentTarget<'_>) -> Option<String> {
    match target {
        AssignmentTarget::AssignmentTargetIdentifier(name) => Some(name.name.to_string()),
        AssignmentTarget::StaticMemberExpression(member) => Some(format!(
            "{}.{}",
            dotted(&member.object)?,
            member.property.name
        )),
        AssignmentTarget::ComputedMemberExpression(member) => {
            Some(format!("{}.*", dotted(&member.object)?))
        }
        _ => None,
    }
}

fn is_this_file(expression: &Expression<'_>) -> bool {
    match expression.get_inner_expression() {
        Expression::Identifier(name) => name.name == "__filename",
        Expression::StaticMemberExpression(member) => {
            matches!(member.object, Expression::ImportMeta(_))
                && matches!(member.property.name.as_str(), "url" | "filename")
        }
        Expression::CallExpression(call) => {
            callee_name(&call.callee) == Some("fileURLToPath")
                && call
                    .arguments
                    .first()
                    .and_then(Argument::as_expression)
                    .is_some_and(is_this_file)
        }
        _ => false,
    }
}

fn callee_name<'a>(callee: &'a Expression<'_>) -> Option<&'a str> {
    match callee.get_inner_expression() {
        Expression::Identifier(name) => Some(name.name.as_str()),
        Expression::StaticMemberExpression(member) => Some(member.property.name.as_str()),
        _ => None,
    }
}

fn ends_like_a_script(pattern: &str) -> bool {
    pattern
        .rsplit_once('.')
        .is_some_and(|(_, ending)| super::parse::SCRIPT_EXTENSIONS.contains(&ending))
}

fn is_check(name: &str) -> bool {
    name.split(['-', '/'])
        .map(|part| part.trim_end_matches(|c: char| c.is_ascii_digit()))
        .any(|part| CHECKS.contains(&part))
}

fn step_name<'a>(step: &'a Expression<'_>) -> Option<&'a str> {
    if let Expression::StaticMemberExpression(member) = step.get_inner_expression()
        && let Some(object) = callee_name(&member.object)
        && is_check(object)
    {
        return Some(object);
    }
    callee_name(step)
}

impl Named {
    pub(super) const fn is_whole(&self) -> bool {
        self.steps.get() <= MOST_STEPS
    }

    fn may_take(&self, steps: usize) -> bool {
        self.steps.set(self.steps.get().saturating_add(steps));
        self.is_whole()
    }

    fn may_copy(&self, names: usize) -> bool {
        self.may_take((names + 1).saturating_mul(STEPS_FOR_A_COPY))
    }

    fn static_path(&self, expression: &Expression<'_>) -> Option<String> {
        self.spelled(expression, false)
            .filter(|path| path.len() <= LONGEST_PATH)
    }

    fn pattern_of(&self, expression: &Expression<'_>) -> Option<String> {
        let path = self.spelled(expression, true)?;
        let fixed = path.trim_start_matches("./").split('*').next()?;
        (path.len() <= LONGEST_PATH && fixed.contains('/')).then_some(path)
    }

    fn part(&self, expression: &Expression<'_>, is_loose: bool) -> Option<String> {
        self.spelled(expression, is_loose)
            .filter(|path| path.len() <= LONGEST_PATH && self.may_take(path.len() >> 6))
            .or_else(|| is_loose.then(|| "*".to_owned()))
    }

    fn setting(&self, name: &str) -> Option<String> {
        if let Some(key) = name.strip_prefix("pkg.") {
            let key = format!("/{}", key.replace('.', "/"));
            return Some(self.package.pointer(&key)?.as_str()?.to_owned());
        }
        let name = self.followed(format!("{}.{name}", self.tasks.as_ref()?))?;
        self.value(&name)?.borrow().text.clone()
    }

    fn followed(&self, name: String) -> Option<String> {
        let mut name = name;
        for _ in 0..MOST_ALIASES {
            if self
                .value(&name)
                .is_some_and(|known| known.borrow().alias.is_none())
            {
                return Some(name);
            }
            let ends = name
                .match_indices('.')
                .map(|(at, _)| at)
                .chain([name.len()]);
            let next = ends.rev().find_map(|end| {
                let (known, rest) = name.split_at(end);
                let alias = self.value(known)?.borrow().alias.clone()?;
                Some(alias + rest)
            });
            name = next?;
        }
        None
    }

    fn filled_in(&self, name: &str) -> Option<String> {
        if !self.runs_tasks || !name.contains("<%") {
            return Some(name.to_owned());
        }
        let is_whole = TEMPLATE
            .find(name)
            .is_some_and(|found| found.as_str() == name);
        let filled = TEMPLATE.replace_all(name, |found: &regex::Captures<'_>| {
            let setting = found.get(1).and_then(|name| self.setting(name.as_str()));
            setting.unwrap_or_else(|| "*".to_owned())
        });
        let starts_somewhere = !filled.starts_with('*') || {
            let folders = filled.rsplit_once('/').map_or("", |(folders, _)| folders);
            folders.split('/').any(|folder| !folder.contains('*'))
        };
        (!is_whole && starts_somewhere || !filled.contains('*')).then(|| filled.into_owned())
    }

    fn assigned(&self, left: &AssignmentTarget<'_>) -> Option<String> {
        let name = target(left)?;
        let first = name.split('.').next()?;
        let is_known = self.values.contains_key(first) || self.next.contains_key(first);
        (is_known && !name.contains('*')).then_some(name)
    }

    fn spelled(&self, expression: &Expression<'_>, is_loose: bool) -> Option<String> {
        if !self.may_take(1) && !matches!(expression, Expression::StringLiteral(_)) {
            return None;
        }
        match expression.get_inner_expression() {
            Expression::StringLiteral(name) => self.filled_in(&text(name.value)),
            Expression::Identifier(name) if name.name == "__dirname" => Some(String::new()),
            Expression::StaticMemberExpression(member)
                if member.property.name == "dirname"
                    && matches!(member.object, Expression::ImportMeta(_)) =>
            {
                Some(String::new())
            }
            Expression::NewExpression(url)
                if url.callee.is_specific_id("URL")
                    && url
                        .arguments
                        .get(1)
                        .and_then(Argument::as_expression)
                        .is_some_and(is_this_file) =>
            {
                self.static_path(url.arguments.first()?.as_expression()?)
            }
            Expression::BinaryExpression(sum)
                if sum.operator == oxc_ast::ast::BinaryOperator::Addition =>
            {
                Some(self.part(&sum.left, is_loose)? + &self.part(&sum.right, is_loose)?)
            }
            Expression::TemplateLiteral(template) => {
                let mut path = String::new();
                let mut values = template.expressions.iter();
                for quasi in &template.quasis {
                    path.push_str(&text(quasi.value.cooked?));
                    if let Some(value) = values.next() {
                        path.push_str(&self.part(value, is_loose)?);
                    }
                }
                Some(path)
            }
            Expression::LogicalExpression(either) if !is_loose => {
                match self.static_path(&either.left) {
                    Some(_) => None,
                    None => self.static_path(&either.right),
                }
            }
            Expression::CallExpression(call)
                if let Some(path) = call
                    .callee
                    .get_identifier_reference()
                    .and_then(|name| self.helpers.get(name.name.as_str())) =>
            {
                self.with_given(path, &call.arguments, is_loose)
            }
            Expression::CallExpression(call) => match callee_name(&call.callee)? {
                "cwd" if call.arguments.is_empty() => Some(String::new()),
                "dirname" => {
                    let file = call.arguments.first()?.as_expression()?;
                    is_this_file(file).then(String::new)
                }
                "fileURLToPath" => self.static_path(call.arguments.first()?.as_expression()?),
                name if JOINS.contains(&name) => {
                    let parts: Vec<String> = call
                        .arguments
                        .iter()
                        .map(|part| match part {
                            Argument::SpreadElement(rest) => self
                                .part(&rest.argument, is_loose)
                                .filter(|rest| rest.starts_with(GIVEN)),
                            part => self.part(part.as_expression()?, is_loose),
                        })
                        .collect::<Option<_>>()?;
                    let parts: Vec<&str> = parts
                        .iter()
                        .map(|part| part.trim_matches('/'))
                        .filter(|part| !part.is_empty())
                        .collect();
                    Some(parts.join("/"))
                }
                _ => None,
            },
            Expression::Identifier(_) | Expression::StaticMemberExpression(_) => {
                self.value(&dotted(expression)?)?.borrow().text.clone()
            }
            _ => None,
        }
    }

    fn with_given(&self, path: &str, given: &[Argument<'_>], is_loose: bool) -> Option<String> {
        let known: Vec<LazyCell<Option<String>, _>> = given
            .iter()
            .map(|argument| LazyCell::new(move || self.part(argument.as_expression()?, is_loose)))
            .collect();
        let mut pieces = path.split(GIVEN);
        let mut full = pieces.next()?.to_owned();
        while let (Some(at), Some(after)) = (pieces.next(), pieces.next()) {
            let first = at.trim_start_matches('+').parse::<usize>().ok()?;
            let mut given = known.get(first..)?;
            if !at.starts_with('+') {
                given = given.get(..1)?;
            }
            let given: Vec<&str> = given
                .iter()
                .map(|part| part.as_deref())
                .collect::<Option<_>>()?;
            full.push_str(&given.join("/"));
            full.push_str(after);
            if full.len() > LONGEST_PATH {
                return None;
            }
        }
        Some(full)
    }

    fn is_source_folder(&self, source: &CallExpression<'_>, folder: &str) -> bool {
        let folder = folder.trim_start_matches("./").trim_matches(['/', '.']);
        let options = source.arguments.get(1).and_then(Argument::as_expression);
        if let Some(Expression::ObjectExpression(options)) = options
            && let Some(base) = value_of(options, &["base"])
        {
            let base = self.static_path(base).unwrap_or_default();
            return base.trim_start_matches("./").trim_matches(['/', '.']) == folder;
        }
        let sources = source.arguments.first().and_then(Argument::as_expression);
        let first = match sources.map(Expression::get_inner_expression) {
            Some(Expression::ArrayExpression(list)) => list
                .elements
                .first()
                .and_then(|element| element.as_expression()),
            first => first,
        };
        let Some(pattern) = first.and_then(|first| self.static_path(first)) else {
            return false;
        };
        let fixed: Vec<&str> = pattern
            .trim_start_matches("./")
            .split('/')
            .take_while(|part| !part.contains(['*', '?', '{', '[']))
            .collect();
        let fixed = if pattern.contains(['*', '?', '{', '[']) {
            fixed.join("/")
        } else {
            fixed
                .split_last()
                .map_or_default(|(_, folder)| folder.join("/"))
        };
        fixed == folder
    }

    fn only_checks(&self, pipeline: &CallExpression<'_>) -> bool {
        let mut checks = false;
        let mut works = false;
        let mut written = Vec::new();
        let mut call = pipeline;
        loop {
            let steps = call.arguments.iter().filter_map(Argument::as_expression);
            for step in steps {
                let (name, step) = match step.get_inner_expression() {
                    Expression::CallExpression(step) => (step_name(&step.callee), Some(step)),
                    step => (step_name(step), None),
                };
                let Some(name) = name else {
                    continue;
                };
                let package = self.packages.get(name).map_or(name, String::as_str);
                let check = is_check(package) || REMOVES.contains(&package);
                checks |= check;
                works |= !check && !HARMLESS.contains(&name);
                if name == "dest" {
                    written.push(step);
                }
            }
            if let Expression::StaticMemberExpression(member) = call.callee.get_inner_expression()
                && let Expression::CallExpression(before) = member.object.get_inner_expression()
            {
                call = before;
            } else {
                break;
            }
        }
        let in_place = |step: Option<&oxc_allocator::Box<'_, CallExpression<'_>>>| {
            let folder = step
                .and_then(|step| step.arguments.first())
                .and_then(Argument::as_expression);
            match folder.map(Expression::get_inner_expression) {
                Some(Expression::FunctionExpression(_)) => true,
                Some(Expression::ArrowFunctionExpression(folder)) => folder
                    .get_expression()
                    .and_then(|folder| self.static_path(folder))
                    .is_none_or(|folder| self.is_source_folder(call, &folder)),
                Some(folder) => self
                    .static_path(folder)
                    .is_some_and(|folder| self.is_source_folder(call, &folder)),
                None => false,
            }
        };
        checks && (written.is_empty() || (!works && written.into_iter().all(in_place)))
    }

    pub(super) fn groups(&self) -> &[Group] {
        &self.groups.list
    }

    fn name(&mut self, names: Vec<String>) {
        let group = Group {
            names,
            ..Group::default()
        };
        self.add(&group);
    }

    fn add(&mut self, group: &Group) {
        if self.place.is_left_out {
            return;
        }
        if group.is_guess && !self.place.keeps_guesses {
            return;
        }
        let is_plain = |name: &&String| self.place.keeps_patterns || !is_pattern(name);
        let group = Group {
            names: group.names.iter().filter(is_plain).cloned().collect(),
            folder: group.folder.clone().or_else(|| self.place.folder.clone()),
            is_entry: group.is_entry || self.place.is_entry,
            is_exported: group.is_exported || self.place.is_exported,
            is_only_exported: group.is_only_exported || self.place.is_only_exported,
            is_in_call: group.is_in_call || self.place.is_in_call,
            is_globbed: group.is_globbed,
            is_guess: group.is_guess,
        };
        if !group.names.is_empty() {
            self.groups.add(group);
        }
    }

    fn add_forgotten(&mut self) {
        let mut names: Vec<String> = self.values.keys().cloned().collect();
        names.sort_unstable();
        for name in names {
            let is_known =
                name == TASKS || name.contains('.') || self.looked_up.borrow().contains(&name);
            if !is_known {
                let is_exported = self.exports.contains(&name);
                self.placed(
                    |place| place.is_only_exported = is_exported,
                    |named| named.use_value(name),
                );
            }
        }
    }

    fn collect(&mut self, walk: impl FnOnce(&mut Self)) -> Groups {
        let outside = std::mem::take(&mut self.groups);
        let place = std::mem::replace(&mut self.place, collecting());
        walk(self);
        self.place = place;
        std::mem::replace(&mut self.groups, outside)
    }

    fn remember(&mut self, name: &str, value: &Expression<'_>, level: usize) {
        if let Expression::ObjectExpression(object) = value.get_inner_expression()
            && level < MOST_LEVELS
        {
            for property in &object.properties {
                if let ObjectPropertyKind::ObjectProperty(property) = property {
                    self.remember(
                        &format!("{name}.{}", key_of(property)),
                        &property.value,
                        level + 1,
                    );
                }
            }
        }
        let text = self.static_path(value);
        let mut parts = name.split('.').skip(1);
        let is_entry = parts.clone().any(|part| ENTRIES.contains(&part));
        let leaves = parts.any(is_left_out);
        let tasks = self.tasks.as_deref() == Some(name);
        let task = self.tasks.as_deref().and_then(|tasks| {
            let task = name.strip_prefix(tasks)?.strip_prefix('.')?;
            (level == 0 && !task.contains('.')).then(|| task.to_owned())
        });
        let leaves = leaves && task.is_none();
        let alias = dotted(value);
        let groups = self.collect(|named| match value.get_inner_expression() {
            Expression::ObjectExpression(all) if tasks => named.visit_tasks(all),
            _ if let Some(task) = &task => named.visit_task(task, value),
            _ if is_entry => named.visit_entry(value),
            _ => named.visit_expression(value),
        });
        let entries = self.collect(|named| named.visit_entry(value));
        let mut outer = name;
        while level == 0
            && !leaves
            && let Some((shorter, _)) = outer.rsplit_once('.')
        {
            outer = shorter;
            let value = Rc::clone(self.next.entry(outer.to_owned()).or_default());
            let mut value = value.borrow_mut();
            for group in &groups.list {
                if self.may_copy(group.names.len()) {
                    value.groups.add(group.clone());
                }
            }
            for group in &entries.list {
                if self.may_copy(group.names.len()) {
                    value.entries.add(group.clone());
                }
            }
        }
        if let Some(known) = self.next.get(name) {
            let mut known = known.borrow_mut();
            if known.text != text {
                known.text = None;
            }
            if known.alias != alias {
                known.alias = None;
            }
            for group in groups.list {
                known.groups.add(group);
            }
            for group in entries.list {
                known.entries.add(group);
            }
        } else {
            let value = Rc::new(RefCell::new(Value {
                text,
                alias,
                groups,
                entries,
            }));
            drop(self.next.insert(name.to_owned(), value));
        }
    }

    fn value(&self, name: &str) -> Option<Rc<RefCell<Value>>> {
        let value = self.values.get(name).or_else(|| self.next.get(name))?;
        let first = name.split('.').next().unwrap_or(name);
        if !self.looked_up.borrow().contains(first) {
            _ = self.looked_up.borrow_mut().insert(first.to_owned());
        }
        Some(Rc::clone(value))
    }

    fn known(&self, expression: &Expression<'_>) -> Option<String> {
        let mut name = dotted(expression)?;
        while self.value(&name).is_none() {
            let shorter = name.rfind('.')?;
            name.truncate(shorter);
        }
        Some(name)
    }

    fn use_value(&mut self, name: String) {
        let Some(value) = self.value(&name) else {
            return;
        };
        if self.place.is_left_out || !self.groups.uses.insert((name, self.place.clone())) {
            return;
        }
        let value = value.borrow();
        let groups = if self.place.is_entry {
            &value.entries
        } else {
            &value.groups
        };
        for group in &groups.list {
            if !self.may_copy(group.names.len()) {
                break;
            }
            self.add(group);
        }
    }

    fn placed(&mut self, change: impl FnOnce(&mut Place), walk: impl FnOnce(&mut Self)) {
        let before = self.place.clone();
        change(&mut self.place);
        walk(self);
        self.place = before;
    }

    fn leaving_out(&mut self, leaves: bool, walk: impl FnOnce(&mut Self)) {
        self.placed(|place| place.is_left_out |= leaves, walk);
    }

    fn working_in(&mut self, object: Option<&ObjectExpression<'_>>, walk: impl FnOnce(&mut Self)) {
        let folder = object
            .and_then(|object| value_of(object, WORKS_IN))
            .map(|folder| self.static_path(folder));
        let Some(folder) = folder else {
            walk(self);
            return;
        };
        let is_known = folder.is_some();
        self.placed(
            |place| {
                place.keeps_patterns &= is_known;
                place.folder = folder;
            },
            walk,
        );
    }

    fn visit_entry(&mut self, value: &Expression<'_>) {
        self.placed(
            |place| {
                place.is_entry = true;
                place.keeps_guesses = true;
            },
            |named| named.visit_entry_value(value),
        );
    }

    fn visit_entry_value(&mut self, value: &Expression<'_>) {
        if let Expression::ObjectExpression(object) = value.get_inner_expression() {
            for property in &object.properties {
                match property {
                    ObjectPropertyKind::SpreadProperty(spread) => {
                        self.visit_entry(&spread.argument);
                    }
                    ObjectPropertyKind::ObjectProperty(property) => {
                        self.visit_expression(imported_by(&property.value));
                    }
                    ObjectPropertyKind::MethodProperty(_) => {
                        self.visit_object_property_kind(property);
                    }
                }
            }
        } else {
            self.visit_expression(value);
        }
    }

    fn visit_tasks(&mut self, tasks: &ObjectExpression<'_>) {
        for task in &tasks.properties {
            let ObjectPropertyKind::ObjectProperty(task) = task else {
                self.visit_object_property_kind(task);
                continue;
            };
            self.visit_task(&key_of(task), &task.value);
        }
    }

    fn visit_task(&mut self, name: &str, value: &Expression<'_>) {
        let change = |place: &mut Place| {
            place.is_left_out |= is_left_out(name);
            place.names_outputs = true;
        };
        self.placed(change, |named| {
            let Expression::ObjectExpression(targets) = value.get_inner_expression() else {
                named.visit_expression(value);
                return;
            };
            for target in &targets.properties {
                match target {
                    ObjectPropertyKind::ObjectProperty(target)
                        if !KEYS_OF_A_TARGET.contains(&key_of(target).as_str()) =>
                    {
                        named.visit_expression(&target.value);
                    }
                    target => named.visit_object_property_kind(target),
                }
            }
        });
    }

    fn reads(&mut self, call: &CallExpression<'_>) -> bool {
        let callee = dotted(&call.callee).unwrap_or_default();
        let (object, name) = callee.rsplit_once('.').unwrap_or(("", &callee));
        let Some(first) = call.arguments.first().and_then(Argument::as_expression) else {
            return false;
        };
        if READS_A_FILE.contains(&name) || callee.ends_with("file.read") {
            self.placed(
                |place| {
                    place.is_left_out = false;
                    place.keeps_patterns = false;
                },
                |named| named.visit_expression(first),
            );
            return true;
        }
        if !GLOBS.contains(&name) && (name != "sync" || !NAMES_OF_GLOB.contains(&object)) {
            return false;
        }
        let settings = call.arguments.get(1).and_then(Argument::as_expression);
        let settings = match settings.map(Expression::get_inner_expression) {
            Some(Expression::ObjectExpression(settings)) => Some(&**settings),
            _ => None,
        };
        let ignored = settings
            .and_then(|settings| value_of(settings, &["exclude", "ignore"]))
            .map(|ignored| self.collect(|named| named.visit_expression(ignored)));
        let ignored: Vec<String> = ignored
            .iter()
            .flat_map(|ignored| &ignored.list)
            .flat_map(|group| &group.names)
            .map(|name| format!("!{name}"))
            .collect();
        let found = self.collect(|named| {
            named.working_in(settings, |named| named.visit_expression(first));
        });
        for mut group in found.list {
            group.is_guess = false;
            group.names.extend(ignored.iter().cloned());
            group.is_globbed = true;
            self.add(&group);
        }
        true
    }

    fn element_names(&self, element: &Expression<'_>) -> Option<Vec<String>> {
        if let Some(name) = self.static_path(element) {
            return Some(vec![name]);
        }
        let value = self.value(&self.known(element)?)?;
        match value.borrow().groups.list.as_slice() {
            [group] if group.folder.is_none() && self.may_copy(group.names.len()) => {
                Some(group.names.clone())
            }
            _ => None,
        }
    }
}

fn imported_by<'b, 'a>(entry: &'b Expression<'a>) -> &'b Expression<'a> {
    let Expression::ObjectExpression(object) = entry.get_inner_expression() else {
        return entry;
    };
    object
        .properties
        .iter()
        .find_map(|property| match property {
            ObjectPropertyKind::ObjectProperty(property)
                if property
                    .key
                    .static_name()
                    .is_some_and(|key| key == "import") =>
            {
                Some(&property.value)
            }
            _ => None,
        })
        .unwrap_or(entry)
}

impl Named {
    fn visit_call(&mut self, it: &CallExpression<'_>) {
        let name = callee_name(&it.callee);
        if self.reads(it) {
            return;
        }
        let pipe = name == Some("pipe");
        let pipes = pipe && !self.place.is_piped;
        let checks = pipes && self.only_checks(it);
        let builds = self.is_mix(&it.callee);
        let was_left_out = self.place.is_left_out || checks;
        let settings = it.arguments.iter().find_map(|argument| {
            match argument.as_expression()?.get_inner_expression() {
                Expression::ObjectExpression(object) => Some(&**object),
                _ => None,
            }
        });
        self.leaving_out(checks, |named| {
            named.placed(
                |place| place.is_piped |= pipes,
                |named| named.visit_expression(&it.callee),
            );
            let adds = name.is_some_and(|name| ADDS_ENTRY.contains(&name));
            if adds && let Some(entry) = it.arguments.get(1).and_then(Argument::as_expression) {
                named.visit_entry(entry);
                return;
            }
            if sets_tasks(it)
                && let Some(tasks) = settings
            {
                named.visit_tasks(tasks);
                return;
            }
            let names_nothing =
                name.is_some_and(|name| is_left_out(name) || NAMES_NOTHING.contains(&name));
            named.placed(
                |place| {
                    place.is_left_out |= names_nothing;
                    place.keeps_guesses |= name == Some("src");
                },
                |named| {
                    named.working_in(settings, |named| {
                        for (at, argument) in it.arguments.iter().enumerate() {
                            let is_task = name == Some("watch") && is_function(argument);
                            let writes =
                                (builds && at > 0) || (pipe && named.joins_files(argument));
                            named.placed(
                                |place| {
                                    place.is_left_out =
                                        (place.is_left_out && !is_task) || writes || was_left_out;
                                },
                                |named| named.visit_argument(argument),
                            );
                        }
                    });
                },
            );
        });
    }

    fn is_mix(&self, callee: &Expression<'_>) -> bool {
        let mut at = callee;
        while let Expression::StaticMemberExpression(member) = at.get_inner_expression() {
            at = match member.object.get_inner_expression() {
                Expression::CallExpression(call) => &call.callee,
                Expression::Identifier(name) => {
                    let package = self.packages.get(name.name.as_str());
                    return package.is_some_and(|package| package == "laravel-mix");
                }
                object => object,
            };
        }
        false
    }

    fn joins_files(&self, step: &Argument<'_>) -> bool {
        let Some(Expression::CallExpression(step)) =
            step.as_expression().map(Expression::get_inner_expression)
        else {
            return false;
        };
        let name = callee_name(&step.callee).unwrap_or_default();
        let package = self.packages.get(name).map_or(name, String::as_str);
        package == "concat" || package.ends_with("-concat")
    }
}

impl<'a> Visit<'a> for Named {
    fn visit_import_declaration(&mut self, _: &oxc_ast::ast::ImportDeclaration<'a>) {}

    fn visit_export_from_declaration(&mut self, _: &oxc_ast::ast::ExportFromDeclaration<'a>) {}

    fn visit_export_all_declaration(&mut self, _: &oxc_ast::ast::ExportAllDeclaration<'a>) {}

    fn visit_export_declaration(&mut self, it: &oxc_ast::ast::ExportDeclaration<'a>) {
        self.placed(
            |place| place.is_exported = true,
            |named| match &it.declaration {
                Declaration::VariableDeclaration(names) => {
                    let exported = names.declarations.iter().filter_map(|name| {
                        let name = name.id.get_identifier_name()?;
                        Some(name.to_string())
                    });
                    named.exports.extend(exported);
                    for value in names
                        .declarations
                        .iter()
                        .filter_map(|name| name.init.as_ref())
                    {
                        named.visit_expression(value);
                    }
                }
                declaration => named.visit_declaration(declaration),
            },
        );
    }

    fn visit_export_named_declaration(&mut self, it: &oxc_ast::ast::ExportNamedDeclaration<'a>) {
        self.placed(
            |place| place.is_exported = true,
            |named| {
                for name in &it.specifiers {
                    named.use_value(name.local.name().to_string());
                }
            },
        );
    }

    fn visit_export_default_declaration(
        &mut self,
        it: &oxc_ast::ast::ExportDefaultDeclaration<'a>,
    ) {
        self.placed(
            |place| place.is_exported = true,
            |named| walk::walk_export_default_declaration(named, it),
        );
    }

    fn visit_assignment_expression(&mut self, it: &oxc_ast::ast::AssignmentExpression<'a>) {
        if self.assigned(&it.left).is_some() {
            return;
        }
        let target = target(&it.left).unwrap_or_default();
        let mut parts = target.split('.');
        let is_entry = parts.clone().skip(1).any(|part| ENTRIES.contains(&part));
        let is_exported = match parts.next() {
            Some("module") => parts.next() == Some("exports"),
            first => first == Some("exports"),
        };
        self.placed(
            |place| place.is_exported |= is_exported,
            |named| {
                if is_entry {
                    named.visit_entry(&it.right);
                } else {
                    named.visit_expression(&it.right);
                }
            },
        );
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        if constant(it).is_none() {
            walk::walk_variable_declarator(self, it);
        }
    }

    fn visit_object_expression(&mut self, it: &ObjectExpression<'a>) {
        self.working_in(Some(it), |named| walk::walk_object_expression(named, it));
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        let key = key_of(it);
        let key = key.as_str();
        if !self.place.names_outputs && key.contains('/') && ends_like_a_script(key) {
            self.name(vec![key.to_owned()]);
        }
        if FOLDERS.contains(&key) {
            self.folders.extend(self.static_path(&it.value));
        }
        if ENTRIES.contains(&key) {
            self.visit_entry(&it.value);
            return;
        }
        if RUNS.contains(&key) {
            self.placed(
                |place| place.is_left_out = false,
                |named| named.visit_expression(&it.value),
            );
            return;
        }
        let leaves = !self.place.is_entry && is_left_out(key);
        self.placed(
            |place| {
                place.is_left_out |= leaves;
                place.keeps_guesses |= SOURCES.contains(&key);
                place.names_outputs |= key == "files";
            },
            |named| named.visit_expression(&it.value),
        );
    }

    fn visit_array_expression(&mut self, it: &oxc_ast::ast::ArrayExpression<'a>) {
        let mut group: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for element in &it.elements {
            let value = match element {
                oxc_ast::ast::ArrayExpressionElement::SpreadElement(spread) => {
                    Some(&spread.argument)
                }
                element => element.as_expression(),
            };
            if let Some(names) = value.and_then(|value| self.element_names(value)) {
                for name in names {
                    if seen.insert(name.clone()) {
                        group.push(name);
                    }
                }
            } else {
                self.visit_array_expression_element(element);
            }
        }
        self.name(group);
    }

    fn visit_expression(&mut self, it: &Expression<'a>) {
        if let Some(name) = self.static_path(it) {
            self.name(vec![name]);
        } else if let Some(name) = self.known(it) {
            self.use_value(name);
        } else if let Some(pattern) = self.pattern_of(it) {
            self.add(&Group {
                is_guess: !ends_like_a_script(&pattern),
                names: vec![pattern],
                is_globbed: true,
                ..Group::default()
            });
        } else {
            walk::walk_expression(self, it);
        }
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        self.placed(
            |place| place.is_in_call = true,
            |named| named.visit_call(it),
        );
    }

    fn visit_template_element(&mut self, it: &oxc_ast::ast::TemplateElement<'a>) {
        if let Some(name) = it.value.cooked {
            self.name(vec![text(name)]);
        }
    }

    fn visit_string_literal(&mut self, it: &oxc_ast::ast::StringLiteral<'a>) {
        let name = text(it.value);
        if let Some(name) = self.filled_in(&name) {
            self.name(vec![name]);
        } else if let Some(found) = TEMPLATE.captures(&name).and_then(|found| found.get(1))
            && let Some(tasks) = &self.tasks
        {
            let setting = format!("{tasks}.{}", found.as_str());
            let setting = self.followed(setting.clone()).unwrap_or(setting);
            self.use_value(setting);
        }
    }
}
