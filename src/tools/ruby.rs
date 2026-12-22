use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use anyhow::{Result, anyhow, bail};
use rasp_ruby::config::{
    Config, ConfigError, ConfigStore, Environment, Options as ConfigOptions, Unsupported, Value,
};
use rasp_ruby::cop::{Offense, Options, Severity as CopSeverity};
use rasp_ruby::parse::parse;
use rasp_ruby::runner::{self, Error, Outcome, Request, run};
use rasp_ruby::source::Source;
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

const NEWEST_RUBY: u16 = 41;

const DISPLAY_OPTIONS: &[&str] = &[
    "--cache",
    "--cache-root",
    "--color",
    "--debug",
    "--display-cop-names",
    "--display-only-fail-level-offenses",
    "--display-only-failed",
    "--display-time",
    "--extra-details",
    "--fail-fast",
    "--fail-level",
    "--force-exclusion",
    "--format",
    "--no-color",
    "--no-parallel",
    "--no-server",
    "--out",
    "--parallel",
    "--server",
    "-D",
    "-E",
    "-F",
    "-P",
    "-d",
    "-f",
    "-o",
];

fn note_options(root: &Path) {
    let file = std::fs::read_to_string(root.join(".rubocop")).unwrap_or_default();
    let variable = std::env::var("RUBOCOP_OPTS").unwrap_or_default();
    for (origin, options) in [(".rubocop", file), ("RUBOCOP_OPTS", variable)] {
        let ignored: Vec<&str> = options
            .split_whitespace()
            .filter_map(|word| word.split('=').next())
            .filter(|option| option.starts_with('-') && !DISPLAY_OPTIONS.contains(option))
            .collect();
        if !ignored.is_empty() {
            note(format!(
                "rasp does not read command line options from {origin}, so {} had no effect",
                ignored.join(", ")
            ));
        }
    }
}

fn store(root: &Path) -> ConfigStore {
    note_options(root);
    let options = ConfigOptions {
        ignore_unrecognized_cops: true,
        ..ConfigOptions::default()
    };
    ConfigStore::new(root, options, Environment::from_process())
}

pub(crate) fn take_notes() -> BTreeSet<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
}

fn note(text: String) {
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(text);
}

fn describe(error: &ConfigError) -> anyhow::Error {
    let message = error.to_string();
    anyhow!("{}", message.lines().next().unwrap_or_default())
}

fn config(store: &ConfigStore, path: &Path) -> Result<Arc<Config>> {
    let config = store.for_file(path).map_err(|error| describe(&error))?;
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
    if matches!(
        config.all_cops().get("UseProjectIndex"),
        Some(Value::Bool(true))
    ) {
        note(
            "rasp has no project index, so UseProjectIndex in the RuboCop configuration had no effect"
                .to_owned(),
        );
    }
    Ok(config)
}

fn is_skipped(config: &Config, path: &Path) -> bool {
    config.file_excluded(path) || !config.file_to_include(path)
}

pub(crate) fn load_configs<'a>(files: impl Iterator<Item = &'a Path>) {
    drop(load(&STORE, files));
}

fn load<'a>(store: &ConfigStore, files: impl Iterator<Item = &'a Path>) -> Result<()> {
    let dirs: BTreeSet<_> = files.filter_map(Path::parent).collect();
    for dir in dirs {
        drop(store.for_dir(dir).map_err(|error| describe(&error))?);
    }
    Ok(())
}

fn explain(path: &Path, text: &str, error: Error) -> anyhow::Error {
    match error {
        Error::Syntax(errors) => {
            let source = Source::new(&path.to_string_lossy(), text.to_owned());
            let Some(first) = errors.first() else {
                return anyhow!("the syntax is invalid");
            };
            let at = source.range(first.begin as usize, first.end as usize);
            anyhow!("{}:{}: {}", at.line(), at.column() + 1, first.message)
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

fn is_newer_ruby(path: &Path, text: &str) -> bool {
    let source = Source::new(&path.to_string_lossy(), text.to_owned());
    parse(&source, NEWEST_RUBY).is_valid()
}

fn ruby_version(config: &Config) -> String {
    let version = config.target_ruby_version();
    format!("{}.{}", version.div_euclid(10), version % 10)
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let config = config(&STORE, path)?;
    if is_skipped(&config, path) {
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
    let outcome = match run(&path.to_string_lossy(), text, &config, request) {
        Err(Error::Syntax(_)) if is_newer_ruby(path, text) => {
            note(format!(
                "some Ruby files stay as they are, because they use syntax that is newer than Ruby {} ({}); set TargetRubyVersion in .rubocop.yml or add a .ruby-version file",
                ruby_version(&config),
                config.target_ruby_source()
            ));
            return Ok(text.to_owned());
        }
        outcome => outcome.map_err(|error| explain(path, text, error))?,
    };
    check_corrections(&outcome)?;
    if !outcome.same_meaning {
        bail!("left unchanged, because the layout corrections would change what the code does");
    }
    Ok(outcome.output.unwrap_or_else(|| text.to_owned()))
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
    let rel = crate::engine::relative(root, file);
    let path = Path::new(&rel);
    let config = config(store, path)?;
    if is_skipped(&config, path) {
        return Ok(false);
    }
    let Ok(text) = String::from_utf8(std::fs::read(file)?) else {
        bail!("left unchanged, because it is not UTF-8 text");
    };
    let request = Request {
        options: Options {
            autocorrect: true,
            safe: true,
            ..Options::default()
        },
        ..Request::default()
    };
    let outcome =
        run(&rel, &text, &config, request).map_err(|error| explain(path, &text, error))?;
    check_corrections(&outcome)?;
    if outcome.make_executable {
        make_executable(file)?;
    }
    if let Some(output) = &outcome.output {
        crate::write::replace(file, output)?;
    }
    Ok(outcome.output.is_some())
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Result<usize> {
    let store = store(root);
    load(&store, files.iter().map(PathBuf::as_path))?;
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

fn lint_file(store: &ConfigStore, rel: &str, file: &Path) -> Result<Vec<Offense>> {
    let path = Path::new(rel);
    let config = config(store, path)?;
    if is_skipped(&config, path) {
        return Ok(Vec::new());
    }
    runner::lint(rel, std::fs::read(file)?, &config).map_err(|error| explain(path, "", error))
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let store = store(root);
    load(&store, files.iter().map(PathBuf::as_path))?;
    let results: Vec<_> = crate::fmt::on_large_stacks(|| {
        files
            .par_iter()
            .map(|file| {
                let rel = crate::engine::relative(root, file);
                let offenses = lint_file(&store, &rel, file);
                (rel, offenses)
            })
            .collect()
    })?;
    let mut linted = Linted::default();
    for (path, offenses) in results {
        match offenses {
            Ok(offenses) => linted
                .found
                .extend(offenses.into_iter().map(|offense| found(&path, offense))),
            Err(error) => linted.failed.push(FileFailure {
                tool: "rasp",
                path,
                reason: format!("{error:#}"),
            }),
        }
    }
    Ok(linted)
}
