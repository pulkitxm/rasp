mod ast;
mod cron;
mod decode;
mod expr;
mod glob;
mod go;
mod metadata;
mod parse;
mod project;
mod report;
mod rules;
mod scanner;
pub(crate) mod yaml;

use std::path::Path;

use unicode_width::UnicodeWidthChar;

pub use project::Project;

use crate::shell::{Issue, Script, ShellLinter};
use crate::{Finding, Severity};
use report::Report;
use rules::shellcheck::Shellcheck;
use yaml::YamlError;

#[derive(Debug)]
pub struct Analysis {
    reports: Vec<Report>,
    shellcheck: Shellcheck,
    ignored: Vec<regex::Regex>,
}

fn yaml_report(error: &YamlError) -> Report {
    Report {
        line: error.line,
        column: error.column,
        message: format!("could not parse as YAML: {}", error.message),
        rule: "syntax-check",
    }
}

pub fn analyze(
    source: &[u8],
    path: &Path,
    shown_path: &str,
    project: Option<&Project>,
) -> Result<Analysis, String> {
    let config = project.and_then(|project| project.config.as_ref());
    let ignored = config
        .map_or_default(|config| config.ignore_patterns(shown_path))
        .into_iter()
        .cloned()
        .collect();
    let mut shellcheck = Shellcheck::default();
    let reports = match yaml::load(source) {
        Err(error) => vec![yaml_report(&error)],
        Ok(document) => {
            let parsed = parse::parse(document)?;
            let mut reports = parsed.reports;
            reports.extend(rules::run(&parsed.workflow, path, project, &mut shellcheck));
            reports
        }
    };
    Ok(Analysis {
        reports,
        shellcheck,
        ignored,
    })
}

fn end_column(source: &str, report: &Report) -> usize {
    let line = report
        .line
        .checked_sub(1)
        .and_then(|index| source.lines().nth(index));
    let parts = report
        .column
        .checked_sub(1)
        .and_then(|start| line?.split_at_checked(start));
    let Some((before, after)) = parts else {
        return report.column;
    };
    let width = |text: &str| {
        text.chars()
            .filter_map(UnicodeWidthChar::width)
            .sum::<usize>()
    };
    let word = after.split([' ', '\t', '\r']).next().unwrap_or_default();
    width(before) + width(word).max(1)
}

impl Analysis {
    #[must_use]
    pub fn scripts(&self) -> &[Script] {
        &self.shellcheck.scripts
    }

    #[must_use]
    pub fn finish(mut self, source: &[u8], issues: &[Vec<Issue>]) -> Vec<Finding> {
        self.reports.extend(self.shellcheck.reports(issues));
        self.reports
            .retain(|report| !self.ignored.iter().any(|re| re.is_match(&report.message)));
        self.reports
            .sort_by(|a, b| (a.line, a.column, &a.message).cmp(&(b.line, b.column, &b.message)));
        self.reports
            .dedup_by(|a, b| (a.line, a.column, &a.message) == (b.line, b.column, &b.message));
        let source = String::from_utf8_lossy(source);
        self.reports
            .into_iter()
            .map(|report| Finding {
                rule: report.rule.to_owned(),
                severity: Severity::Error,
                line: report.line,
                column: report.column,
                end_column: end_column(&source, &report),
                message: report.message,
            })
            .collect()
    }
}

pub fn lint(
    source: &[u8],
    path: &Path,
    shown_path: &str,
    project: Option<&Project>,
    shell: &dyn ShellLinter,
) -> Result<Vec<Finding>, String> {
    let analysis = analyze(source, path, shown_path, project)?;
    let issues = shell.lint(analysis.scripts())?;
    Ok(analysis.finish(source, &issues))
}
