use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use rasp_swift::format::config::{Configuration, config_path};
use rasp_swift::format::ignore::is_ignored;
use rasp_swift::format::lint;
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{FileFailure, Found, Linter, Placed, Plans, begin, swift};
use crate::config::Config;
use crate::diagnostic::Severity;
use crate::engine::Plan;

pub(crate) const FAMILY: &str = "swift-format";

fn rule_name(rule: &str) -> String {
    format!("{FAMILY}/{rule}")
}

pub(crate) fn keep_wanted(config: &Config, plan: &Plan, files: &mut Vec<PathBuf>) {
    if plan.names(FAMILY) {
        return;
    }
    if config.fmt.swift.is_some() {
        files.clear();
        return;
    }
    let mut has_config: HashMap<PathBuf, bool> = HashMap::new();
    files.retain(|file| {
        let directory = file.parent().unwrap_or(file).to_owned();
        *has_config
            .entry(directory)
            .or_insert_with(|| config_path(file).is_some())
    });
}

struct Folder {
    defaults: BTreeMap<String, bool>,
    has_config: bool,
}

impl Folder {
    fn without_config() -> Self {
        Self {
            defaults: Configuration::default().rules,
            has_config: false,
        }
    }

    fn open(file: &Path) -> Result<Self> {
        let config = swift::format_configuration(file)?;
        Ok(Self {
            defaults: config.rules,
            has_config: config_path(file).is_some(),
        })
    }

    fn levels(&self, placed: &Placed) -> BTreeMap<&'static str, Severity> {
        let Placed { plan, rel, .. } = placed;
        let level = |rule: &'static str| {
            let name = rule_name(rule);
            if self.defaults.get(rule) != Some(&true) {
                return plan.named_level(&name, rel);
            }
            let own = if self.has_config {
                Severity::Warn
            } else {
                Severity::Off
            };
            plan.set_level(&name, rel).unwrap_or(own)
        };
        lint::rules()
            .map(|rule| (rule, level(rule)))
            .filter(|(_, level)| *level != Severity::Off)
            .collect()
    }
}

fn finding(
    path: &str,
    rule: &str,
    severity: Severity,
    (line, column): (usize, usize),
    message: String,
) -> Found {
    Found {
        rule: rule_name(rule).into(),
        severity,
        path: path.into(),
        line,
        column,
        end_line: line,
        end_column: column,
        message: message.into(),
        has_fix: false,
        fixes: Vec::new(),
    }
}

fn lint_file(
    relative: &str,
    text: &str,
    levels: &BTreeMap<&'static str, Severity>,
) -> Result<Vec<Found>, String> {
    let code = swift::without_shebang(text);
    let found = match lint::lint(Path::new(relative), &code, |rule| levels.contains_key(rule)) {
        Ok(found) => found,
        Err(error) if error.is_nested_too_deeply() => return Err(error.to_string()),
        Err(error) => {
            return Ok(vec![finding(
                relative,
                "syntax_error",
                Severity::Error,
                (error.line, error.column),
                format!("this file was not linted: {}", error.message),
            )]);
        }
    };
    Ok(found
        .into_iter()
        .filter_map(|found| {
            let severity = *levels.get(found.rule)?;
            let place = (found.line, found.column);
            Some(finding(
                relative,
                found.rule,
                severity,
                place,
                found.message,
            ))
        })
        .collect())
}

fn check(
    root: &Path,
    folder: &Folder,
    placed: &Placed,
    file: &Path,
) -> Result<Vec<Found>, FileFailure> {
    let relative = crate::engine::relative(root, file);
    let failed = |reason: String| FileFailure {
        tool: FAMILY,
        path: relative.clone(),
        reason,
    };
    let levels = folder.levels(placed);
    if levels.is_empty() {
        return Ok(Vec::new());
    }
    let is_listed =
        is_ignored(file).map_err(|list| failed(format!("cannot read {}", list.display())))?;
    if is_listed {
        return Ok(Vec::new());
    }
    let _working = begin(Linter::SwiftFormat.tool(), root, file)?;
    let text = rasp_write::read(file).map_err(|error| failed(error.to_string()))?;
    let text = String::from_utf8(text).map_err(|_| failed("it is not valid UTF-8".to_owned()))?;
    lint_file(&relative, &text, &levels).map_err(failed)
}

fn open(root: &Path, file: &Path) -> Result<Folder, FileFailure> {
    Folder::open(file).map_err(|error| {
        let config = config_path(file).unwrap_or_else(|| file.to_owned());
        FileFailure::new(FAMILY, &crate::engine::relative(root, &config), &error)
    })
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], plans: &Plans<'_>) -> Result<Linted> {
    let mut folders: BTreeMap<Option<&Path>, Result<Folder, FileFailure>> = BTreeMap::new();
    for file in files {
        _ = folders
            .entry(file.parent())
            .or_insert_with(|| open(root, file));
    }
    let plain = Folder::without_config();
    let lint_one = |file: &PathBuf| {
        let placed = plans.place(file).map_err(|error| {
            FileFailure::new(FAMILY, &crate::engine::relative(root, file), &error)
        })?;
        let folder = if placed.home.config.fmt.swift.is_some() {
            &plain
        } else {
            match folders.get(&file.parent()) {
                Some(Err(failure)) => return Err(failure.clone()),
                Some(Ok(folder)) => folder,
                None => &plain,
            }
        };
        check(root, folder, &placed, file)
    };
    let results: Vec<Result<Vec<Found>, FileFailure>> =
        crate::fmt::on_large_stacks(|| files.par_iter().map(lint_one).collect())?;
    let mut linted = Linted::default();
    for result in results {
        match result {
            Ok(found) => linted.found.extend(found),
            Err(failure) if linted.failed.contains(&failure) => {}
            Err(failure) => linted.failed.push(failure),
        }
    }
    Ok(linted)
}
