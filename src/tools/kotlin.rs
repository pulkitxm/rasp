use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use rasp_kotlin::Loader;
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;

pub(crate) fn is_kotlin(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext == "kt" || ext == "kts")
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    if !super::project_formatter::formats_kotlin(path) {
        return Ok(text.to_owned());
    }
    let config = Loader::new().load(path).map_err(|error| anyhow!(error))?;
    rasp_kotlin::format(text, &path.to_string_lossy(), &config).map_err(|failure| {
        anyhow!(
            "ktlint formatting left {} as it was: {}",
            path.display(),
            failure.message
        )
    })
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Result<(usize, Vec<String>)> {
    let loader = Loader::new();
    let results: Vec<(bool, Option<String>)> = files
        .par_iter()
        .map(|path| fix_file(&loader, root, path))
        .collect::<Result<_>>()?;
    let fixed = results.iter().filter(|(changed, _)| *changed).count();
    let refused = results.into_iter().filter_map(|(_, refused)| refused);
    Ok((fixed, refused.collect()))
}

fn fix_file(loader: &Loader, root: &Path, path: &Path) -> Result<(bool, Option<String>)> {
    if !super::project_formatter::formats_kotlin(path) {
        return Ok((false, None));
    }
    let text = std::fs::read_to_string(path)?;
    let Ok(config) = loader.load(path) else {
        return Ok((false, None));
    };
    match rasp_kotlin::format(&text, &path.to_string_lossy(), &config) {
        Ok(updated) if updated == text => Ok((false, None)),
        Ok(updated) => {
            crate::write::replace(path, updated.as_bytes())?;
            Ok((true, None))
        }
        Err(failure) if failure.line > 0 => Ok((false, None)),
        Err(failure) => Ok((
            false,
            Some(format!(
                "Kotlin fixes left {} as it was: {}",
                crate::engine::relative(root, path),
                failure.message
            )),
        )),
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

fn lint_file(loader: &Loader, root: &Path, path: &Path) -> Result<Vec<Found>> {
    let rel = crate::engine::relative(root, path);
    let text = std::fs::read_to_string(path)?;
    let config = loader.load(path).map_err(|error| anyhow!(error))?;
    let (findings, failure) = rasp_kotlin::lint(&text, &path.to_string_lossy(), &config);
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
    let loader = Loader::new();
    let results: Vec<Result<Vec<Found>, FileFailure>> = files
        .par_iter()
        .map(|path| {
            lint_file(&loader, root, path).map_err(|error| FileFailure {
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
