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

static SETTINGS: LazyLock<LinterSettings> = LazyLock::new(|| LinterSettings {
    rules: RuleSelector::Linter(Origin::Pyflakes).all_rules().collect(),
    ..LinterSettings::default()
});

fn is_mask(message: &str) -> bool {
    message
        .split('`')
        .nth(1)
        .is_some_and(|name| !name.is_empty() && name.bytes().all(|byte| byte == b'_'))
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
    result
        .diagnostics
        .iter()
        .filter(|found| !script.masked || !found.is_invalid_syntax())
        .filter_map(|found| {
            let start = found.range()?.start().to_usize();
            let (line, column) = index.position(&script.text, start);
            Some(PythonIssue {
                code: found.secondary_code_or_id().to_owned(),
                line,
                column,
                message: found.headline_message().to_owned(),
            })
        })
        .filter(|issue| !script.masked || !is_mask(&issue.message))
        .collect()
}

pub(super) fn check(scripts: &[PythonScript]) -> Vec<Vec<PythonIssue>> {
    scripts.iter().map(issues).collect()
}
