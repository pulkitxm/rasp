use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Result, anyhow};
use rasp_kotlin::{Config, ConfigFailure, Failure, Limit, Loader};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{FileFailure, Fixed, Found};
use crate::child::{Limits, Stopped};
use crate::diagnostic::Severity;
use crate::engine::Unsaved;
use crate::fmt::discover::ConfigError;

static LOADER: LazyLock<Loader> = LazyLock::new(Loader::new);

pub(crate) fn is_kotlin(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext == "kt" || ext == "kts")
}

fn load(path: &Path) -> Result<Config, ConfigFailure> {
    let mut config = LOADER.load(path)?;
    let (time, memory) = Limits::per_file(1).within();
    config.limits = rasp_kotlin::Limits { time, memory };
    Ok(config)
}

fn reason(failure: Failure) -> anyhow::Error {
    let limits = Limits::per_file(1);
    match failure.limit {
        Some(Limit::Time) => limits.timed_out(Path::new("ktlint")),
        Some(Limit::Memory) => limits.out_of_memory("ktlint"),
        Some(Limit::Depth) => Stopped::nested_too_deeply("ktlint"),
        None => anyhow!(failure.message),
    }
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    if !super::project_formatter::formats_kotlin(path) {
        return Ok(text.to_owned());
    }
    let config = load(path).map_err(|error| ConfigError::new(error.path, error.message))?;
    rasp_kotlin::format(text, &path.to_string_lossy(), &config).map_err(|failure| {
        if failure.limit.is_some() {
            return reason(failure);
        }
        anyhow!(
            "ktlint formatting left {} as it was: {}",
            path.display(),
            failure.message
        )
    })
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    let results: Vec<Result<bool>> = files.par_iter().map(|path| fix_file(path)).collect();
    let mut fixed = Fixed::default();
    for (path, result) in files.iter().zip(results) {
        let rel = crate::engine::relative(root, path);
        match result {
            Ok(is_changed) => fixed.files += usize::from(is_changed),
            Err(error) if error.is::<Unsaved>() => fixed.fail(error),
            Err(error) if super::hit_a_limit(&error) => fixed.fail(error.context(rel)),
            Err(error) => fixed.note(format!("Kotlin fixes left {rel} as it was: {error}")),
        }
    }
    fixed
}

fn fix_file(path: &Path) -> Result<bool> {
    if !super::project_formatter::formats_kotlin(path) {
        return Ok(false);
    }
    let (Ok(text), Ok(config)) = (std::fs::read_to_string(path), load(path)) else {
        return Ok(false);
    };
    match rasp_kotlin::format(&text, &path.to_string_lossy(), &config) {
        Ok(updated) if updated == text => Ok(false),
        Ok(updated) => {
            crate::engine::overwrite(path, text.as_bytes(), updated.as_bytes())
                .map_err(|error| Unsaved::new(path, error))?;
            Ok(true)
        }
        Err(failure) if failure.is_syntax_error() => Ok(false),
        Err(failure) => Err(reason(failure)),
    }
}

fn found(path: &str, line: usize, column: usize, rule: &str, message: String) -> Found {
    Found {
        rule: format!("ktlint/{}", rule.replace(':', "/")),
        severity: Severity::Error,
        path: path.to_owned(),
        line: line.max(1),
        column: column.max(1),
        end_line: line.max(1),
        end_column: column.max(1),
        message,
        fixes: Vec::new(),
    }
}

fn lint_file(root: &Path, path: &Path) -> Result<(Vec<Found>, Option<anyhow::Error>)> {
    let rel = crate::engine::relative(root, path);
    let text = std::fs::read_to_string(path)?;
    let config = load(path)?;
    let (findings, failure) = rasp_kotlin::lint(&text, &path.to_string_lossy(), &config);
    let (syntax, failure) = match failure {
        Some(failure) if failure.is_syntax_error() => (Some(failure), None),
        failure => (None, failure.map(reason)),
    };
    let findings = findings.into_iter().map(|finding| {
        let fixable = if finding.fixable {
            "can be auto-corrected"
        } else {
            "cannot be auto-corrected"
        };
        found(
            &rel,
            finding.line,
            finding.column,
            finding.rule,
            format!("{} ({fixable})", finding.message),
        )
    });
    let syntax = syntax
        .into_iter()
        .map(|failure| found(&rel, failure.line, failure.column, "", failure.message));
    Ok((findings.chain(syntax).collect(), failure))
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Linted {
    let results: Vec<(Vec<Found>, Option<anyhow::Error>)> = files
        .par_iter()
        .map(|path| lint_file(root, path).unwrap_or_else(|error| (Vec::new(), Some(error))))
        .collect();
    let mut linted = Linted::default();
    for (path, (found, failure)) in files.iter().zip(results) {
        linted.found.extend(found);
        linted.failed.extend(
            failure.map(|error| {
                FileFailure::new("ktlint", &crate::engine::relative(root, path), &error)
            }),
        );
    }
    linted
}
