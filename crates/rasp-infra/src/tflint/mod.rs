mod annotation;
mod config;
mod eval;
mod expression;
mod functions;
mod json;
mod json_reader;
mod module;
mod own;
mod pool;
mod rules;
mod source;
mod types;
mod value;

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use annotation::Annotations;
use config::Config;
use module::{Calls, Store};
pub use module::{is_partial, normal};
pub use own::{Outline, Project, UNUSED_MODULE, UNUSED_OUTPUT, called_outside, is_helper};
use pool::Pool;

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
    pub cut: Option<Box<Cut>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cut {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unchecked {
    pub dir: String,
    pub cause: Finding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    pub name: String,
    pub config: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub notices: Vec<String>,
    pub unchecked: Vec<Unchecked>,
    pub plugins: Vec<Plugin>,
}

#[must_use]
pub fn has_rule(name: &str) -> bool {
    rules::RULES.iter().any(|rule| rule.name == name)
}

fn slashed(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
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
        cut: None,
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
    Project::new(root).lint(modules, config)
}

fn lint_in(
    project: &Project,
    modules: &[PathBuf],
    config: Option<(&Path, &str)>,
) -> Result<Report, Error> {
    let root = project.root();
    let shared = config
        .map(|(path, text)| {
            let shown = slashed(path.strip_prefix(root).unwrap_or(path));
            Config::read(path, text).map(|config| (shown, config))
        })
        .transpose()?;
    let mut report = Report::default();
    for dir in modules {
        let dir = normal(dir);
        let own = match &shared {
            Some(_) => None,
            None => match local_config(root, &dir) {
                Ok(config) => Some(config),
                Err(finding) => {
                    report.unchecked.push(Unchecked {
                        dir: slashed(&dir),
                        cause: finding.clone(),
                    });
                    report.findings.push(finding);
                    continue;
                }
            },
        };
        if let Some((shown, config)) = own.as_ref().or(shared.as_ref()) {
            note(shown, config, &mut report);
            inspect(project, &dir, (shown, config), &mut report);
        }
    }
    Ok(report)
}

fn local_config(root: &Path, dir: &Path) -> Result<(String, Config), Finding> {
    for name in [".tflint.hcl", ".tflint.json"] {
        let path = dir.join(name);
        let shown = slashed(&path);
        let text = match std::fs::read(root.join(&path)) {
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(Finding {
                    path: shown,
                    ..nowhere(format!("the file cannot be read: {error}"))
                });
            }
            Ok(bytes) => source::decode(&shown, bytes)?,
        };
        return match Config::read(&path, &text) {
            Ok(config) => Ok((shown, config)),
            Err(error) => Err(Finding {
                path: shown,
                line: error.line,
                column: error.column,
                end_line: error.line,
                end_column: error.column,
                ..nowhere(error.message)
            }),
        };
    }
    Ok((String::new(), Config::default()))
}

fn note(shown: &str, config: &Config, report: &mut Report) {
    for name in &config.plugins {
        let plugin = Plugin {
            name: name.clone(),
            config: shown.to_owned(),
        };
        if !report.plugins.contains(&plugin) {
            report.plugins.push(plugin);
        }
    }
    if !config.plugins.is_empty() {
        return;
    }
    for (name, line, column) in &config.unknown {
        let finding = Finding {
            path: shown.to_owned(),
            line: *line,
            column: *column,
            end_line: *line,
            end_column: *column,
            ..nowhere(format!(
                "the rule `{name}` does not exist, and no plugin that could have it is enabled"
            ))
        };
        if !report.findings.contains(&finding) {
            report.findings.push(finding);
        }
    }
}

fn inspect(project: &Project, dir: &Path, (shown, config): (&str, &Config), report: &mut Report) {
    let checked = check(project, dir, config).map_err(|mut errors| {
        for error in &mut errors {
            if error.path.is_empty() {
                shown.clone_into(&mut error.path);
            }
        }
        report
            .unchecked
            .extend(errors.first().map(|cause| Unchecked {
                dir: slashed(dir),
                cause: cause.clone(),
            }));
        errors
    });
    let mut findings = checked.unwrap_or_else(|errors| errors);
    findings.sort_by(|a, b| {
        (&a.path, a.line, a.column, a.rule).cmp(&(&b.path, b.line, b.column, b.rule))
    });
    findings.dedup();
    report.findings.append(&mut findings);
}

fn check(project: &Project, dir: &Path, config: &Config) -> Result<Vec<Finding>, Vec<Finding>> {
    let root = project.root();
    let (sources, files, modules) = (Pool::default(), Pool::default(), Pool::default());
    let store = Store {
        sources: &sources,
        files: &files,
        modules: &modules,
    };
    let module = store.load(root, dir)?;
    let files = module.files;
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let fail = |errors: Vec<Finding>| {
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    };
    let annotations = module::annotations(files)?;
    let given = module::given(root, dir, config, module)?;
    let scope = module.scope(&given, root.join(dir), ".".to_owned());
    let calls = Calls::new(root, config.calls, store, dir);
    let loaded = calls.run(module, &scope)?;
    fail(module.check_versions(&scope))?;
    let directory = slashed(dir);
    let mut findings = rules::run(module, config, &scope, &directory);
    findings.extend(own::run(project, module, dir, &loaded));
    let annotations: HashMap<&str, &Annotations> = files
        .iter()
        .map(|file| file.source.path.as_str())
        .zip(&annotations)
        .collect();
    findings.retain(|finding| {
        let ignored = annotations.get(finding.path.as_str());
        !config.is_ignorable(finding.rule) || !ignored.is_some_and(|known| known.ignores(finding))
    });
    findings.extend(module.check_names());
    findings.extend(rules::check_sources(module));
    own::cuts(project, module, dir, &mut findings);
    Ok(findings)
}
