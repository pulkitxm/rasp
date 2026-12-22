mod ast;
mod config;
mod cursor;
mod json;
mod licenses;
mod mounts;
mod pairs;
mod parser;
mod pragma;
mod rules;
mod script;
mod scripts;
mod stage;

pub use config::{Config, Environment, LabelType, Locations, Threshold};

use crate::shell::{Issue, Script, ShellLinter};
use crate::{Finding, Severity};
use ast::Dockerfile;
use pragma::Pragma;
use rules::catalog;
use std::collections::BTreeMap;

const UNREAD_COMMANDS: &str =
    "the commands of this RUN take too much work to read, so they were not checked";
const UNREAD_SCRIPT: &str = "the script of this RUN was not checked, because the RUN instructions and variables of this file are too many";

#[derive(Debug, Clone)]
pub struct Analysis {
    findings: Vec<Finding>,
    scripts: Vec<Script>,
    lines: Vec<usize>,
    filter: Filter,
}

#[derive(Debug, Clone, Default)]
struct Filter {
    everywhere: Vec<String>,
    below: BTreeMap<usize, Vec<String>>,
    overrides: Config,
}

pub fn lint(text: &str, config: &Config, shell: &dyn ShellLinter) -> Result<Vec<Finding>, String> {
    let analysis = analyse(text, config);
    let issues = shell.lint(analysis.scripts())?;
    Ok(analysis.finish(&issues))
}

#[must_use]
pub fn analyse(text: &str, config: &Config) -> Analysis {
    match parser::parse(text) {
        Ok(file) => analyse_file(&file, config),
        Err(error) => Analysis {
            findings: vec![syntax_finding(error)],
            scripts: Vec::new(),
            lines: Vec::new(),
            filter: Filter::default(),
        },
    }
}

fn syntax_finding(error: parser::SyntaxError) -> Finding {
    let (rule, severity, message) = catalog::entry(catalog::SYNTAX);
    Finding {
        rule: String::from(rule),
        severity,
        line: error.line,
        column: error.column,
        end_column: error.column,
        message: String::from(message),
    }
}

fn analyse_file(file: &Dockerfile, config: &Config) -> Analysis {
    let stages = stage::stages(file);
    let runs = rules::run_steps(file, &stages);
    let sources = rules::Sources {
        file,
        stages: &stages,
        runs: &runs,
        config,
    };
    let filter = Filter::new(file, config);
    let mut reports = rules::check(&sources);
    reports.extend(ignore_comments(file));
    let mut findings: Vec<Finding> = reports
        .into_iter()
        .filter_map(|(rule, line)| filter.known(rule, line))
        .collect();
    findings.extend(
        runs.iter()
            .filter(|run| run.commands.unread)
            .filter_map(|run| {
                filter.finding(
                    catalog::SYNTAX,
                    Severity::Warning,
                    run.line,
                    UNREAD_COMMANDS,
                )
            }),
    );
    let (known, skipped) = scripts::scripts(&sources);
    findings.extend(skipped.into_iter().filter_map(|line| {
        filter.finding(catalog::SYNTAX, Severity::Warning, line, UNREAD_SCRIPT)
    }));
    findings.sort_by(|left, right| (left.line, &left.rule).cmp(&(right.line, &right.rule)));
    let (lines, scripts) = known.into_iter().unzip();
    Analysis {
        findings,
        scripts,
        lines,
        filter,
    }
}

fn ignore_comments(file: &Dockerfile) -> impl Iterator<Item = (&'static str, usize)> + '_ {
    file.comments
        .iter()
        .filter(|comment| matches!(pragma::parse(&comment.text), Some(Pragma::Ignore(_))))
        .map(|comment| ("DL1001", comment.line))
}

impl Filter {
    fn new(file: &Dockerfile, config: &Config) -> Self {
        let mut filter = Self {
            everywhere: config.ignored.clone(),
            below: BTreeMap::new(),
            overrides: config.clone(),
        };
        if config.disable_ignore_pragma {
            return filter;
        }
        for comment in &file.comments {
            match pragma::parse(&comment.text) {
                Some(Pragma::Ignore(rules)) => {
                    let _ = filter.below.insert(comment.line, rules);
                }
                Some(Pragma::GlobalIgnore(rules)) => filter.everywhere.extend(rules),
                Some(Pragma::Shell(_)) | None => {}
            }
        }
        filter
    }

    fn known(&self, rule: &str, line: usize) -> Option<Finding> {
        let (name, severity, message) = catalog::entry(rule);
        let chosen = self.overrides.severity_override(name);
        if chosen.is_none() && catalog::OPTIONAL.contains(&name) {
            return None;
        }
        self.finding(name, chosen.unwrap_or(severity), line, message)
    }

    fn finding(
        &self,
        rule: &str,
        severity: Severity,
        line: usize,
        message: &str,
    ) -> Option<Finding> {
        let ignored = self.everywhere.iter().any(|name| name == rule)
            || line
                .checked_sub(1)
                .and_then(|above| self.below.get(&above))
                .is_some_and(|rules| rules.iter().any(|name| name == rule));
        (!ignored).then(|| Finding {
            rule: String::from(rule),
            severity,
            line,
            column: 1,
            end_column: 1,
            message: String::from(message),
        })
    }
}

impl Analysis {
    #[must_use]
    pub fn scripts(&self) -> &[Script] {
        &self.scripts
    }

    pub fn script_lines(&self) -> impl Iterator<Item = usize> {
        self.lines.iter().copied()
    }

    #[must_use]
    pub fn finish(mut self, issues: &[Vec<Issue>]) -> Vec<Finding> {
        let shell = self.lines.iter().zip(&self.scripts).zip(issues).filter_map(
            |((&line, script), issues)| self.filter.shell_finding(line, script, issues),
        );
        let shell: Vec<Finding> = shell.collect();
        self.findings.extend(shell);
        self.findings.sort_by(|left, right| {
            (left.line, left.column, &left.rule).cmp(&(right.line, right.column, &right.rule))
        });
        self.findings
    }
}

impl Filter {
    fn shell_finding(&self, line: usize, script: &Script, issues: &[Issue]) -> Option<Finding> {
        let last = issues
            .iter()
            .filter(|issue| !script.excluded.contains(&issue.code))
            .max_by_key(|issue| (issue.line, issue.column))?;
        let rule = format!("SC{}", last.code);
        let severity = self
            .overrides
            .severity_override(&rule)
            .unwrap_or(last.severity);
        self.finding(&rule, severity, line, &last.message)
    }
}
