use std::path::Path;
use std::sync::LazyLock;

use rasp_ci::shell::{PythonIssue, PythonScript};
use ruff_linter::RuleSelector;
use ruff_linter::linter::{ParseSource, lint_only};
use ruff_linter::registry::Linter as Origin;
use ruff_linter::settings::LinterSettings;
use ruff_linter::settings::flags::Noqa;
use ruff_linter::source_kind::SourceKind;
use ruff_python_ast::PySourceType;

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

fn hides_names(script: &PythonScript) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    script.masks.iter().any(|mask| {
        script.text.match_indices(mask.as_str()).any(|(start, _)| {
            let (before, rest) = script.text.split_at(start);
            let after = rest.get(mask.len()..).unwrap_or_default();
            let starts_line = before
                .rsplit('\n')
                .next()
                .is_none_or(|l| l.trim().is_empty());
            let ends_line = after.split('\n').next().is_none_or(|l| l.trim().is_empty());
            let glued = before.ends_with(is_name) || after.starts_with(is_name);
            glued || (starts_line && ends_line)
        })
    })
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
    if depth::nesting(&script.text, depth::Syntax::Python) > depth::MAX_NESTING {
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
            .spawn_scoped(scope, work)
            .map_err(|error| error.to_string())
            .and_then(|thread| thread.join().map_err(|_| "the check panicked".to_owned()))
            .unwrap_or_else(|reason| vec![Err(reason); scripts.len()])
    })
}
