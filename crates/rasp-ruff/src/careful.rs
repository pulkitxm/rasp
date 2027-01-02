use std::collections::BTreeMap;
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
use ruff_python_ast::{Expr, Parameter, PySourceType, Stmt};
use ruff_ranged_value::ValueSource;
use ruff_text_size::Ranged;

const UNUSED_IMPORT: &str = "F401";
const UNSORTED_IMPORTS: &str = "I001";
const SAME_BRANCHES: &str = "SIM114";
const UNSORTED_SLOTS: &str = "RUF023";

type IsRisky = fn(&Path, &str, &[Diagnostic]) -> bool;

const RISKY: [(&str, IsRisky); 4] = [
    (UNUSED_IMPORT, holds_a_needed_import),
    (UNSORTED_IMPORTS, loads_in_another_order),
    (SAME_BRANCHES, loses_a_comment),
    (UNSORTED_SLOTS, reads_slots_in_order),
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
    !names.is_empty() && may_be_needed(path, source, &names)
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
) -> Vec<&'static str> {
    let source = source.source_code();
    let is_chosen = |rule: &str| chosen(settings).iter().flatten().any(|code| code == rule);
    RISKY
        .into_iter()
        .filter(|(rule, is_risky)| is_risky(path, source, found) && !is_chosen(rule))
        .map(|(rule, _)| rule)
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

#[derive(Default)]
struct Imported(Vec<(String, String)>);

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
                        self.0.push((bound, alias.name.to_string()));
                    }
                }
            }
            Stmt::ImportFrom(import) => {
                let above = ".".repeat(import.level as usize);
                let module = import.module.as_ref().map_or("", |module| module.as_str());
                let dot = if module.is_empty() { "" } else { "." };
                for alias in &import.names {
                    let bound = alias.asname.as_ref().unwrap_or(&alias.name);
                    self.0.push((
                        bound.to_string(),
                        format!("{above}{module}{dot}{}", alias.name),
                    ));
                }
            }
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => {}
            _ => walk_stmt(self, statement),
        }
    }
}

fn imported(source: &str) -> Vec<(String, String)> {
    let mut imported = Imported::default();
    if let Ok(module) = ruff_python_parser::parse_module(source) {
        imported.visit_body(&module.syntax().body);
    }
    imported.0
}

struct Needed {
    by: BTreeMap<String, String>,
    gone: Vec<(String, String)>,
}

impl Needed {
    fn of(path: &Path, before: &SourceKind, after: &SourceKind) -> Option<Self> {
        if matches!(before, SourceKind::IpyNotebook(_)) {
            return None;
        }
        let left = imported(after.source_code());
        let mut gone = imported(before.source_code());
        gone.retain(|(bound, _)| !left.iter().any(|(other, _)| other == bound));
        let names: Vec<&str> = gone.iter().map(|(bound, _)| bound.as_str()).collect();
        if names.is_empty() {
            return None;
        }
        let by: BTreeMap<String, String> = crate::importers::of(path, &names)
            .into_iter()
            .map(|(name, importer)| (name.to_owned(), importer))
            .collect();
        gone.retain(|(bound, _)| by.contains_key(bound));
        (!by.is_empty()).then_some(Self { by, gone })
    }

    fn keeps_every_import(&self) -> bool {
        self.gone.iter().any(|(_, from)| from.starts_with('.'))
    }

    fn without_their_fixes(&self, settings: &LinterSettings) -> LinterSettings {
        let mut settings = settings.clone();
        if self.keeps_every_import() {
            settings.rules.disable(Rule::UnusedImport);
        } else {
            let allowed = &mut settings.pyflakes.allowed_unused_imports;
            allowed.extend(self.gone.iter().map(|(_, from)| from.clone()));
        }
        settings
    }

    fn explain(&self, found: &mut [Diagnostic]) {
        for diagnostic in found {
            let code = diagnostic.secondary_code().map(SecondaryCode::as_str);
            if code != Some(UNUSED_IMPORT) || diagnostic.fix().is_none() {
                continue;
            }
            let said = diagnostic.concise_message().to_string();
            let import = said.split('`').nth(1).unwrap_or_default();
            let import = import.split(" as ").next().unwrap_or_default();
            let named = self.gone.iter().find(|(_, from)| from == import);
            let reason = match named.and_then(|(name, _)| self.by.get_key_value(name)) {
                Some((name, importer)) => {
                    format!("kept: {importer} imports `{name}` from this file")
                }
                None if self.keeps_every_import() => {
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

fn removes_imports(fixed: &FixerResult<'_>) -> bool {
    fixed
        .fixed
        .iter()
        .any(|(_, code, count)| count > 0 && code.map(SecondaryCode::as_str) == Some(UNUSED_IMPORT))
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
    if !is_careful() || !removes_imports(&fixed) {
        return Ok(fixed);
    }
    let Some(needed) = Needed::of(path, source, &fixed.transformed) else {
        return Ok(fixed);
    };
    let mut fixed = fix(&needed.without_their_fixes(settings))?;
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
    let may_be_risky = fixed.fixed.iter().any(|(_, code, _)| {
        let code = code.map(SecondaryCode::as_str);
        RISKY.iter().any(|(rule, _)| code == Some(rule))
    });
    if !is_careful() || !may_be_risky || unsafe_fixes.is_enabled() {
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
    kept.extend(risky.into_iter().map(str::to_owned));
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
