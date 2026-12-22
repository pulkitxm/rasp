use std::path::Path;

use rasp_ci::Severity;
use rasp_ci::shell::{Dialect, Issue, Script};
use rasp_shell::{Config, LintOptions, Severity as Level};
use rayon::prelude::*;

use super::{FileFailure, shell};

type Checked = (Vec<Vec<Vec<Issue>>>, Vec<FileFailure>);

pub(super) fn check(paths: &[String], files: &[&[Script]], sources_from: Option<&Path>) -> Checked {
    let results: Vec<Result<Vec<Vec<Issue>>, String>> = files
        .par_iter()
        .map(|scripts| {
            scripts
                .iter()
                .map(|script| check_one(script, sources_from))
                .collect()
        })
        .collect();
    let mut issues = Vec::new();
    let mut failed = Vec::new();
    for ((path, scripts), result) in paths.iter().zip(files).zip(results) {
        issues.push(result.unwrap_or_else(|reason| {
            failed.push(FileFailure {
                tool: shell::LINTER,
                path: path.clone(),
                reason,
            });
            vec![Vec::new(); scripts.len()]
        }));
    }
    (issues, failed)
}

fn check_one(script: &Script, sources_from: Option<&Path>) -> Result<Vec<Issue>, String> {
    let excluded: Vec<String> = script.excluded.iter().map(u32::to_string).collect();
    let config = (!excluded.is_empty())
        .then(|| Config::read(&format!("disable=SC{}\n", excluded.join(",SC"))));
    let source = |path: &Path| shell::read(&sources_from?.join(path));
    let options = LintOptions {
        config: config.as_ref(),
        source: Some(&source),
        shell: script.dialect.map(name),
    };
    let findings = rasp_shell::lint(Path::new("-"), &script.text, options)?;
    Ok(findings
        .into_iter()
        .map(|finding| Issue {
            code: finding.code.into(),
            severity: match finding.severity {
                Level::Error => Severity::Error,
                Level::Warning => Severity::Warning,
                Level::Info => Severity::Info,
                Level::Style => Severity::Style,
            },
            line: finding.line,
            column: finding.column,
            message: finding.message,
        })
        .collect())
}

const fn name(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Sh => "sh",
        Dialect::Bash => "bash",
        Dialect::Dash => "dash",
        Dialect::Ksh => "ksh",
    }
}
