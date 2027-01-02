use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use ruff_db::diagnostic::{Diagnostic, SecondaryCode};
use ruff_diagnostics::{Applicability, Fix};
use ruff_linter::UnresolvedRuleSelector;
use ruff_linter::linter::{FixerResult, ParseSource};
use ruff_linter::package::PackageRoot;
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

type IsRisky = fn(&Path, &str, &[Diagnostic]) -> bool;

const RISKY: [(&str, IsRisky); 6] = [
    (UNUSED_IMPORT, holds_a_needed_import),
    (UNSORTED_IMPORTS, loads_in_another_order),
    (SAME_BRANCHES, loses_a_comment),
    (UNSORTED_SLOTS, reads_slots_in_order),
    (UNUSED_VARIABLE, sets_a_caught_name_again),
    (GETATTR_WITH_A_CONSTANT, asks_for_an_attribute),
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

fn asks_for_an_attribute(_: &Path, source: &str, found: &[Diagnostic]) -> bool {
    let is_getattr = |statement: &Stmt| {
        statement
            .as_expr_stmt()
            .and_then(|statement| statement.value.as_call_expr())
            .and_then(|call| call.func.as_name_expr())
            .is_some_and(|name| name.id.as_str() == "getattr")
    };
    found
        .iter()
        .any(|diagnostic| is_safe_fix_of(diagnostic, GETATTR_WITH_A_CONSTANT))
        && has_a_try(source, |tried| tried.body.iter().any(is_getattr))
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

#[expect(clippy::too_many_arguments)]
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
