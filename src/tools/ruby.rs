use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use anyhow::{Result, anyhow, bail};
use rasp_ruby::config::{Config, ConfigStore, Environment, Options as ConfigOptions, Unsupported};
use rasp_ruby::cop::{Offense, Options, Severity as CopSeverity, Status};
use rasp_ruby::runner::{Error, Outcome, Request, run};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;

static STORE: LazyLock<ConfigStore> = LazyLock::new(|| store(Path::new(".")));
static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn is_ruby(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "rb" | "rake" | "gemspec" | "ru"))
        || matches!(name, "Gemfile" | "Rakefile")
}

fn store(root: &Path) -> ConfigStore {
    let options = ConfigOptions {
        ignore_unrecognized_cops: true,
        ..ConfigOptions::default()
    };
    ConfigStore::new(root, options, Environment::from_process())
}

pub(crate) fn take_notes() -> Vec<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .collect()
}

fn note(text: String) {
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(text);
}

fn config(store: &ConfigStore, path: &Path) -> Result<Arc<Config>> {
    let config = store.for_file(path).map_err(|error| anyhow!("{error}"))?;
    let extensions: Vec<String> = config
        .unsupported()
        .iter()
        .filter_map(|item| match item {
            Unsupported::Plugin(name) | Unsupported::RequiredFile(name) => Some(name.clone()),
            Unsupported::Cop(_) => None,
        })
        .collect();
    if !extensions.is_empty() {
        note(format!(
            "rasp runs RuboCop's own cops only, so the cops from {} were left out",
            extensions.join(", ")
        ));
    }
    Ok(config)
}

pub(crate) fn load_configs<'a>(files: impl Iterator<Item = &'a Path>) {
    let dirs: BTreeSet<_> = files.filter_map(Path::parent).collect();
    for dir in dirs {
        drop(STORE.for_dir(dir));
    }
}

fn explain(text: &str, error: Error) -> anyhow::Error {
    match error {
        Error::Syntax((offset, message)) => {
            let line = text.chars().take(offset).filter(|c| *c == '\n').count() + 1;
            anyhow!("line {line}: {message}")
        }
        Error::BrokenByCorrection(_) => {
            anyhow!("left unchanged, because the corrections would break its syntax")
        }
        Error::Config(message) => anyhow!("{message}"),
    }
}

fn check_corrections(outcome: &Outcome) -> Result<()> {
    if let Some(cops) = &outcome.endless {
        bail!(
            "left unchanged, because the corrections of {} undo each other",
            cops.join(" and ")
        );
    }
    Ok(())
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let config = config(&STORE, path)?;
    if config.file_excluded(path) {
        return Ok(text.to_owned());
    }
    let request = Request {
        only: &["Layout"],
        options: Options {
            autocorrect: true,
            stdin: true,
            ..Options::default()
        },
        ..Request::default()
    };
    let outcome = run(&path.to_string_lossy(), text, &config, request)
        .map_err(|error| explain(text, error))?;
    check_corrections(&outcome)?;
    if !outcome.same_meaning {
        bail!("left unchanged, because the layout corrections would change what the code does");
    }
    Ok(outcome.output.unwrap_or_else(|| text.to_owned()))
}

fn inspect(store: &ConfigStore, rel: &str, text: &str, autocorrect: bool) -> Result<Outcome> {
    let config = config(store, Path::new(rel))?;
    if config.file_excluded(Path::new(rel)) {
        return Ok(Outcome::default());
    }
    let request = Request {
        options: Options {
            autocorrect,
            safe: true,
            ..Options::default()
        },
        ..Request::default()
    };
    run(rel, text, &config, request).map_err(|error| explain(text, error))
}

#[cfg(unix)]
fn make_executable(file: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let mut permissions = std::fs::metadata(file)?.permissions();
    permissions.set_mode(permissions.mode() | 0o111);
    std::fs::set_permissions(file, permissions)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<()> {
    Ok(())
}

fn fix_file(store: &ConfigStore, root: &Path, file: &Path) -> Result<bool> {
    let text = std::fs::read_to_string(file)?;
    let outcome = inspect(store, &crate::engine::relative(root, file), &text, true)?;
    check_corrections(&outcome)?;
    if outcome.make_executable {
        make_executable(file)?;
    }
    if let Some(output) = &outcome.output {
        std::fs::write(file, output)?;
    }
    Ok(outcome.output.is_some())
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Result<usize> {
    let store = store(root);
    let fixed = crate::fmt::on_large_stacks(|| {
        files
            .par_iter()
            .map(|file| {
                fix_file(&store, root, file).unwrap_or_else(|error| {
                    note(format!(
                        "{}: {error:#}",
                        crate::engine::relative(root, file)
                    ));
                    false
                })
            })
            .filter(|fixed| *fixed)
            .count()
    })?;
    Ok(fixed)
}

fn found(path: &str, offense: Offense) -> Found {
    Found {
        rule: format!("rubocop/{}", offense.cop),
        severity: if offense.severity >= CopSeverity::Warning {
            Severity::Error
        } else {
            Severity::Warn
        },
        path: path.to_owned(),
        line: offense.line,
        column: offense.column + 1,
        end_line: offense.last_line,
        end_column: offense.last_column,
        message: offense.message,
        fixes: Vec::new(),
    }
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let store = store(root);
    let results: Vec<_> = crate::fmt::on_large_stacks(|| {
        files
            .par_iter()
            .map(|file| {
                let rel = crate::engine::relative(root, file);
                let outcome = std::fs::read_to_string(file)
                    .map_err(anyhow::Error::from)
                    .and_then(|text| inspect(&store, &rel, &text, false));
                (rel, outcome)
            })
            .collect()
    })?;
    let mut linted = Linted::default();
    for (path, outcome) in results {
        match outcome {
            Ok(outcome) => linted.found.extend(
                outcome
                    .offenses
                    .into_iter()
                    .filter(|offense| offense.status != Status::Disabled)
                    .map(|offense| found(&path, offense)),
            ),
            Err(error) => linted.failed.push(FileFailure {
                tool: "rasp",
                path,
                reason: format!("{error:#}"),
            }),
        }
    }
    Ok(linted)
}
