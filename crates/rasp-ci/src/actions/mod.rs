mod ast;
mod budget;
mod cron;
mod decode;
mod expr;
mod glob;
mod go;
mod go_regex;
mod metadata;
mod parse;
mod project;
mod report;
mod rules;
mod scanner;
pub(crate) mod yaml;

use std::path::Path;

use unicode_width::UnicodeWidthChar;

pub use metadata::Input;
pub use project::{Project, Settings};

use crate::shell::{Issue, PythonIssue, PythonScript, Script, ShellLinter};
use crate::{Checked, Finding, Severity, Unchecked};
use budget::Budget;
use report::Report;
use rules::Scripts;
use yaml::YamlError;

#[derive(Debug)]
pub struct Analysis {
    reports: Vec<Report>,
    embedded: Scripts,
    ignored: Vec<regex::Regex>,
    inputs: Vec<Input>,
    budget: Budget,
    parsed: bool,
}

fn yaml_report(error: &YamlError) -> Report {
    Report {
        line: error.line,
        column: error.column,
        message: format!("could not parse as YAML: {}", error.message),
        rule: "syntax-check",
    }
}

#[must_use]
pub fn analyze(
    source: &[u8],
    path: &Path,
    shown_path: &str,
    project: Option<&Project>,
) -> Analysis {
    let config = project.and_then(|project| project.config.as_ref());
    let ignored = config
        .map_or_default(|config| config.ignore_patterns(shown_path))
        .into_iter()
        .cloned()
        .collect();
    let path = dunce::simplified(path);
    let mut embedded = Scripts::default();
    let budget = Budget::new(source.len());
    let mut inputs = Vec::new();
    let checked = yaml::load(source)
        .and_then(|document| parse::parse(document, &budget))
        .map(|parsed| {
            let mut reports = parsed.reports;
            let outcome = rules::run(&parsed.workflow, path, project, &mut embedded, &budget);
            reports.extend(outcome.reports);
            inputs = outcome.inputs;
            reports
        });
    if checked
        .as_ref()
        .is_err_and(|error| *error == yaml::too_deep())
    {
        budget.note_depth();
    }
    Analysis {
        parsed: checked.is_ok(),
        reports: checked.unwrap_or_else(|error| vec![yaml_report(&error)]),
        budget,
        embedded,
        ignored,
        inputs,
    }
}

fn read_named(root: &Path, path: &Path) -> std::io::Result<Vec<u8>> {
    read(path).inspect_err(|error| {
        if path.starts_with(project::clean(root))
            && std::fs::metadata(path).map_or(true, |data| data.is_file())
        {
            rasp_write::name(path, error);
        }
    })
}

fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let kind = std::fs::metadata(path)?.file_type();
    if !kind.is_file() && !kind.is_dir() {
        return Err(std::io::Error::other("it is not a regular file"));
    }
    rasp_write::read(path)
}

fn width(text: &str) -> usize {
    text.chars().filter_map(UnicodeWidthChar::width).sum()
}

#[derive(Default)]
struct Columns<'a> {
    number: usize,
    line: Option<&'a str>,
    start: usize,
    before: usize,
    word: Option<(usize, usize)>,
}

impl<'a> Columns<'a> {
    fn end(&mut self, lines: &[&'a str], report: &Report) -> usize {
        if report.line != self.number {
            let index = report.line.checked_sub(1);
            *self = Self {
                number: report.line,
                line: index.and_then(|index| lines.get(index)).copied(),
                ..Self::default()
            };
        }
        self.end_in_line(report.column).unwrap_or(report.column)
    }

    fn end_in_line(&mut self, column: usize) -> Option<usize> {
        let start = column.checked_sub(1)?;
        let line = self.line.filter(|line| start <= line.len())?;
        let (floor, ceil) = (
            line.floor_char_boundary(start),
            line.ceil_char_boundary(start),
        );
        self.before += width(line.get(self.start..floor)?);
        self.start = floor;
        let cut = if floor == ceil {
            0
        } else {
            width(line.get(floor..ceil)?)
        };
        let (_, total) = match self.word {
            Some(word) if word.0 >= ceil => word,
            _ => {
                let rest = line.get(ceil..)?;
                let word = rest.split([' ', '\t', '\r']).next().unwrap_or_default();
                *self
                    .word
                    .insert((ceil + word.len(), self.before + cut + width(word)))
            }
        };
        let word = ceil - start + total - (self.before + cut);
        Some(self.before + word.max(1))
    }
}

impl Analysis {
    #[must_use]
    pub fn inputs(&self) -> &[Input] {
        &self.inputs
    }

    #[must_use]
    pub fn scripts(&self) -> &[Script] {
        &self.embedded.shell.scripts
    }

    pub fn script_lines(&self) -> impl Iterator<Item = usize> {
        self.embedded.shell.positions.iter().map(|pos| pos.line)
    }

    #[must_use]
    pub fn python_scripts(&self) -> &[PythonScript] {
        &self.embedded.python.scripts
    }

    pub fn python_script_lines(&self) -> impl Iterator<Item = usize> {
        self.embedded.python.positions.iter().map(|pos| pos.line)
    }

    #[must_use]
    pub fn finish(
        mut self,
        source: &[u8],
        issues: &[Vec<Issue>],
        python: &[Vec<PythonIssue>],
    ) -> Checked {
        self.reports
            .extend(self.embedded.shell.reports(issues, &self.budget));
        self.reports
            .extend(self.embedded.python.reports(python, &self.budget));
        self.reports.retain(|report| {
            !self.parsed || !self.ignored.iter().any(|re| re.is_match(&report.message))
        });
        let limits = [
            (self.budget.is_spent(), Unchecked::Workflow),
            (self.budget.is_too_deep(), Unchecked::Nesting),
        ];
        let unchecked = limits
            .into_iter()
            .filter_map(|(passed, limit)| passed.then_some(limit))
            .collect();
        self.reports
            .sort_by(|a, b| (a.line, a.column, &a.message).cmp(&(b.line, b.column, &b.message)));
        self.reports
            .dedup_by(|a, b| (a.line, a.column, &a.message) == (b.line, b.column, &b.message));
        let source = String::from_utf8_lossy(source);
        let lines: Vec<&str> = source.lines().collect();
        let mut columns = Columns::default();
        let findings = self
            .reports
            .into_iter()
            .map(|report| Finding {
                rule: report.rule.to_owned(),
                severity: Severity::Error,
                line: report.line,
                column: report.column,
                end_column: columns.end(&lines, &report),
                message: report.message,
            })
            .collect();
        Checked {
            findings,
            unchecked,
        }
    }
}

pub fn lint(
    source: &[u8],
    path: &Path,
    shown_path: &str,
    project: Option<&Project>,
    shell: &dyn ShellLinter,
) -> Result<Checked, String> {
    let analysis = analyze(source, path, shown_path, project);
    let issues = shell.lint(analysis.scripts())?;
    Ok(analysis.finish(source, &issues, &[]))
}
