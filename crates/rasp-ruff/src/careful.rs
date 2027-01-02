use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use ruff_db::diagnostic::{Diagnostic, SecondaryCode};
use ruff_diagnostics::{Applicability, Fix};
use ruff_linter::UnresolvedRuleSelector;
use ruff_linter::linter::{FixerResult, ParseSource};
use ruff_linter::package::PackageRoot;
use ruff_linter::registry::Rule;
use ruff_linter::rule_selector::PreviewOptions;
use ruff_linter::settings::fix_safety_table::FixSafetyTable;
use ruff_linter::settings::types::{PreviewMode, UnsafeFixes};
use ruff_linter::settings::{LinterSettings, flags};
use ruff_linter::source_kind::SourceKind;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_parameter, walk_stmt};
use ruff_python_ast::{ExceptHandler, Expr, Identifier, Parameter, PySourceType, Stmt, StmtTry};
use ruff_ranged_value::ValueSource;
use ruff_text_size::Ranged;

const UNUSED_IMPORT: &str = "F401";
const UNSORTED_IMPORTS: &str = "I001";
const SAME_BRANCHES: &str = "SIM114";
const UNSORTED_SLOTS: &str = "RUF023";
const UNUSED_VARIABLE: &str = "F841";
const GETATTR_WITH_A_CONSTANT: &str = "B009";
const SETATTR_WITH_A_CONSTANT: &str = "B010";
const UNNECESSARY_PASS: &str = "PIE790";
const IMPORT_FROM_PARENT: &str = "PLR0402";

const MOVES_AN_IMPORT: [(&str, Rule); 6] = [
    ("F811", Rule::RedefinedWhileUnused),
    ("ICN001", Rule::UnconventionalImportAlias),
    ("TC001", Rule::TypingOnlyFirstPartyImport),
    ("TC002", Rule::TypingOnlyThirdPartyImport),
    ("TC003", Rule::TypingOnlyStandardLibraryImport),
    ("UP029", Rule::UnnecessaryBuiltinImport),
];
const TYPE_CHECKING: &str = "TYPE_CHECKING";

type IsRisky = fn(&Path, &str, &[Diagnostic]) -> bool;

const RISKY: [(&str, IsRisky); 8] = [
    (UNUSED_IMPORT, holds_a_needed_import),
    (UNSORTED_IMPORTS, loads_in_another_order),
    (SAME_BRANCHES, loses_a_comment),
    (UNSORTED_SLOTS, reads_slots_in_order),
    (UNUSED_VARIABLE, sets_a_caught_name_again),
    (GETATTR_WITH_A_CONSTANT, reads_an_unknown_attribute),
    (SETATTR_WITH_A_CONSTANT, sets_an_unknown_attribute),
    (IMPORT_FROM_PARENT, waits_for_an_import_error),
];

static IS_CAREFUL: AtomicBool = AtomicBool::new(false);

pub fn fix_carefully() {
    IS_CAREFUL.store(true, Ordering::Relaxed);
}

pub(crate) fn is_careful() -> bool {
    IS_CAREFUL.load(Ordering::Relaxed)
}

fn is_safe_fix_of(diagnostic: &Diagnostic, rule: &str) -> bool {
    let code = diagnostic.secondary_code().map(SecondaryCode::as_str);
    let fix = diagnostic.fix().map(Fix::applicability);
    code == Some(rule) && fix == Some(Applicability::Safe)
}

fn bound_name(diagnostic: &Diagnostic) -> Option<String> {
    let said = diagnostic.concise_message().to_string();
    let import = said.split('`').nth(1)?;
    import.rsplit([' ', '.']).next().map(str::to_owned)
}

struct Uses<'a> {
    names: &'a [&'a str],
    takes_fixtures: bool,
    found: bool,
}

impl Uses<'_> {
    fn has(&self, name: &str) -> bool {
        self.names.contains(&name)
    }
}

impl<'a> Visitor<'a> for Uses<'_> {
    fn visit_parameter(&mut self, parameter: &'a Parameter) {
        self.found |= self.takes_fixtures && self.has(parameter.name.as_str());
        walk_parameter(self, parameter);
    }

    fn visit_expr(&mut self, expression: &'a Expr) {
        if let Expr::StringLiteral(text) = expression
            && let text = text.value.to_str()
            && self.names.iter().any(|name| text.contains(name))
            && let Ok(quoted) = ruff_python_parser::parse_expression(text)
        {
            let mut quoted_names = Named {
                names: self.names,
                found: false,
            };
            quoted_names.visit_expr(quoted.expr());
            self.found |= quoted_names.found;
        }
        walk_expr(self, expression);
    }
}

struct Named<'a> {
    names: &'a [&'a str],
    found: bool,
}

impl<'a> Visitor<'a> for Named<'_> {
    fn visit_expr(&mut self, expression: &'a Expr) {
        if let Expr::Name(name) = expression {
            self.found |= self.names.contains(&name.id.as_str());
        }
        walk_expr(self, expression);
    }
}

fn is_test_file(path: &Path) -> bool {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let is_below = |folder: &str| path.iter().any(|part| part == folder);
    name.starts_with("test_") || name.ends_with("_test") || is_below("tests") || is_below("test")
}

fn may_be_needed(path: &Path, source: &str, names: &[&str]) -> bool {
    let is_for_others = |name| name == "conftest.py" || name == "__init__.pyi";
    if path.file_name().is_some_and(is_for_others) {
        return true;
    }
    let is_test = is_test_file(path);
    if is_test && names.iter().any(|name| name.starts_with("Test")) {
        return true;
    }
    let Ok(module) = ruff_python_parser::parse_module(source) else {
        return false;
    };
    let is_type_comment = |text: &str| {
        let text = text.trim_start_matches('#').trim_start();
        text.strip_prefix("type:").is_some_and(|text| {
            text.split(|sign: char| !sign.is_alphanumeric() && sign != '_')
                .any(|word| names.contains(&word))
        })
    };
    let mut comments = module
        .tokens()
        .iter()
        .filter(|token| token.kind() == TokenKind::Comment)
        .filter_map(|token| source.get(token.range().to_std_range()));
    if comments.any(is_type_comment) {
        return true;
    }
    let mut uses = Uses {
        names,
        takes_fixtures: is_test,
        found: false,
    };
    uses.visit_body(&module.syntax().body);
    uses.found
}

fn holds_a_needed_import(path: &Path, source: &str, found: &[Diagnostic]) -> bool {
    let unused = found
        .iter()
        .filter(|found| is_safe_fix_of(found, UNUSED_IMPORT));
    let names: Vec<String> = unused.filter_map(bound_name).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    !names.is_empty()
        && (may_be_needed(path, source, &names)
            || empties_a_part(source, found)
            || replaces_a_missing_module(source, &names))
}

fn is_read_by_a_program(comment: &str) -> bool {
    let text = comment.trim_start_matches(['#', ' ']);
    let signs = ["[START ", "[END ", "--8<--", "tag::", "end::"];
    ["###{", "###}"]
        .iter()
        .any(|sign| comment.starts_with(sign))
        || signs.iter().any(|sign| text.starts_with(sign))
}

fn opens_or_ends_a_part(comment: &str) -> bool {
    let text = comment.trim_start_matches(['#', ' ']);
    let word = text.split_whitespace().next();
    matches!(word, Some("region" | "endregion")) || is_read_by_a_program(comment)
}

fn parts(source: &str, is_mark: fn(&str) -> bool) -> Option<Vec<Vec<String>>> {
    let module = ruff_python_parser::parse_module(source).ok()?;
    let mut parts = vec![Vec::new()];
    for token in module.tokens() {
        let text = source.get(token.range().to_std_range())?;
        if token.kind() == TokenKind::Comment && is_mark(text) {
            parts.push(Vec::new());
        } else if token.kind() == TokenKind::Identifier {
            parts.last_mut()?.push(text.to_owned());
        }
    }
    for part in &mut parts {
        part.sort();
        part.dedup();
    }
    Some(parts)
}

fn may_hold_a_part(source: &str) -> bool {
    let mut left = source;
    while let Some((_, comment)) = left.find('#').and_then(|at| left.split_at_checked(at)) {
        let text = comment.trim_start_matches(['#', ' ']).trim_start();
        if is_read_by_a_program(comment)
            || text.starts_with("region")
            || text.starts_with("endregion")
        {
            return true;
        }
        left = text;
    }
    false
}

fn moves_a_part(source: &str, found: &[Diagnostic]) -> bool {
    if fixes_of(found, UNSORTED_IMPORTS).next().is_none() || !may_hold_a_part(source) {
        return false;
    }
    let parts = |source: &str| parts(source, opens_or_ends_a_part);
    parts(source).is_some_and(|before| {
        before.len() > 1
            && fixes_of(found, UNSORTED_IMPORTS)
                .any(|fix| parts(&after(source, fix)).is_none_or(|after| after != before))
    })
}

fn empties_a_part(source: &str, found: &[Diagnostic]) -> bool {
    if !may_hold_a_part(source) {
        return false;
    }
    let inside = |source: &str| {
        let parts = parts(source, is_read_by_a_program)?;
        let last = parts.len().checked_sub(1)?;
        Some(parts.into_iter().take(last).skip(1).collect::<Vec<_>>())
    };
    inside(source).is_some_and(|before| {
        !before.is_empty()
            && fixes_of(found, UNUSED_IMPORT)
                .any(|fix| inside(&after(source, fix)).is_none_or(|after| after != before))
    })
}

fn imported_names(body: &[Stmt]) -> Vec<&str> {
    let imports = body.iter().flat_map(|statement| match statement {
        Stmt::Import(import) => import.names.as_slice(),
        Stmt::ImportFrom(import) => import.names.as_slice(),
        _ => &[],
    });
    let imports = imports.filter_map(|import| match &import.asname {
        Some(name) => Some(name.as_str()),
        None => import.name.split('.').next(),
    });
    imports.collect()
}

fn replaces_a_missing_module(source: &str, names: &[&str]) -> bool {
    has_a_try(source, |tried| {
        let wanted = imported_names(&tried.body);
        tried.handlers.iter().any(|handler| {
            let ExceptHandler::ExceptHandler(handler) = handler;
            let mut instead = imported_names(&handler.body).into_iter();
            instead.any(|name| wanted.contains(&name) && names.contains(&name))
        })
    })
}

struct OwnModules<'a> {
    package: &'a str,
    in_order: Vec<String>,
}

impl OwnModules<'_> {
    fn add(&mut self, module: String) {
        if !self.in_order.contains(&module) {
            self.in_order.push(module);
        }
    }

    fn is_own(&self, module: &str) -> bool {
        module.split('.').next() == Some(self.package)
    }
}

impl<'a> Visitor<'a> for OwnModules<'_> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::Import(import) => {
                for name in &import.names {
                    if self.is_own(name.name.as_str()) {
                        self.add(name.name.to_string());
                    }
                }
            }
            Stmt::ImportFrom(import) => {
                let module = import.module.as_ref().map_or("", |module| module.as_str());
                if import.level > 0 && module.is_empty() || module == self.package {
                    for name in &import.names {
                        self.add(format!("{}{module}.{}", import.level, name.name));
                    }
                } else if import.level > 0 || self.is_own(module) {
                    self.add(format!("{}{module}", import.level));
                }
            }
            _ => walk_stmt(self, statement),
        }
    }
}

fn own_modules(package: &str, source: &str) -> Option<Vec<String>> {
    let module = ruff_python_parser::parse_module(source).ok()?;
    let mut modules = OwnModules {
        package,
        in_order: Vec::new(),
    };
    modules.visit_body(&module.syntax().body);
    Some(modules.in_order)
}

fn after(source: &str, fix: &Fix) -> String {
    let mut after = source.to_owned();
    for edit in fix.edits().iter().rev() {
        after.replace_range(
            edit.range().to_std_range(),
            edit.content().unwrap_or_default(),
        );
    }
    after
}

fn fixes_of<'a>(found: &'a [Diagnostic], rule: &'a str) -> impl Iterator<Item = &'a Fix> {
    found
        .iter()
        .filter(move |found| is_safe_fix_of(found, rule))
        .filter_map(Diagnostic::fix)
}

fn loads_in_another_order(path: &Path, source: &str, found: &[Diagnostic]) -> bool {
    if moves_a_part(source, found) {
        return true;
    }
    if path.file_name().is_none_or(|name| name != "__init__.py") {
        return false;
    }
    let package = path.parent().and_then(Path::file_name).unwrap_or_default();
    let package = package.to_string_lossy();
    fixes_of(found, UNSORTED_IMPORTS)
        .any(|fix| own_modules(&package, source) != own_modules(&package, &after(source, fix)))
}

fn comments(source: &str) -> Option<usize> {
    let module = ruff_python_parser::parse_module(source).ok()?;
    let tokens = module.tokens().iter();
    Some(
        tokens
            .filter(|token| token.kind() == TokenKind::Comment)
            .count(),
    )
}

fn loses_a_comment(_: &Path, source: &str, found: &[Diagnostic]) -> bool {
    fixes_of(found, SAME_BRANCHES).any(|fix| comments(&after(source, fix)) < comments(source))
}

fn reads_slots_in_order(_: &Path, source: &str, found: &[Diagnostic]) -> bool {
    fixes_of(found, UNSORTED_SLOTS).next().is_some() && source.contains(".__slots__")
}

struct Sets<'a> {
    name: &'a str,
    found: bool,
}

impl<'a> Visitor<'a> for Sets<'_> {
    fn visit_expr(&mut self, expression: &'a Expr) {
        if let Expr::Name(name) = expression {
            self.found |= name.ctx.is_store() && name.id.as_str() == self.name;
        }
        walk_expr(self, expression);
    }
}

struct Tries<F> {
    is_wanted: F,
    found: bool,
}

impl<'a, F: Fn(&StmtTry) -> bool> Visitor<'a> for Tries<F> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        if let Stmt::Try(tried) = statement {
            self.found |= (self.is_wanted)(tried);
        }
        walk_stmt(self, statement);
    }
}

fn has_a_try(source: &str, is_wanted: impl Fn(&StmtTry) -> bool) -> bool {
    let Ok(module) = ruff_python_parser::parse_module(source) else {
        return false;
    };
    let mut tries = Tries {
        is_wanted,
        found: false,
    };
    tries.visit_body(module.suite());
    tries.found
}

fn sets_a_caught_name_again(_: &Path, source: &str, found: &[Diagnostic]) -> bool {
    let names: Vec<String> = found
        .iter()
        .filter(|diagnostic| is_safe_fix_of(diagnostic, UNUSED_VARIABLE))
        .filter_map(bound_name)
        .collect();
    !names.is_empty()
        && has_a_try(source, |tried| {
            tried.handlers.iter().any(|handler| {
                let ExceptHandler::ExceptHandler(handler) = handler;
                let caught = handler.name.as_ref().map(Identifier::as_str);
                caught
                    .filter(|name| names.iter().any(|unused| unused == name))
                    .is_some_and(|name| {
                        let mut sets = Sets { name, found: false };
                        sets.visit_body(&handler.body);
                        sets.found
                    })
            })
        })
}

fn waits_for_an_import_error(_: &Path, source: &str, found: &[Diagnostic]) -> bool {
    let imports_a_module = |statement: &Stmt| {
        statement.as_import_stmt().is_some_and(|import| {
            let mut names = import.names.iter();
            names.any(|name| name.asname.is_some() && name.name.contains('.'))
        })
    };
    fixes_of(found, IMPORT_FROM_PARENT).next().is_some()
        && has_a_try(source, |tried| {
            !tried.handlers.is_empty() && tried.body.iter().any(imports_a_module)
        })
}

#[derive(Default)]
struct Annotations {
    found: bool,
}

impl<'a> Visitor<'a> for Annotations {
    fn visit_annotation(&mut self, _: &'a Expr) {
        self.found = true;
    }
}

fn has_types(source: &str) -> bool {
    let mut annotations = Annotations::default();
    if let Ok(module) = ruff_python_parser::parse_module(source) {
        annotations.visit_body(module.suite());
    }
    annotations.found
}

fn reads_an_unknown_attribute(_: &Path, source: &str, found: &[Diagnostic]) -> bool {
    fixes_of(found, GETATTR_WITH_A_CONSTANT).next().is_some() && has_types(source)
}

fn sets_an_unknown_attribute(_: &Path, source: &str, found: &[Diagnostic]) -> bool {
    fixes_of(found, SETATTR_WITH_A_CONSTANT).next().is_some() && has_types(source)
}

fn has_marked_parts(source: &str) -> bool {
    source
        .lines()
        .any(|line| line.trim_start().starts_with('#') && is_read_by_a_program(line.trim_start()))
}

fn reaches_out_of_a_part(diagnostic: &Diagnostic) -> bool {
    let code = diagnostic.secondary_code().map(SecondaryCode::as_str);
    diagnostic.fix().is_some_and(|fix| {
        fix.applicability() == Applicability::Safe
            && (fix.edits().len() > 1 || code == Some(UNNECESSARY_PASS))
    })
}

fn chosen(settings: &LinterSettings) -> [Vec<String>; 2] {
    let said = settings.fix_safety.to_string();
    let (safe, risky) = said.split_once("forced_unsafe").unwrap_or((&said, ""));
    let codes = |said: &str| {
        let codes = said.split('(').skip(1);
        codes
            .filter_map(|rest| rest.split_once(')'))
            .map(|(code, _)| code.to_owned())
            .collect()
    };
    [codes(safe), codes(risky)]
}

fn risky_rules(
    path: &Path,
    source: &SourceKind,
    settings: &LinterSettings,
    found: &[Diagnostic],
) -> Vec<String> {
    let source = source.source_code();
    let is_chosen = |rule: &str| chosen(settings).iter().flatten().any(|code| code == rule);
    let risky = RISKY
        .into_iter()
        .filter(|(_, is_risky)| is_risky(path, source, found))
        .map(|(rule, _)| rule);
    let is_marked = found.iter().any(reaches_out_of_a_part) && has_marked_parts(source);
    let reaching = found
        .iter()
        .filter(|found| is_marked && reaches_out_of_a_part(found))
        .filter_map(|found| found.secondary_code().map(SecondaryCode::as_str));
    let rules: BTreeSet<&str> = risky.chain(reaching).collect();
    rules
        .into_iter()
        .filter(|rule| !is_chosen(rule))
        .map(str::to_owned)
        .collect()
}

pub(crate) fn mark(
    path: &Path,
    source: &SourceKind,
    settings: &LinterSettings,
    found: &mut [Diagnostic],
) {
    if !is_careful() {
        return;
    }
    let risky = risky_rules(path, source, settings, found);
    for diagnostic in found {
        if !risky.iter().any(|rule| is_safe_fix_of(diagnostic, rule)) {
            continue;
        }
        let edits = diagnostic.fix().map(|fix| fix.edits().to_vec());
        let mut edits = edits.unwrap_or_default().into_iter();
        if let Some(first) = edits.next() {
            diagnostic.set_fix(Fix::unsafe_edits(first, edits));
        }
    }
}

struct Import {
    bound: String,
    from: String,
    is_for_types: bool,
}

#[derive(Default)]
struct Imported {
    found: Vec<Import>,
    is_for_types: bool,
}

impl Imported {
    fn add(&mut self, bound: String, from: String) {
        self.found.push(Import {
            bound,
            from,
            is_for_types: self.is_for_types,
        });
    }
}

fn holds_only_for_types(test: &Expr) -> bool {
    match test {
        Expr::Name(name) => name.id.as_str() == TYPE_CHECKING,
        Expr::Attribute(attribute) => attribute.attr.as_str() == TYPE_CHECKING,
        _ => false,
    }
}

impl<'a> Visitor<'a> for Imported {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::Import(import) => {
                for alias in &import.names {
                    let bound = alias.asname.as_ref().map(ToString::to_string);
                    if let Some(bound) = bound.or_else(|| {
                        let first = alias.name.split('.').next();
                        first.map(str::to_owned)
                    }) {
                        self.add(bound, alias.name.to_string());
                    }
                }
            }
            Stmt::ImportFrom(import) => {
                let above = ".".repeat(import.level as usize);
                let module = import.module.as_ref().map_or("", |module| module.as_str());
                let dot = if module.is_empty() { "" } else { "." };
                for alias in &import.names {
                    let bound = alias.asname.as_ref().unwrap_or(&alias.name);
                    let from = format!("{above}{module}{dot}{}", alias.name);
                    self.add(bound.to_string(), from);
                }
            }
            Stmt::If(branch) if holds_only_for_types(&branch.test) => {
                let outside = std::mem::replace(&mut self.is_for_types, true);
                self.visit_body(&branch.body);
                self.is_for_types = outside;
                for clause in &branch.elif_else_clauses {
                    self.visit_body(&clause.body);
                }
            }
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => {}
            _ => walk_stmt(self, statement),
        }
    }
}

fn imported(source: &str) -> Vec<Import> {
    let mut imported = Imported::default();
    if let Ok(module) = ruff_python_parser::parse_module(source) {
        imported.visit_body(&module.syntax().body);
    }
    imported.found
}

struct Needed {
    by: BTreeMap<String, String>,
    gone: Vec<Import>,
    is_moved: bool,
}

impl Needed {
    fn of(path: &Path, before: &SourceKind, after: &SourceKind) -> Option<Self> {
        if matches!(before, SourceKind::IpyNotebook(_)) {
            return None;
        }
        let left = imported(after.source_code());
        let mut gone = imported(before.source_code());
        gone.retain(|import| {
            !left.iter().any(|other| {
                other.bound == import.bound && (import.is_for_types || !other.is_for_types)
            })
        });
        let names: Vec<&str> = gone.iter().map(|import| import.bound.as_str()).collect();
        if names.is_empty() {
            return None;
        }
        let by: BTreeMap<String, String> = crate::importers::of(path, &names)
            .into_iter()
            .map(|(name, importer)| (name.to_owned(), importer))
            .collect();
        gone.retain(|import| by.contains_key(&import.bound));
        (!by.is_empty()).then_some(Self {
            by,
            gone,
            is_moved: false,
        })
    }

    fn add_moved(&mut self, other: Self) {
        self.is_moved = true;
        self.by.extend(other.by);
        self.gone.extend(other.gone);
    }

    fn keeps_every_import(&self) -> bool {
        self.gone.iter().any(|import| import.from.starts_with('.'))
    }

    fn without_their_fixes(&self, settings: &LinterSettings) -> LinterSettings {
        let mut settings = settings.clone();
        if self.keeps_every_import() {
            settings.rules.disable(Rule::UnusedImport);
        } else {
            let allowed = &mut settings.pyflakes.allowed_unused_imports;
            allowed.extend(self.gone.iter().map(|import| import.from.clone()));
        }
        settings
    }

    fn explain(&self, found: &mut [Diagnostic]) {
        for diagnostic in found {
            let code = diagnostic.secondary_code().map(SecondaryCode::as_str);
            let moves = self.is_moved && MOVES_AN_IMPORT.iter().any(|(rule, _)| code == Some(rule));
            if !moves && code != Some(UNUSED_IMPORT) || diagnostic.fix().is_none() {
                continue;
            }
            let said = diagnostic.concise_message().to_string();
            let import = said.split('`').nth(1).unwrap_or_default();
            let import = import.split(" as ").next().unwrap_or_default();
            let mut named = self.gone.iter();
            let named = named.find(|gone| gone.from == import || moves && gone.bound == import);
            let reason = match named.and_then(|gone| self.by.get_key_value(&gone.bound)) {
                Some((name, importer)) => {
                    format!("kept: {importer} `{name}` from this file")
                }
                None if moves || self.keeps_every_import() => {
                    "not fixed: other files need imports beside it".to_owned()
                }
                None => continue,
            };
            let message = format!("{} ({reason})", diagnostic.headline_message());
            diagnostic.set_headline_message(message);
            diagnostic.remove_fix();
        }
    }
}

fn may_take_imports_away(fixed: &FixerResult<'_>) -> bool {
    fixed.fixed.iter().any(|(_, code, count)| {
        let code = code.map(SecondaryCode::as_str);
        let moves = MOVES_AN_IMPORT.iter().any(|(rule, _)| code == Some(rule));
        count > 0 && (moves || code == Some(UNUSED_IMPORT))
    })
}

pub(crate) fn lint_fix<'a>(
    path: &Path,
    package: Option<PackageRoot<'_>>,
    noqa: flags::Noqa,
    unsafe_fixes: UnsafeFixes,
    settings: &LinterSettings,
    source: &'a SourceKind,
    source_type: PySourceType,
) -> Result<FixerResult<'a>> {
    let fix = |settings: &LinterSettings| {
        fix_with_care(
            path,
            package,
            noqa,
            unsafe_fixes,
            settings,
            source,
            source_type,
        )
    };
    let fixed = fix(settings)?;
    if !is_careful() || !may_take_imports_away(&fixed) {
        return Ok(fixed);
    }
    let Some(mut needed) = Needed::of(path, source, &fixed.transformed) else {
        return Ok(fixed);
    };
    let mut careful = needed.without_their_fixes(settings);
    let mut fixed = fix(&careful)?;
    if let Some(moved) = Needed::of(path, source, &fixed.transformed) {
        for (_, rule) in MOVES_AN_IMPORT {
            careful.rules.disable(rule);
        }
        needed.add_moved(moved);
        fixed = fix(&careful)?;
    }
    fixed.result = ruff_linter::linter::lint_only(
        path,
        package,
        settings,
        noqa,
        &fixed.transformed,
        source_type,
        ParseSource::None,
    );
    needed.explain(&mut fixed.result.diagnostics);
    Ok(fixed)
}

fn fix_with_care<'a>(
    path: &Path,
    package: Option<PackageRoot<'_>>,
    noqa: flags::Noqa,
    unsafe_fixes: UnsafeFixes,
    settings: &LinterSettings,
    source: &'a SourceKind,
    source_type: PySourceType,
) -> Result<FixerResult<'a>> {
    let fix = |settings: &LinterSettings| {
        ruff_linter::linter::lint_fix(
            path,
            package,
            noqa,
            unsafe_fixes,
            settings,
            source,
            source_type,
        )
    };
    let fixed = fix(settings)?;
    let is_marked = !fixed.fixed.is_empty() && has_marked_parts(source.source_code());
    let may_be_risky = fixed.fixed.iter().any(|(_, code, _)| {
        let code = code.map(SecondaryCode::as_str);
        RISKY.iter().any(|(rule, _)| code == Some(rule))
    });
    if !is_careful() || !(may_be_risky || is_marked) || unsafe_fixes.is_enabled() {
        return Ok(fixed);
    }
    let before = ruff_linter::linter::lint_only(
        path,
        package,
        settings,
        noqa,
        source,
        source_type,
        ParseSource::None,
    );
    let risky = risky_rules(path, source, settings, &before.diagnostics);
    if risky.is_empty() {
        return Ok(fixed);
    }
    let [safe, mut kept] = chosen(settings);
    kept.extend(risky);
    let selectors = |codes: &[String]| -> Vec<UnresolvedRuleSelector> {
        let select = |code: &String| UnresolvedRuleSelector::new(code, ValueSource::Cli);
        codes.iter().map(select).collect()
    };
    let mut careful = settings.clone();
    careful.fix_safety = FixSafetyTable::from_rule_selectors(
        &selectors(&safe),
        &selectors(&kept),
        &PreviewOptions {
            mode: PreviewMode::Enabled,
            require_explicit: false,
            allow_preview_rules: false,
        },
    )?;
    fix(&careful)
}

#[cfg(test)]
mod tests {
    use super::{may_hold_a_part, opens_or_ends_a_part, parts};

    #[test]
    fn only_a_file_with_a_mark_is_read_for_its_parts() {
        let marked = [
            "# region tea\n",
            "a = 1  #\tendregion\n",
            "a = '#'  ## [START tea]\n",
            "#\n\n###{ tea\n",
            "if a:\n    # tag::tea[]\n    pass\n",
            "a = \"# b\"  # --8<-- [start:tea]\n",
        ];
        for source in marked {
            assert!(may_hold_a_part(source), "{source}");
            let found = parts(source, opens_or_ends_a_part).unwrap();
            assert!(found.len() > 1, "{source}");
        }
        let plain = [
            "import os\n",
            "a = region  # the region\n",
            "#\n# a\n# START\n",
        ];
        for source in plain {
            assert!(!may_hold_a_part(source), "{source}");
        }
        assert!(!may_hold_a_part(&"# ".repeat(1 << 20)));
    }
}
