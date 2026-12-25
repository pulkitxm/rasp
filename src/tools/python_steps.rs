use std::path::Path;
use std::sync::LazyLock;

use rasp_ci::shell::{PythonIssue, PythonScript};
use ruff_linter::RuleSelector;
use ruff_linter::linter::{ParseSource, lint_only};
use ruff_linter::registry::Linter as Origin;
use ruff_linter::settings::LinterSettings;
use ruff_linter::settings::flags::Noqa;
use ruff_linter::source_kind::SourceKind;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{AnyNodeRef, Expr, Identifier, PySourceType};
use ruff_python_parser::{ParseOptions, parse_unchecked};
use ruff_text_size::Ranged as _;

use crate::diagnostic::LineIndex;
use crate::fmt::depth;

static SETTINGS: LazyLock<LinterSettings> = LazyLock::new(|| LinterSettings {
    rules: RuleSelector::Linter(Origin::Pyflakes).all_rules().collect(),
    ..LinterSettings::default()
});

const STACK: usize = 64 << 20;
const STACK_PER_BYTE: usize = 8 << 10;
const MAX_LENGTH: usize = 64 << 10;
const NAMES: [&str; 6] = ["F401", "F811", "F821", "F822", "F823", "F841"];

struct Bindings<'a> {
    masks: &'a [String],
    found: bool,
}

impl Bindings<'_> {
    fn hold(&self, name: &str) -> bool {
        self.masks.iter().any(|mask| name.contains(mask.as_str()))
    }

    fn hides(&self, node: AnyNodeRef<'_>) -> bool {
        let named = |name: &Option<Identifier>| name.as_ref().is_some_and(|name| self.hold(name));
        match node {
            AnyNodeRef::StmtExpr(statement) => {
                matches!(&*statement.value, Expr::Name(name) if self.hold(&name.id))
            }
            AnyNodeRef::ExprName(name) => !name.ctx.is_load() && self.hold(&name.id),
            AnyNodeRef::Alias(alias) => self.hold(&alias.name) || named(&alias.asname),
            AnyNodeRef::StmtFunctionDef(function) => self.hold(&function.name),
            AnyNodeRef::StmtClassDef(class) => self.hold(&class.name),
            AnyNodeRef::Parameter(parameter) => self.hold(&parameter.name),
            AnyNodeRef::StmtGlobal(global) => global.names.iter().any(|name| self.hold(name)),
            AnyNodeRef::StmtNonlocal(outer) => outer.names.iter().any(|name| self.hold(name)),
            AnyNodeRef::ExceptHandlerExceptHandler(handler) => named(&handler.name),
            AnyNodeRef::PatternMatchAs(pattern) => named(&pattern.name),
            AnyNodeRef::PatternMatchStar(pattern) => named(&pattern.name),
            AnyNodeRef::PatternMatchMapping(pattern) => named(&pattern.rest),
            AnyNodeRef::TypeParamTypeVar(parameter) => self.hold(&parameter.name),
            AnyNodeRef::TypeParamTypeVarTuple(parameter) => self.hold(&parameter.name),
            AnyNodeRef::TypeParamParamSpec(parameter) => self.hold(&parameter.name),
            _ => false,
        }
    }
}

impl<'a> SourceOrderVisitor<'a> for Bindings<'_> {
    fn enter_node(&mut self, node: AnyNodeRef<'a>) -> TraversalSignal {
        self.found = self.found || self.hides(node);
        if self.found {
            TraversalSignal::Skip
        } else {
            TraversalSignal::Traverse
        }
    }
}

fn hides_names(script: &PythonScript) -> bool {
    if script.masks.is_empty() {
        return false;
    }
    let parsed = parse_unchecked(&script.text, ParseOptions::from(PySourceType::Python));
    let is_glued = |name: &str| {
        let mask = script
            .masks
            .iter()
            .find(|mask| name.contains(mask.as_str()));
        mask.is_some_and(|mask| mask != name)
    };
    let names = parsed
        .tokens()
        .iter()
        .filter(|token| token.kind() == TokenKind::Identifier);
    let mut texts = names.filter_map(|token| {
        let range = token.range();
        script
            .text
            .get(range.start().to_usize()..range.end().to_usize())
    });
    let mut bindings = Bindings {
        masks: &script.masks,
        found: texts.any(is_glued),
    };
    bindings.visit_mod(parsed.syntax());
    bindings.found
}

fn issues(script: &PythonScript) -> Vec<PythonIssue> {
    let source = SourceKind::Python {
        code: script.text.to_string(),
        is_stub: false,
    };
    let result = lint_only(
        Path::new("step.py"),
        None,
        &SETTINGS,
        Noqa::Enabled,
        &source,
        PySourceType::Python,
        ParseSource::None,
    );
    let index = LineIndex::new(&script.text);
    let hides_names = hides_names(script);
    let is_masked = |text: &str| script.masks.iter().any(|mask| text.contains(mask.as_str()));
    result
        .diagnostics
        .iter()
        .filter(|found| script.masks.is_empty() || !found.is_invalid_syntax())
        .filter(|found| !hides_names || !NAMES.contains(&found.secondary_code_or_id()))
        .filter_map(|found| {
            let range = found.range()?;
            let start = range.start().to_usize();
            let text = script.text.get(start..range.end().to_usize());
            if text.is_some_and(is_masked) || is_masked(found.headline_message()) {
                return None;
            }
            let (line, column) = index.position(&script.text, start);
            Some(PythonIssue {
                code: found.secondary_code_or_id().to_owned(),
                line,
                column,
                message: found.headline_message().to_owned(),
            })
        })
        .collect()
}

fn check_one(script: &PythonScript) -> Result<Vec<PythonIssue>, String> {
    if script.text.len() > MAX_LENGTH {
        return Err("it is too large".to_owned());
    }
    if depth::is_too_deep(
        &script.text,
        depth::Syntax::Python,
        crate::nesting::fmt_levels(),
    ) {
        return Err("it is nested too deeply".to_owned());
    }
    Ok(issues(script))
}

pub(super) fn check(scripts: &[&PythonScript]) -> Vec<Result<Vec<PythonIssue>, String>> {
    let lengths = scripts.iter().map(|script| script.text.len());
    let Some(longest) = lengths.max() else {
        return Vec::new();
    };
    let work = || scripts.iter().map(|script| check_one(script)).collect();
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK + STACK_PER_BYTE * longest.min(MAX_LENGTH))
            .spawn_scoped(scope, rasp_crash::carried(work))
            .map_err(|error| error.to_string())
            .and_then(|thread| thread.join().map_err(|_| "the check panicked".to_owned()))
            .unwrap_or_else(|reason| vec![Err(reason); scripts.len()])
    })
}
