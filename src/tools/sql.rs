use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use sqruff_lib::core::linter::discovery::{PathDiscoveryOptions, paths_from_path_with_options};
use sqruff_lib::ignore::IgnoreFile;

use self::apart::{Files, Reply, Request, Verdict, Work};
pub(crate) use self::apart::{HELPER, serve};
use self::config::{Settings, settings};
use self::dialect::Named;
pub(crate) use self::dialect::{
    asked_the_project, configure, configure_below, forget_all, may_choose, signs_of, take_note,
};
use self::fixed::{Checked, Rewritten, Setup, UNCLEAR_HASH, UNPARSABLE, Unparsed, Use, mixes};
pub(crate) use self::helper::end_helpers;
use self::limits::Limits;
use self::reader::{Reader, with_parameters};
use super::lint_cache::Linted;
use super::threads::largest_first;
use super::{Corrected, FileFailure, Fixed, Found, Linter, Plans};
use crate::diagnostic::Severity;
use crate::fmt::Left;
use crate::fmt::stable::{self, Settled};

mod apart;
mod blocks;
mod client;
mod config;
mod cover;
mod dialect;
mod engine;
mod fixed;
mod forms;
mod grammar;
mod guard;
mod helper;
mod indents;
mod lexer;
mod limits;
mod literals;
mod names;
mod noqa;
mod pieces;
mod plsql;
mod reader;
mod rows;
mod rules;
mod seats;
mod shapes;
mod sources;
mod template;
mod trail;
mod withheld;

pub(crate) fn settings_hash(path: &Path) -> Option<u128> {
    match apart::run(Work::Digest, path, "") {
        Reply::Digest(digest) => Some(digest),
        _ => None,
    }
}

pub(crate) fn is_sql(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("sql"))
}

const ENGINE: &str = "sqruff";

fn quiet() {
    if log::max_level() > log::LevelFilter::Warn {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    match settle(path, text)? {
        Settled::Becomes { text, .. } => Ok(text),
        Settled::Clean | Settled::Never => Ok(text.to_owned()),
        Settled::Left(reason) | Settled::LeftAlone(reason) => Err(Left(reason).into()),
    }
}

fn settle_file(path: &Path, text: &str) -> Result<Settled> {
    stable::settle(text, |text| match format_file(path, text)? {
        Rewritten::Text(fixed) => super::not_emptied(text, fixed),
        Rewritten::Unparsed(unparsed) => Err(Left(unparsed.to_string()).into()),
        Rewritten::Refused(difference) => {
            bail!("formatting would damage {difference}, so the file was left as it is")
        }
    })
}

pub(crate) fn settle(path: &Path, text: &str) -> Result<Settled> {
    match apart::run(Work::Settle, path, text) {
        Reply::Settled(settled) => Ok(settled),
        Reply::Failed(reason) | Reply::Crashed(reason) => bail!("{reason}"),
        Reply::Stopped(stopped) => Err(stopped.into()),
        _ => bail!(NO_ANSWER),
    }
}

const NO_ANSWER: &str = "sqruff gave the answer to another question";

fn answer(request: &Request) -> Reply {
    quiet();
    let path = &request.path();
    let Request { work, text, .. } = request;
    let reply = match work {
        Work::Warm => format_file(path, "SELECT 1;\n").map(|_| Reply::Warm),
        Work::Digest => settings(path).map(|settings| Reply::Digest(config::digest(&settings))),
        Work::Settle => settle_file(path, text).map(Reply::Settled),
        Work::Fix => fix_file(path, text).map(|(fixed, later, problems)| match fixed {
            Rewritten::Text(text) => Reply::Fixed {
                text,
                problems,
                later: later.map(|difference| difference.to_string()),
            },
            other => other.into(),
        }),
        Work::Lint { shown } => lint_file(path, shown, text),
        Work::Keeps {
            formatted,
            after,
            dialect,
        } => stays_the_same(path, dialect.as_ref(), text, formatted, after).map(Reply::Keeps),
        Work::Scope {
            files,
            formats,
            stdin,
        } => {
            let used_for = if *formats { Use::Format } else { Use::Lint };
            let stdin = stdin.then_some(text.as_str());
            within_limits(path, &files.paths(), used_for, stdin).map(Reply::Scoped)
        }
    };
    reply.unwrap_or_else(|error| Reply::Failed(format!("{error:#}")))
}

impl From<Rewritten> for Reply {
    fn from(rewritten: Rewritten) -> Self {
        match rewritten {
            Rewritten::Text(text) => Self::Text(text),
            Rewritten::Unparsed(unparsed) => Self::Unparsed(unparsed.to_string()),
            Rewritten::Refused(difference) => Self::Refused(difference.to_string()),
        }
    }
}

fn format_file(path: &Path, text: &str) -> Result<Rewritten> {
    let settings = settings(path)?;
    Limits::new(&settings, Use::Format)?.require(text)?;
    let reader = Reader {
        path,
        text,
        settings,
        used_for: Use::Format,
    };
    let read = |setup: &Setup, settings: &Settings| pieces::format(setup, settings, path, text);
    let failure = |_: &Setup, rewritten: &Rewritten| rewritten.unparsed().cloned();
    let (rewritten, failed) = reader.read(read, failure)?;
    Ok(failed.map_or(rewritten, Rewritten::Unparsed))
}

fn stays_the_same(
    path: &Path,
    dialect: Option<&Named>,
    before: &str,
    formatted: &str,
    after: &str,
) -> Result<bool> {
    let mut settings = settings(path)?;
    if !config::sets_dialect(&settings)
        && let Some(Named(dialect)) = dialect
    {
        settings = config::choose_dialect(settings, *dialect);
    }
    settings = with_parameters(path, before, &settings).unwrap_or(settings);
    for settings in [settings.clone(), config::read_more(settings)] {
        let setup = Setup::of(settings, before, Use::Format)?;
        if mixes(&setup, before, formatted, after) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn keeps_code(path: &Path, before: &str, formatted: &str, after: &str) -> Result<bool> {
    let work = Work::Keeps {
        formatted: formatted.to_owned(),
        after: after.to_owned(),
        dialect: dialect::remembered(path).map(|choice| Named(choice.dialect)),
    };
    match apart::run(work, path, before) {
        Reply::Keeps(kept) => Ok(kept),
        Reply::Failed(reason) | Reply::Crashed(reason) => bail!("{reason}"),
        Reply::Stopped(stopped) => Err(stopped.into()),
        _ => bail!(NO_ANSWER),
    }
}

#[derive(Debug)]
pub(crate) struct RefusedFix {
    path: String,
    reason: String,
}

impl std::fmt::Display for RefusedFix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path, self.reason)
    }
}

impl std::error::Error for RefusedFix {}

pub(crate) fn in_scope(
    root: &Path,
    files: Vec<PathBuf>,
    formats: bool,
    stdin: Option<&str>,
) -> Result<Vec<PathBuf>> {
    let is_sql = |file: &Path| is_sql(&file.to_string_lossy());
    let asked: Vec<&Path> = files
        .iter()
        .map(PathBuf::as_path)
        .filter(|file| is_sql(file))
        .collect();
    let verdicts = verdicts(root, &asked, formats, stdin)?;
    let mut verdicts = verdicts.into_iter();
    let mut kept = Vec::with_capacity(files.len());
    for file in files {
        let verdict = if is_sql(&file) { verdicts.next() } else { None };
        match verdict.unwrap_or(Verdict::In) {
            Verdict::In => kept.push(file),
            Verdict::Out => _ = crate::skipped::leave_out(&file, "is listed in .sqruffignore"),
            Verdict::Skipped(reason) => crate::skipped::report(&file, &reason),
        }
    }
    Ok(kept)
}

fn verdicts(
    root: &Path,
    files: &[&Path],
    formats: bool,
    stdin: Option<&str>,
) -> Result<Vec<Verdict>> {
    if let Some(verdicts) = ask_for_verdicts(root, files, formats, stdin)? {
        return Ok(verdicts);
    }
    let mut verdicts = vec![Verdict::In; files.len()];
    let mut folders: BTreeMap<Option<&Path>, Vec<usize>> = BTreeMap::new();
    for (place, file) in files.iter().enumerate() {
        folders.entry(file.parent()).or_default().push(place);
    }
    let ignore = read_ignore_file(root)?;
    let mut readable = HashSet::new();
    for places in folders.values() {
        let of_folder: Vec<_> = places
            .iter()
            .filter_map(|place| files.get(*place).copied())
            .collect();
        let known = match ask_for_verdicts(root, &of_folder, formats, stdin)? {
            Some(known) => known,
            None => of_folder
                .iter()
                .map(|file| {
                    check_ignore_files(root, file, &mut readable)?;
                    Ok(if ignore.is_ignored(file) || in_ignore_files(root, file) {
                        Verdict::Out
                    } else {
                        Verdict::In
                    })
                })
                .collect::<Result<_>>()?,
        };
        for (place, verdict) in places.iter().zip(known) {
            if let Some(slot) = verdicts.get_mut(*place) {
                *slot = verdict;
            }
        }
    }
    Ok(verdicts)
}

fn ask_for_verdicts(
    root: &Path,
    files: &[&Path],
    formats: bool,
    stdin: Option<&str>,
) -> Result<Option<Vec<Verdict>>> {
    let work = Work::Scope {
        files: Files::new(files),
        formats,
        stdin: stdin.is_some(),
    };
    match apart::run(work, root, stdin.unwrap_or_default()) {
        Reply::Scoped(verdicts) if verdicts.len() == files.len() => Ok(Some(verdicts)),
        Reply::Crashed(_) | Reply::Stopped(_) => Ok(None),
        Reply::Failed(reason) => bail!("{reason}"),
        _ => bail!(NO_ANSWER),
    }
}

fn read_ignore_file(root: &Path) -> Result<IgnoreFile> {
    drop(rasp_write::own_file(&root.join(".sqruffignore")));
    IgnoreFile::new_from_root(root).map_err(|error| anyhow!("cannot read .sqruffignore: {error}"))
}

fn within_limits(
    root: &Path,
    files: &[PathBuf],
    used_for: Use,
    stdin: Option<&str>,
) -> Result<Vec<Verdict>> {
    let ignore = read_ignore_file(root)?;
    let mut limits: HashMap<Option<&Path>, Option<Limits>> = HashMap::new();
    let mut readable = HashSet::new();
    let mut verdicts = Vec::with_capacity(files.len());
    for file in files {
        check_ignore_files(root, file, &mut readable)?;
        if ignore.is_ignored(file) || ignored(root, &ignore, file) {
            verdicts.push(Verdict::Out);
            continue;
        }
        let limits = *limits.entry(file.parent()).or_insert_with(|| {
            settings(file)
                .and_then(|settings| Limits::new(&settings, used_for))
                .ok()
        });
        let reason = limits.filter(|limits| !limits.fail).and_then(|limits| {
            stdin.map_or_else(
                || limits.exceeded_by(file),
                |text| limits.exceeded_by_text(text),
            )
        });
        verdicts.push(reason.map_or(Verdict::In, Verdict::Skipped));
    }
    Ok(verdicts)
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
        if rasp_write::is_file(&path)
            && let (_, Some(error)) = rasp_grep::ignore::gitignore::Gitignore::new(&path)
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

fn in_ignore_files(root: &Path, file: &Path) -> bool {
    file.ancestors()
        .skip(1)
        .take_while(|directory| directory.starts_with(root))
        .map(|directory| directory.join(".sqlfluffignore"))
        .filter(|path| rasp_write::is_file(path))
        .any(|path| {
            rasp_grep::ignore::gitignore::Gitignore::new(path)
                .0
                .matched_path_or_any_parents(file, false)
                .is_ignore()
        })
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

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    let mut all = Fixed::default();
    let results = largest_first(files, PathBuf::as_path, |file| fix_and_save(root, file));
    for fixed in results {
        all.absorb(fixed);
    }
    all
}

fn fix_and_save(root: &Path, file: &Path) -> Fixed {
    let mut fixed = Fixed::default();
    let Some(_working) = rasp_crash::working(ENGINE, file) else {
        return fixed;
    };
    let Some(text) = rasp_write::own_utf8(file) else {
        return fixed;
    };
    let refused = |reason| RefusedFix {
        path: crate::skipped::shown(file),
        reason,
    };
    match apart::run(Work::Fix, file, &text) {
        Reply::Fixed {
            text: after,
            later,
            problems,
        } => {
            fixed.save([Corrected {
                path: file.to_path_buf(),
                before: text.into_bytes(),
                after: after.into_bytes(),
                problems,
            }]);
            if let Some(difference) = later {
                fixed.fail(refused(format!(
                    "more fixes of sqruff would damage {difference}, so only those before them were applied"
                )));
            }
        }
        Reply::Unparsed(_) => {}
        Reply::Refused(difference) => fixed.fail(refused(format!(
            "the fixes of sqruff would damage {difference}, so none of them was applied"
        ))),
        Reply::Crashed(reason) => {
            fixed.fail(refused(format!("no fix was applied, because {reason}")));
        }
        Reply::Stopped(stopped) => {
            fixed.fail(refused(format!("no fix was applied, because {stopped}")));
        }
        reply => {
            let path = crate::engine::relative(root, file);
            let reason = match reply {
                Reply::Failed(reason) => reason,
                _ => NO_ANSWER.to_owned(),
            };
            fixed.fail(anyhow!("cannot fix {path}: {reason}"));
        }
    }
    fixed
}

type Improved = (Rewritten, Option<guard::Difference>, usize);

fn solved_problems(setup: &Setup, file: &Path, before: &str, after: &str) -> Result<usize> {
    let lint = |text: &str| setup.lint(file, text);
    let (before, after) = (lint(before), lint(after));
    drop(rules::take_seen());
    let (before, after) = (before?, after?);
    let fixable = before.violations().filter(|violation| violation.fixable);
    Ok(super::solved(
        fixable.map(sqruff_lib_core::errors::SQLBaseError::rule_code),
        after
            .violations()
            .map(sqruff_lib_core::errors::SQLBaseError::rule_code),
    ))
}

fn fix_file(file: &Path, text: &str) -> Result<Improved> {
    let settings = settings(file)?;
    if Limits::new(&settings, Use::Fix)?.require(text).is_err() {
        return Ok((Rewritten::Text(text.to_owned()), None, 0));
    }
    let reader = Reader {
        path: file,
        text,
        settings,
        used_for: Use::Fix,
    };
    let read = |setup: &Setup, _: &Settings| {
        let (rewritten, later) = fix_until_it_stays(setup, file, text)?;
        let problems = match &rewritten {
            Rewritten::Text(after) if after != text => {
                solved_problems(setup, file, text, after).unwrap_or_default()
            }
            _ => 0,
        };
        Ok((rewritten, later, problems))
    };
    let failure = |_: &Setup, (rewritten, ..): &Improved| rewritten.unparsed().cloned();
    let (fixed, failed) = reader.read(read, failure)?;
    Ok(failed.map_or(fixed, |unparsed| (Rewritten::Unparsed(unparsed), None, 0)))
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
            Err(error) => Rewritten::Unparsed(Unparsed::of(error.downcast::<Left>()?.0)),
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

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Linted {
    let replies = largest_first(files, PathBuf::as_path, |file| {
        let path = crate::engine::relative(root, file);
        if let Some(left_out) = FileFailure::left_out(ENGINE, file, &path) {
            return (path, Err(left_out));
        }
        let _working = rasp_crash::working(ENGINE, file);
        let reply = rasp_write::read_to_string(file).map_or_else(
            |error| Reply::Failed(error.to_string()),
            |text| {
                let shown = path.clone();
                apart::run(Work::Lint { shown }, file, &text)
            },
        );
        (path, Ok(reply))
    });
    lint_files(replies)
}

pub(crate) fn turned_off(
    plans: &Plans<'_>,
    files: &[PathBuf],
) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let (mut off, mut on) = (Vec::new(), Vec::new());
    for file in files {
        let is_off = is_sql(&file.to_string_lossy()) && {
            let placed = plans.place(file)?;
            placed
                .plan
                .switch(Linter::Sqruff.families(&placed.home.config))
                .is_some_and(|switch| switch.is_off(&placed.rel))
        };
        if is_off { &mut off } else { &mut on }.push(file.clone());
    }
    Ok((off, on))
}

const UNREAD: &str = "sqruff/unread";
const LARGE_FILE: &str = "sqruff/large_file_skip_fail";

fn lint_files(replies: Vec<(String, Result<Reply, FileFailure>)>) -> Linted {
    let mut linted = Linted::default();
    for (path, reply) in replies {
        let reply = match reply {
            Ok(reply) => reply,
            Err(left_out) => {
                linted.failed.push(left_out);
                continue;
            }
        };
        let reason = match reply {
            Reply::Linted {
                found,
                unparsed,
                settings,
            } => {
                linted.found.extend(found);
                if let Some(settings) = settings {
                    _ = linted.settings.insert(path.clone(), settings);
                }
                unparsed
            }
            Reply::Failed(reason) | Reply::Crashed(reason) => Some(reason),
            Reply::Stopped(stopped) => Some(stopped.to_string()),
            _ => Some(NO_ANSWER.to_owned()),
        };
        linted.failed.extend(reason.map(|reason| FileFailure {
            tool: ENGINE,
            path,
            reason,
        }));
    }
    linted
}

fn lint_file(file: &Path, rel: &str, text: &str) -> Result<Reply> {
    let settings = settings(file)?;
    let found =
        |rule: String, severity: Severity, (line, column): (usize, usize), message: String| Found {
            rule: rule.into(),
            severity,
            path: rel.into(),
            line,
            column,
            end_line: line,
            end_column: column,
            message: message.into(),
            has_fix: false,
            fixes: Vec::new(),
        };
    let used = config::digest(&settings);
    if let Err(error) = Limits::new(&settings, Use::Lint)?.require(text) {
        let rule = LARGE_FILE.to_owned();
        return Ok(Reply::Linted {
            found: vec![found(rule, Severity::Error, (1, 1), error.to_string())],
            unparsed: None,
            settings: Some(used),
        });
    }
    let reader = Reader {
        path: file,
        text,
        settings: settings.clone(),
        used_for: Use::Lint,
    };
    let failure =
        |setup: &Setup, result: &Checked| result.has_errors().then(|| setup.unparsed(result.all()));
    let read = |setup: &Setup, _: &Settings| setup.lint(file, text);
    let (result, failed) = reader.read(read, failure)?;
    let chosen = dialect::remembered(file);
    let misfires = |rule: &str| {
        let chosen = chosen.as_ref();
        chosen.is_some_and(|choice| config::misfires(rule, choice, &settings, text))
    };
    let unread = result.unread.iter().map(|part| {
        let place = (part.line, part.column);
        let message = part.message.clone();
        found(UNREAD.to_owned(), Severity::Warn, place, message)
    });
    Ok(Reply::Linted {
        unparsed: failed.map(|reason| format!("it {reason}")),
        settings: (!asked_the_project(file)).then_some(used),
        found: unread
            .chain(
                result
                    .violations()
                    .filter(|violation| !misfires(violation.rule_code()))
                    .filter(|violation| {
                        violation.rule.is_some()
                            || ![UNPARSABLE, UNCLEAR_HASH].contains(&violation.description.as_str())
                    })
                    .map(|violation| {
                        let severity = if violation.warning {
                            Severity::Warn
                        } else {
                            Severity::Error
                        };
                        let mut item = found(
                            format!("sqruff/{}", violation.rule_code()),
                            severity,
                            (violation.line_no, violation.line_pos),
                            result.message(violation),
                        );
                        item.has_fix = violation.fixable;
                        item
                    }),
            )
            .collect(),
    })
}
