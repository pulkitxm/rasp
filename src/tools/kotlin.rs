use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Result, anyhow};
use rasp_kotlin::{Config, ConfigFailure, Failure, Limit, Loader};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{FileFailure, Found};
use crate::child::Limits;
use crate::diagnostic::Severity;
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

fn stopped(failure: &Failure) -> Option<anyhow::Error> {
    let limits = Limits::per_file(1);
    failure.limit.map(|limit| match limit {
        Limit::Time => limits.timed_out(Path::new("ktlint")),
        Limit::Memory => limits.out_of_memory("ktlint"),
    })
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    if !super::project_formatter::formats_kotlin(path) {
        return Ok(text.to_owned());
    }
    let config = load(path).map_err(|error| ConfigError::new(error.path, error.message))?;
    rasp_kotlin::format(text, &path.to_string_lossy(), &config).map_err(|failure| {
        stopped(&failure).unwrap_or_else(|| {
            anyhow!(
                "ktlint formatting left {} as it was: {}",
                path.display(),
                failure.message
            )
        })
    })
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> (usize, Vec<String>) {
    let results: Vec<Result<bool, String>> = files.par_iter().map(|path| fix_file(path)).collect();
    let fixed = results.iter().filter(|result| **result == Ok(true)).count();
    let refused = files.iter().zip(results).filter_map(|(path, result)| {
        result.err().map(|reason| {
            let path = crate::engine::relative(root, path);
            format!("Kotlin fixes left {path} as it was: {reason}")
        })
    });
    (fixed, refused.collect())
}

fn fix_file(path: &Path) -> Result<bool, String> {
    if !super::project_formatter::formats_kotlin(path) {
        return Ok(false);
    }
    let (Ok(text), Ok(config)) = (std::fs::read_to_string(path), load(path)) else {
        return Ok(false);
    };
    match rasp_kotlin::format(&text, &path.to_string_lossy(), &config) {
        Ok(updated) if updated == text => Ok(false),
        Ok(updated) => match crate::write::replace(path, updated.as_bytes()) {
            Ok(()) => Ok(true),
            Err(error) => Err(error.to_string()),
        },
        Err(failure) if failure.line > 0 || failure.limit.is_some() => Ok(false),
        Err(failure) => Err(failure.message),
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

fn lint_file(root: &Path, path: &Path) -> Result<Vec<Found>> {
    let rel = crate::engine::relative(root, path);
    let text = std::fs::read_to_string(path)?;
    let config = load(path)?;
    let (findings, failure) = rasp_kotlin::lint(&text, &path.to_string_lossy(), &config);
    if let Some(error) = failure.as_ref().and_then(stopped) {
        return Err(error);
    }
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
    let failure = failure
        .into_iter()
        .map(|failure| found(&rel, failure.line, failure.column, "", failure.message));
    Ok(findings.chain(failure).collect())
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Linted {
    let results: Vec<Result<Vec<Found>, FileFailure>> = files
        .par_iter()
        .map(|path| {
            lint_file(root, path).map_err(|error| FileFailure {
                tool: "ktlint",
                path: crate::engine::relative(root, path),
                reason: error.to_string(),
            })
        })
        .collect();
    let mut linted = Linted::default();
    for result in results {
        match result {
            Ok(found) => linted.found.extend(found),
            Err(failure) => linted.failed.push(failure),
        }
    }
    linted
}
