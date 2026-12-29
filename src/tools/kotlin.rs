use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Result, anyhow};
use rasp_kotlin::{Config, ConfigFailure, Failure, Limit, Loader};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{Corrected, FileFailure, Fixed, Found};
use crate::child::{Limits, Stopped};
use crate::diagnostic::Severity;
use crate::fmt::discover::ConfigError;

const ENGINE: &str = super::Linter::Ktlint.tool();

const FIXED_TOGETHER: usize = 1024;

static LOADER: LazyLock<Loader> = LazyLock::new(Loader::new);

pub(crate) fn is_kotlin(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext == "kt" || ext == "kts")
}

fn load(path: &Path) -> Result<Config, ConfigFailure> {
    let overrides = super::project_formatter::ktlint_overrides(path);
    let mut config = LOADER.load(path)?.overridden_by(overrides);
    let (time, memory) = Limits::per_file(1).bounds();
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
    super::project_formatter::kotlin_by_ktlint(path)?;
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
    let mut left = Vec::new();
    let corrections = files.chunks(FIXED_TOGETHER).flat_map(|files| {
        let results: Vec<Result<Option<Corrected>>> =
            files.par_iter().map(|path| corrected(path)).collect();
        let mut made = Vec::new();
        for (path, result) in files.iter().zip(results) {
            match result {
                Ok(file) => made.extend(file),
                Err(error) => left.push((crate::engine::relative(root, path), error)),
            }
        }
        made
    });
    let mut fixed = Fixed::default();
    fixed.save_together(corrections, files);
    let mut belongs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (rel, error) in left {
        if let Some(reason) = error.downcast_ref::<crate::fmt::LeftAlone>() {
            _ = belongs.entry(reason.to_string()).or_default().insert(rel);
        } else if error.is::<Stopped>() {
            fixed.fail(error.context(rel));
        } else {
            fixed.note(format!("Kotlin fixes left {rel} as it was: {error}"));
        }
    }
    for (reason, files) in belongs {
        let files = super::project_formatter::and_more(&files);
        fixed.note(format!("Kotlin fixes left {files} as it was: {reason}"));
    }
    fixed
}

fn correctable(path: &Path, text: &str, config: &Config) -> usize {
    let (findings, _) = rasp_kotlin::lint(text, &path.to_string_lossy(), config);
    findings.iter().filter(|finding| finding.fixable).count()
}

fn corrected(path: &Path) -> Result<Option<Corrected>> {
    super::project_formatter::kotlin_by_ktlint(path)?;
    let (Some(text), Ok(config)) = (rasp_write::own_utf8(path), load(path)) else {
        return Ok(None);
    };
    let Some(_working) = rasp_crash::working(ENGINE, path) else {
        return Ok(None);
    };
    match rasp_kotlin::format(&text, &path.to_string_lossy(), &config) {
        Ok(updated) => Ok(Some(Corrected {
            path: path.to_path_buf(),
            problems: if updated == text {
                0
            } else {
                correctable(path, &text, &config)
            },
            before: text.into_bytes(),
            after: updated.into_bytes(),
        })),
        Err(failure) if failure.is_syntax_error() => Ok(None),
        Err(failure) => Err(reason(failure)),
    }
}

fn found(path: &str, line: usize, column: usize, rule: &str, message: String) -> Found {
    Found {
        rule: format!("ktlint/{}", rule.replace(':', "/")).into(),
        severity: Severity::Error,
        path: path.into(),
        line: line.max(1),
        column: column.max(1),
        end_line: line.max(1),
        end_column: column.max(1),
        has_fix: message.ends_with("(can be auto-corrected)"),
        message: message.into(),
        fixes: Vec::new(),
    }
}

fn lint_file(root: &Path, path: &Path) -> Result<(Vec<Found>, Option<anyhow::Error>)> {
    let rel = crate::engine::relative(root, path);
    let text = rasp_write::read_to_string(path)?;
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
    let results: Vec<(Vec<Found>, Option<FileFailure>)> = files
        .par_iter()
        .map(|path| {
            let rel = crate::engine::relative(root, path);
            if let Some(left_out) = FileFailure::left_out(ENGINE, path, &rel) {
                return (Vec::new(), Some(left_out));
            }
            let _working = rasp_crash::working(ENGINE, path);
            let (found, failure) =
                lint_file(root, path).unwrap_or_else(|error| (Vec::new(), Some(error)));
            (
                found,
                failure.map(|error| FileFailure::new(ENGINE, &rel, &error)),
            )
        })
        .collect();
    let mut linted = Linted::default();
    for (found, failure) in results {
        linted.found.extend(found);
        linted.failed.extend(failure);
    }
    linted
}
