use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use self::check::{Checked, Problem, check};
pub(super) use self::config::{Chosen, is_off_unless_named};
pub(crate) use self::config::{IDS, YamlLint};
use super::lint_cache::Linted;
use super::{FileFailure, Found, Linter, begin};
use crate::config::Config;
use crate::diagnostic::{Diagnostic, LineIndex};
use crate::skipped::Skipped;

mod check;
mod config;
mod indent;
mod key;
mod lines;
#[cfg(test)]
mod parity;
mod remarks;
mod silenced;
mod spacing;
mod template;
mod tokens;

const ENGINE: &str = Linter::Yaml.tool();
pub(super) const SYNTAX: &str = "yaml/syntax";
const DUPLICATE_KEYS: &str = "yaml/duplicate-keys";

pub(crate) fn is_yaml(path: &Path) -> bool {
    super::by_name::name_of(path).is_some_and(|name| {
        let end = name.rsplit_once('.').map_or("", |(_, end)| end);
        ["yml", "yaml"]
            .iter()
            .any(|known| end.eq_ignore_ascii_case(known))
            && is_read(path, &name)
    })
}

pub(super) fn is_read(path: &Path, name: &str) -> bool {
    let is_text = || path.file_name().is_some_and(|name| name.to_str().is_some());
    (path.to_str().is_some() || is_text()) && crate::engine::name_skip(name).is_none()
}

pub(super) fn lint(root: &Path, files: &[PathBuf], config: &Config) -> Linted {
    let chosen = Chosen::new(config);
    let linted: Vec<Linted> = files
        .par_iter()
        .map(|file| lint_file(root, file, &chosen))
        .collect();
    linted.into_iter().collect()
}

fn lint_file(root: &Path, file: &Path, chosen: &Chosen<'_>) -> Linted {
    let path = crate::engine::relative(root, file);
    let _working = match begin(ENGINE, root, file) {
        Ok(working) => working,
        Err(failure) => return left(failure),
    };
    let text = match crate::engine::read_text(file) {
        Ok(text) => text,
        Err(error) => {
            return left(FileFailure {
                tool: ENGINE,
                path,
                reason: error.to_string(),
            });
        }
    };
    let is_in_a_chart = crate::fmt::discover::in_helm_templates(file);
    match check(&text, chosen, is_in_a_chart) {
        Checked::Problems(problems) => found(&path, &text, problems).into(),
        Checked::Template => skipped(Skipped::by_design(&path, crate::skipped::YAML_TEMPLATE)),
        Checked::Unread(reason) => skipped(Skipped::new(&path, reason)),
    }
}

fn left(failure: FileFailure) -> Linted {
    Linted {
        failed: vec![failure],
        ..Linted::default()
    }
}

fn skipped(file: Skipped) -> Linted {
    Linted {
        skipped: vec![file],
        ..Linted::default()
    }
}

fn found(path: &str, text: &str, problems: Vec<Problem>) -> Vec<Found> {
    if problems.is_empty() {
        return Vec::new();
    }
    let lines = LineIndex::new(text);
    let is_silent = crate::engine::suppressed(text);
    problems
        .into_iter()
        .map(|problem| {
            let (line, column) = lines.position(text, problem.start);
            let (end_line, end_column) = lines.position(text, problem.end);
            Found {
                rule: problem.rule.into(),
                severity: problem.level,
                path: path.into(),
                line,
                column,
                end_line,
                end_column,
                message: problem.message.into(),
                has_fix: false,
                fixes: Vec::new(),
            }
        })
        .filter(|found| !is_silent(found.line, &found.rule))
        .collect()
}

pub(super) fn leave_to_actionlint(diagnostics: &mut Vec<Diagnostic>) {
    let mut places = HashSet::new();
    let mut unparsed = HashSet::new();
    for item in &*diagnostics {
        if item.rule.as_str() == "actionlint/syntax-check" {
            _ = places.insert((item.path.clone(), item.line));
            if item.message.starts_with("could not parse as YAML") {
                _ = unparsed.insert(item.path.clone());
            }
        }
    }
    if !places.is_empty() {
        diagnostics.retain(|item| match item.rule.as_str() {
            DUPLICATE_KEYS => !places.contains(&(item.path.clone(), item.line)),
            SYNTAX => !unparsed.contains(&item.path),
            _ => true,
        });
    }
}
