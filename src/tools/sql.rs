use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow};
use rayon::prelude::*;
use sqruff_lib::core::linter::discovery::{PathDiscoveryOptions, paths_from_path_with_options};
use sqruff_lib::core::linter::linted_file::LintedFile;
use sqruff_lib::ignore::IgnoreFile;

use sqruff_lib_core::dialects::init::DialectKind;

use self::config::{Settings, settings};
use self::dialect::{Choice, Sign};
pub(crate) use self::dialect::{configure, take_note};
use self::fixed::{Rewritten, Setup, TOO_LARGE, UNPARSABLE, Use, same_code};
use self::limits::Limits;
use super::lint_cache::Linted;
use super::{Corrected, FileFailure, Found};
use crate::diagnostic::Severity;
use crate::fmt::Left;

mod blocks;
mod client;
mod config;
mod dialect;
mod engine;
mod fixed;
mod grammar;
mod guard;
mod indents;
mod lexer;
mod limits;
mod literals;
mod names;
mod noqa;
mod pieces;
mod plsql;
mod rows;
mod rules;
mod shapes;
mod template;
mod trail;
mod withheld;

pub(crate) fn is_sql(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("sql"))
}

fn quiet() {
    if log::max_level() > log::LevelFilter::Warn {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

struct Reader<'a> {
    path: &'a Path,
    text: &'a str,
    settings: Settings,
    used_for: Use,
}

impl Reader<'_> {
    fn read<T>(
        self,
        read: impl Fn(&Setup, &Settings) -> Result<T>,
        failure: impl Fn(&Setup, &T) -> Option<String>,
    ) -> Result<(T, Option<String>)> {
        let Self {
            path,
            text,
            settings,
            used_for,
        } = self;
        dialect::forget(path);
        let attempt = |settings: Settings| -> Result<std::result::Result<T, (Option<T>, String)>> {
            let setup = Setup::of(settings.clone(), text, used_for)?;
            Ok(match read(&setup, &settings) {
                Ok(result) => match failure(&setup, &result) {
                    None => Ok(result),
                    Some(reason) => Err((Some(result), reason)),
                },
                Err(error) => Err((None, error.downcast::<Left>()?.0)),
            })
        };
        let is_set = config::sets_dialect(&settings) || config::names_dialect(text);
        let (result, mut reason) = match attempt(settings.clone())? {
            Ok(result) => return Ok((result, None)),
            Err((None, reason)) if is_set => (None, reason),
            Err((None, reason)) => return Err(Left(reason).into()),
            Err((Some(result), reason)) => (Some(result), reason),
        };
        let choices = if is_set {
            Vec::new()
        } else {
            dialect::choices(path, text)
        };
        let chosen = |dialect| config::choose_dialect(settings.clone(), dialect);
        let mut reasons = HashMap::new();
        for choice in &choices {
            match attempt(chosen(choice.dialect))? {
                Ok(result) => {
                    dialect::remember(path, choice.clone());
                    return Ok((result, None));
                }
                Err((_, reason)) => drop(reasons.insert(choice.dialect, reason)),
            }
        }
        let hint = template::hint(text);
        let sign = choices.first().map_or(Sign::Syntax, |choice| choice.sign);
        let is_a_guess = !is_set && sign != Sign::Proof;
        let is_too_large = used_for == Use::Format && text.len() > pieces::LARGEST_WHOLE;
        let mut furthest: Option<(usize, Settings, Option<DialectKind>)> = None;
        let mut read_more = |choice: Option<&Choice>| -> Result<Option<T>> {
            if is_too_large {
                return Ok(None);
            }
            let settings = choice.map_or_else(|| settings.clone(), |choice| chosen(choice.dialect));
            let settings = config::read_more(settings);
            let setup = Setup::of(settings.clone(), text, used_for)?;
            let Some(line) = setup.unread_line(path, text)? else {
                return Ok(attempt(settings)?.ok());
            };
            let is_refused = line == usize::MAX;
            let is_further = |(most, ..): &(usize, Settings, Option<DialectKind>)| {
                is_a_guess && !is_refused && line > *most
            };
            if furthest.as_ref().is_none_or(is_further) {
                furthest = Some((line, settings, choice.map(|choice| choice.dialect)));
            }
            Ok(None)
        };
        for choice in &choices {
            if let Some(result) = read_more(Some(choice))? {
                dialect::remember(path, choice.clone());
                return Ok((result, None));
            }
        }
        if (is_set || is_a_guess)
            && let Some(result) = read_more(None)?
        {
            return Ok((result, None));
        }
        if is_a_guess && sign == Sign::Syntax && hint.is_none() {
            for choice in dialect::others(path, text, &choices) {
                if let Some(result) = read_more(Some(&choice))? {
                    dialect::remember(path, choice);
                    return Ok((result, None));
                }
            }
        }
        let first = choices.first().map(|choice| choice.dialect);
        let tried = match &furthest {
            Some((.., choice)) => *choice,
            None => first.filter(|_| is_too_large),
        };
        if let Some(found) = tried.and_then(|tried| reasons.remove(&tried)) {
            reason = found;
        }
        if let Some((_, settings, _)) = furthest
            && let Err((_, found)) = attempt(settings)?
            && !found.contains(TOO_LARGE)
        {
            reason = found;
        }
        if !is_set {
            dialect::remember_failure(path, tried, choices.first());
        }
        let reason = match hint {
            Some(hint) => format!("{reason}: {hint}"),
            None => reason,
        };
        match result {
            Some(result) => Ok((result, Some(reason))),
            None => Err(Left(reason).into()),
        }
    }
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    quiet();
    let settings = settings(path)?;
    Limits::new(&settings, Use::Format)?.require(text)?;
    let reader = Reader {
        path,
        text,
        settings,
        used_for: Use::Format,
    };
    let read = |setup: &Setup, settings: &Settings| pieces::format(setup, settings, path, text);
    let failure = |_: &Setup, rewritten: &Rewritten| rewritten.failure();
    match crate::fmt::on_large_stacks(|| reader.read(read, failure))?? {
        (_, Some(reason)) => Err(Left(reason).into()),
        (Rewritten::Text(fixed), None) => Ok(fixed),
        (Rewritten::Unparsed(unparsed), None) => Err(Left(unparsed.to_string()).into()),
        (Rewritten::Refused(difference), None) => Err(refused(&difference)),
    }
}

pub(crate) fn keeps_code(path: &Path, before: &str, after: &str) -> Result<bool> {
    let mut settings = settings(path)?;
    if !config::sets_dialect(&settings)
        && let Some(dialect) = dialect::remembered(path)
    {
        settings = config::choose_dialect(settings, dialect);
    }
    for settings in [settings.clone(), config::read_more(settings)] {
        let setup = Setup::of(settings, before, Use::Format)?;
        if same_code(&setup, before, after).is_ok() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn refused(difference: &guard::Difference) -> anyhow::Error {
    anyhow!("formatting would damage {difference}, so the file was left as it is")
}

#[derive(Debug)]
pub(crate) struct RefusedFix {
    path: String,
    difference: String,
}

impl std::fmt::Display for RefusedFix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: the fixes of sqruff would damage {}, so none of them was applied",
            self.path, self.difference
        )
    }
}

impl std::error::Error for RefusedFix {}

pub(crate) fn in_scope(
    root: &Path,
    files: Vec<PathBuf>,
    formats: bool,
    stdin: Option<&str>,
) -> Result<Vec<PathBuf>> {
    let used_for = if formats { Use::Format } else { Use::Lint };
    crate::fmt::on_large_stack(|| within_limits(root, files, used_for, stdin))?
}

fn within_limits(
    root: &Path,
    files: Vec<PathBuf>,
    used_for: Use,
    stdin: Option<&str>,
) -> Result<Vec<PathBuf>> {
    let ignore = IgnoreFile::new_from_root(root)
        .map_err(|error| anyhow!("cannot read .sqruffignore: {error}"))?;
    let mut limits: HashMap<Option<PathBuf>, Option<Limits>> = HashMap::new();
    let mut readable = HashSet::new();
    let mut kept = Vec::with_capacity(files.len());
    for file in files {
        if !is_sql(&file.to_string_lossy()) {
            kept.push(file);
            continue;
        }
        check_ignore_files(root, &file, &mut readable)?;
        if ignored(root, &ignore, &file) {
            continue;
        }
        let parent = file.parent().map(Path::to_path_buf);
        let limits = *limits.entry(parent).or_insert_with(|| {
            settings(&file)
                .and_then(|settings| Limits::new(&settings, used_for))
                .ok()
        });
        let reason = limits.filter(|limits| !limits.fail).and_then(|limits| {
            stdin.map_or_else(
                || limits.exceeded_by(&file),
                |text| limits.exceeded_by_text(text),
            )
        });
        match reason {
            Some(reason) => crate::skipped::report(&file, &reason),
            None => kept.push(file),
        }
    }
    Ok(kept)
}

fn check_ignore_files(root: &Path, file: &Path, readable: &mut HashSet<PathBuf>) -> Result<()> {
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let parent = file.parent().unwrap_or(file);
    let parent = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    for directory in parent.ancestors() {
        if !readable.insert(directory.to_path_buf()) {
            break;
        }
        let path = directory.join(".sqlfluffignore");
        if path.is_file()
            && let (_, Some(error)) = ignore::gitignore::Gitignore::new(&path)
        {
            return Err(error)
                .with_context(|| format!("cannot read {}", crate::skipped::shown(&path)));
        }
        if root.starts_with(directory) {
            break;
        }
    }
    Ok(())
}

fn ignored(root: &Path, ignore: &IgnoreFile, file: &Path) -> bool {
    let options = PathDiscoveryOptions {
        working_path: Some(root.to_string_lossy().into_owned()),
        target_file_exts: &[".sql".to_owned()],
        ignorer: Some(&|path| ignore.is_ignored(path)),
        check_non_existent_file: true,
        ..PathDiscoveryOptions::default()
    };
    paths_from_path_with_options(file.to_path_buf(), options).is_empty()
}

fn refused_fix(file: &Path, difference: &guard::Difference) -> RefusedFix {
    RefusedFix {
        path: crate::skipped::shown(file),
        difference: difference.to_string(),
    }
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> super::Fixed {
    quiet();
    let mut fixed = super::Fixed::default();
    let results: Result<Vec<_>> =
        crate::fmt::on_large_stacks(|| files.par_iter().map(|file| rewrite(file)).collect());
    let results = match results {
        Ok(results) => results,
        Err(error) => return Err(error).into(),
    };
    for (file, result) in files.iter().zip(results) {
        match result {
            Ok(Outcome::Corrected(corrected, later)) => {
                fixed.save([corrected]);
                if let Some(difference) = later {
                    fixed.fail(refused_fix(file, &difference));
                }
            }
            Ok(Outcome::Skipped(reason)) => crate::skipped::report(file, &reason),
            Ok(Outcome::Refused(difference)) => fixed.fail(refused_fix(file, &difference)),
            Ok(Outcome::Unchanged) => {}
            Err(error) => {
                let path = crate::engine::relative(root, file);
                fixed.fail(error.context(format!("cannot fix {path}")));
            }
        }
    }
    fixed
}

enum Outcome {
    Corrected(Corrected, Option<guard::Difference>),
    Skipped(String),
    Refused(guard::Difference),
    Unchanged,
}

fn rewrite(file: &Path) -> Result<Outcome> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(Outcome::Unchanged);
    };
    let (rewritten, later) = fix_file(file, &text)?;
    Ok(match rewritten {
        Rewritten::Text(after) if after == text => Outcome::Unchanged,
        Rewritten::Text(after) => Outcome::Corrected(
            Corrected {
                path: file.to_owned(),
                before: text.into_bytes(),
                after: after.into_bytes(),
            },
            later,
        ),
        Rewritten::Unparsed(unparsed) => Outcome::Skipped(format!("it {unparsed}")),
        Rewritten::Refused(difference) => Outcome::Refused(difference),
    })
}

fn fix_file(file: &Path, text: &str) -> Result<(Rewritten, Option<guard::Difference>)> {
    let settings = settings(file)?;
    if Limits::new(&settings, Use::Fix)?.require(text).is_err() {
        return Ok((Rewritten::Text(text.to_owned()), None));
    }
    let reader = Reader {
        path: file,
        text,
        settings,
        used_for: Use::Fix,
    };
    let read = |setup: &Setup, _: &Settings| fix_until_it_stays(setup, file, text);
    let (fixed, failed) = reader.read(read, |_, (rewritten, _)| rewritten.failure())?;
    Ok(failed.map_or(fixed, |reason| (Rewritten::Unparsed(reason.into()), None)))
}

fn fix_until_it_stays(
    setup: &Setup,
    file: &Path,
    text: &str,
) -> Result<(Rewritten, Option<guard::Difference>)> {
    let mut versions = vec![text.to_owned()];
    let mut later = None;
    while let Some(version) = versions.last() {
        let next = match setup.fix(file, version) {
            Ok(rewritten) => rewritten,
            Err(error) if versions.len() == 1 => return Err(error),
            Err(error) => Rewritten::Unparsed(error.downcast::<Left>()?.0.into()),
        };
        let next = match next {
            Rewritten::Text(next) => next,
            other if versions.len() == 1 => return Ok((other, None)),
            Rewritten::Refused(difference) => {
                later = Some(difference);
                break;
            }
            Rewritten::Unparsed(_) => {
                drop(versions.pop());
                break;
            }
        };
        if let Some(start) = versions.iter().position(|version| *version == next) {
            let repeated = versions.split_off(start).into_iter();
            let shortest = repeated.min_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
            return Ok((Rewritten::Text(shortest.unwrap_or(next)), None));
        }
        versions.push(next);
        if versions.len() > MOST_RUNS {
            break;
        }
    }
    Ok((Rewritten::Text(versions.pop().unwrap_or_default()), later))
}

const MOST_RUNS: usize = 5;

const LARGE_FILE: &str = "sqruff/large_file_skip_fail";

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    quiet();
    let results: Vec<_> = crate::fmt::on_large_stacks(|| {
        files
            .par_iter()
            .map(|file| {
                let path = crate::engine::relative(root, file);
                let mut linted = Linted::default();
                if let Err(error) = lint_file(file, &path, &mut linted) {
                    linted.failed.push(FileFailure {
                        tool: "sqruff",
                        path,
                        reason: format!("{error:#}"),
                    });
                }
                linted
            })
            .collect()
    })?;
    let mut linted = Linted::default();
    for result in results {
        linted.found.extend(result.found);
        linted.failed.extend(result.failed);
    }
    Ok(linted)
}

fn lint_file(file: &Path, rel: &str, linted: &mut Linted) -> Result<()> {
    let text = std::fs::read_to_string(file)?;
    let settings = settings(file)?;
    let found = |rule: String, severity: Severity, (line, column): (usize, usize), message| Found {
        rule,
        severity,
        path: rel.to_owned(),
        line,
        column,
        end_line: line,
        end_column: column,
        message,
        fixes: Vec::new(),
    };
    if let Err(error) = Limits::new(&settings, Use::Lint)?.require(&text) {
        let rule = LARGE_FILE.to_owned();
        linted
            .found
            .push(found(rule, Severity::Error, (1, 1), error.to_string()));
        return Ok(());
    }
    let reader = Reader {
        path: file,
        text: &text,
        settings: settings.clone(),
        used_for: Use::Lint,
    };
    let failure = |setup: &Setup, result: &LintedFile| {
        let failed = result.has_parse_or_templating_errors();
        failed.then(|| setup.unparsed(result.violations()).to_string())
    };
    let read = |setup: &Setup, _: &Settings| setup.lint(file, &text);
    let (result, failed) = reader.read(read, failure)?;
    linted.failed.extend(failed.map(|reason| FileFailure {
        tool: "sqruff",
        path: rel.to_owned(),
        reason: format!("it {reason}"),
    }));
    let chosen = dialect::remembered(file);
    let misfires = |rule: &str| {
        chosen.is_some_and(|dialect| config::misfires(rule, dialect, &settings, &text))
    };
    linted.found.extend(
        result
            .violations()
            .iter()
            .filter(|violation| !misfires(violation.rule_code()))
            .filter(|violation| violation.rule.is_some() || violation.description != UNPARSABLE)
            .map(|violation| {
                let severity = if violation.warning {
                    Severity::Warn
                } else {
                    Severity::Error
                };
                found(
                    format!("sqruff/{}", violation.rule_code()),
                    severity,
                    (violation.line_no, violation.line_pos),
                    violation.description.clone(),
                )
            }),
    );
    Ok(())
}
