use std::path::{Path, PathBuf};

use rayon::prelude::*;

use self::check::check;
pub(super) use self::config::Chosen;
pub(crate) use self::config::{MarkdownLint, has_option};
pub(crate) use self::rules::{IDS, REPORT_WHAT_FMT_WRITES, RULES};
use super::lint_cache::Linted;
use super::{FileFailure, Found, Linter, begin};
use crate::config::Config;

mod check;
mod code;
mod config;
mod emphasis;
mod headings;
mod html;
mod lines;
mod links;
mod lists;
mod names;
mod options;
mod page;
#[cfg(test)]
mod parity;
mod remarks;
mod rules;
mod tables;
mod tokens;

const ENGINE: &str = Linter::Markdown.tool();

pub(super) fn is_read(path: &Path) -> bool {
    super::by_name::name_of(path)
        .is_some_and(|name| super::links::is_markdown(&name) && !name.ends_with(".mdx"))
}

pub(super) fn lint(root: &Path, files: &[PathBuf], config: &Config) -> Linted {
    let chosen = Chosen::new(config);
    let linted: Vec<Linted> = files
        .par_iter()
        .map(|file| lint_file(root, file, &chosen))
        .collect();
    linted.into_iter().collect()
}

fn lint_file(root: &Path, file: &Path, chosen: &Chosen) -> Linted {
    let path = crate::engine::relative(root, file);
    let left = |failure: FileFailure| Linted {
        failed: vec![failure],
        ..Linted::default()
    };
    let _working = match begin(ENGINE, root, file) {
        Ok(working) => working,
        Err(failure) => return left(failure),
    };
    match crate::engine::read_text(file) {
        Ok(text) => found(&path, &text, chosen).into(),
        Err(error) => left(FileFailure {
            tool: ENGINE,
            path,
            reason: error.to_string(),
        }),
    }
}

fn found(path: &str, text: &str, chosen: &Chosen) -> Vec<Found> {
    let problems = check(text, &chosen.choice);
    if problems.is_empty() {
        return Vec::new();
    }
    let is_silent = crate::engine::suppressed(text);
    problems
        .into_iter()
        .filter_map(|problem| {
            let rule = *IDS.get(problem.rule)?;
            let about = RULES.get(problem.rule)?.about;
            let message = if problem.detail.is_empty() {
                about.to_owned()
            } else {
                format!("{about}: {}", problem.detail)
            };
            Some(Found {
                rule: rule.into(),
                severity: chosen.level(problem.rule),
                path: path.into(),
                line: problem.line,
                column: problem.column,
                end_line: problem.line,
                end_column: problem.end_column,
                message: message.into(),
                has_fix: false,
                fixes: Vec::new(),
            })
        })
        .filter(|found| !is_silent(found.line, &found.rule))
        .collect()
}
