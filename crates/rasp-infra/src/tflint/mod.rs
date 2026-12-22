mod annotation;
mod config;
mod eval;
mod expression;
mod functions;
mod json;
mod json_reader;
mod module;
mod rules;
mod source;
mod types;
mod value;

use std::path::{Path, PathBuf};

use config::Config;
pub use module::normal;
use module::{Calls, Module};

use crate::Error;

const ERROR: &str = "error";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Notice,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Finding {
    pub path: String,
    pub rule: &'static str,
    pub severity: Severity,
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub notices: Vec<String>,
}

fn nowhere(message: String) -> Finding {
    Finding {
        path: String::new(),
        rule: ERROR,
        severity: Severity::Error,
        line: 1,
        column: 1,
        end_line: 1,
        end_column: 1,
        message,
    }
}

#[must_use]
pub fn modules(root: &Path) -> Vec<PathBuf> {
    let mut found = vec![PathBuf::new()];
    let mut at = 0;
    while let Some(dir) = found.get(at).cloned() {
        at += 1;
        let mut inner: Vec<PathBuf> = std::fs::read_dir(root.join(&dir))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
            .map(|entry| dir.join(entry.file_name()))
            .collect();
        inner.sort();
        found.extend(inner);
    }
    found
}

pub fn lint(
    root: &Path,
    modules: &[PathBuf],
    config: Option<(&Path, &str)>,
) -> Result<Report, Error> {
    let shared = config
        .map(|(path, text)| Config::read(path, text))
        .transpose()?;
    let mut report = Report::default();
    for dir in modules {
        let dir = module::normal(dir);
        let own = match &shared {
            Some(_) => None,
            None => match local_config(root, &dir) {
                Ok(config) => Some(config),
                Err(finding) => {
                    report.findings.push(finding);
                    continue;
                }
            },
        };
        let config = own.as_ref().or(shared.as_ref());
        if let Some(config) = config {
            note(config, &mut report.notices);
            report.findings.extend(inspect(root, &dir, config));
        }
    }
    Ok(report)
}

fn local_config(root: &Path, dir: &Path) -> Result<Config, Finding> {
    for name in [".tflint.hcl", ".tflint.json"] {
        let path = dir.join(name);
        let Ok(text) = std::fs::read_to_string(root.join(&path)) else {
            continue;
        };
        return Config::read(&path, &text).map_err(|error| Finding {
            path: path.display().to_string().replace('\\', "/"),
            line: error.line,
            column: error.column,
            end_line: error.line,
            end_column: error.column,
            ..nowhere(error.message)
        });
    }
    Ok(Config::default())
}

fn note(config: &Config, notices: &mut Vec<String>) {
    let plugins = config
        .plugins
        .iter()
        .map(|name| format!("the rules of the tflint plugin `{name}` are not run"));
    let rules = config
        .unknown_rules()
        .into_iter()
        .map(|name| format!("the tflint rule `{name}` is not run"));
    for notice in plugins.chain(rules) {
        if !notices.contains(&notice) {
            notices.push(notice);
        }
    }
}

fn inspect(root: &Path, dir: &Path, config: &Config) -> Vec<Finding> {
    let mut findings = check(root, dir, config).unwrap_or_else(|errors| errors);
    findings.sort_by(|a, b| {
        (&a.path, a.line, a.column, a.rule).cmp(&(&b.path, b.line, b.column, b.rule))
    });
    findings.dedup();
    findings
}

fn check(root: &Path, dir: &Path, config: &Config) -> Result<Vec<Finding>, Vec<Finding>> {
    let sources = module::sources(root, dir)?;
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let files = module::parse(&sources)?;
    let module = Module::new(&files);
    let fail = |errors: Vec<Finding>| {
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    };
    fail(module.check())?;
    let annotations = module::annotations(&files)?;
    let given = module::given(root, dir, config, &module)?;
    let scope = module.scope(&given, root.join(dir), ".".to_owned());
    let mut calls = Calls {
        root,
        follow: config.calls,
        active: vec![dir.to_path_buf()],
    };
    fail(calls.check(&module, &scope))?;
    fail(module.check_versions(&scope))?;
    let directory = dir.display().to_string().replace('\\', "/");
    let mut findings = rules::run(&module, config, &scope, &directory);
    findings.retain(|finding| {
        !config.is_ignorable(finding.rule)
            || !files.iter().zip(&annotations).any(|(file, annotations)| {
                file.source.path == finding.path && annotations.ignores(finding)
            })
    });
    Ok(findings)
}
