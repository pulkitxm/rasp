use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result, anyhow};
use rasp_swift::format::config::{Configuration as FormatConfiguration, config_path};
use rasp_swift::format::ignore::is_ignored;
use rasp_swift::lint;
use rasp_swift::lint::LintError;
use rasp_swift::lint::config::Configuration;
use rasp_swift::lint::config_file::CONFIG_FILE_NAME;
use rasp_swift::lint::options::Severity as RuleSeverity;
use rasp_swift::lint::project::{Folder, Project};
use rasp_swift::lint::written::Formatter;
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{Corrected, FileFailure, Fixed, Found, Linter, SwiftFormat, begin, note};
use crate::config::Tree;
use crate::diagnostic::Severity;
use crate::skipped::Skipped;

pub(crate) use rasp_swift::lint::config::SWIFTLINT_VERSION;

pub(crate) fn is_swift(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "swift")
}

fn swiftformat_config(path: &Path) -> Option<PathBuf> {
    let path = std::path::absolute(path).ok()?;
    let find = |name: &str| {
        path.ancestors()
            .skip(1)
            .map(|dir| dir.join(name))
            .find(|config| rasp_write::is_there(config))
    };
    find(".swiftformat").filter(|_| find(".swift-format").is_none())
}

fn by_swift_format(path: &Path) -> Result<(), crate::fmt::LeftAlone> {
    swiftformat_config(path).map_or(Ok(()), |config| {
        Err(super::project_formatter::formatted_by(
            "SwiftFormat",
            &config,
            path,
            "add a [fmt.swift] table to rasp.toml or a .swift-format file to use swift-format",
        ))
    })
}

const LINE_BREAKS: [char; 2] = ['\n', '\r'];

fn split_shebang(text: &str) -> (&str, &str) {
    let (shebang, rest) = text.split_at(text.find(LINE_BREAKS).unwrap_or(text.len()));
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix(LINE_BREAKS))
        .unwrap_or(rest);
    (shebang, rest)
}

pub(crate) fn without_shebang(text: &str) -> Cow<'_, str> {
    if text.starts_with("#!") {
        Cow::Owned(format!("\n{}", split_shebang(text).1))
    } else {
        Cow::Borrowed(text)
    }
}

pub(crate) fn format(path: &Path, text: &str, settings: Option<&SwiftFormat>) -> Result<String> {
    if settings.is_none() {
        by_swift_format(path)?;
    }
    if !text.starts_with("#!") {
        return format_code(path, text, settings);
    }
    let (shebang, rest) = split_shebang(text);
    let formatted = format_code(path, &format!("\n{rest}"), settings)?;
    if formatted.trim_start() == rest.trim_start() && rest.contains("swift-format-ignore-file") {
        return Ok(text.to_owned());
    }
    let formatted = formatted.trim_start_matches(LINE_BREAKS);
    let gap = if rest
        .trim_start_matches([' ', '\t'])
        .starts_with(LINE_BREAKS)
    {
        "\n\n"
    } else {
        "\n"
    };
    let shebang = shebang.trim_end();
    Ok(if formatted.is_empty() {
        format!("{shebang}\n")
    } else {
        format!("{shebang}{gap}{formatted}")
    })
}

fn format_code(path: &Path, text: &str, settings: Option<&SwiftFormat>) -> Result<String> {
    let is_listed = is_ignored(path).map_err(|list| anyhow!("cannot read {}", list.display()))?;
    if is_listed {
        return Err(crate::fmt::LeftAlone::new(crate::skipped::IGNORED_BY_SWIFT_FORMAT).into());
    }
    let configuration = match settings {
        Some(settings) => settings.configuration(),
        None => format_configuration(path)?,
    };
    rasp_swift::format::format(text, &configuration).map_err(|error| anyhow!("{error}"))
}

pub(crate) fn format_configuration(path: &Path) -> Result<FormatConfiguration> {
    let Some(config) = config_path(path) else {
        return Ok(FormatConfiguration::default());
    };
    let text = rasp_write::read_to_string(&config)
        .with_context(|| format!("cannot read {}", config.display()))?;
    FormatConfiguration::from_json(&text)
        .map_err(|error| anyhow!("cannot read {}: {error}", config.display()))
}

#[derive(Default)]
pub(crate) struct Layouts<'t> {
    tree: Option<&'t Tree>,
    known: Mutex<HashMap<PathBuf, Arc<FormatConfiguration>>>,
}

impl<'t> Layouts<'t> {
    pub(crate) fn of(tree: &'t Tree) -> Self {
        Self {
            tree: Some(tree),
            known: Mutex::default(),
        }
    }

    fn at(&self, file: &Path) -> Arc<FormatConfiguration> {
        let folder = file.parent().unwrap_or(file);
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = known.get(folder) {
            return Arc::clone(found);
        }
        let found = Arc::new(self.read(folder, file));
        drop(known.insert(folder.to_owned(), Arc::clone(&found)));
        drop(known);
        found
    }

    fn read(&self, folder: &Path, file: &Path) -> FormatConfiguration {
        let home = self.tree.and_then(|tree| tree.home(folder).ok());
        home.as_ref()
            .and_then(|home| home.config.fmt.swift.as_ref())
            .map(SwiftFormat::configuration)
            .or_else(|| format_configuration(file).ok())
            .unwrap_or_default()
    }
}

fn open(root: &Path) -> Result<Project> {
    let _reading = rasp_crash::reading(Linter::Swiftlint.tool(), &root.join(CONFIG_FILE_NAME));
    Project::open(root).map_err(|error| anyhow!("{error}"))
}

enum Read<T> {
    Done(T),
    Skipped,
    LeftOut(String),
    Failed(FileFailure),
}

struct Outcome<T> {
    done: Vec<T>,
    failures: Vec<FileFailure>,
    left_out: Vec<String>,
}

fn for_each<T: Send>(
    root: &Path,
    project: &Project,
    files: &[PathBuf],
    work: impl Fn(&Path, &str, &str, &Folder) -> Result<Read<T>> + Sync,
) -> Result<Outcome<T>> {
    note_problems(project.root_configuration());
    let read = |file: &PathBuf| -> Result<Read<T>> {
        let _working = match begin(Linter::Swiftlint.tool(), root, file) {
            Ok(working) => working,
            Err(failure) => return Ok(Read::Failed(failure)),
        };
        let relative = crate::engine::relative(root, file);
        let inside = match file.strip_prefix(root) {
            Ok(inside) if inside.to_str().is_none() => inside,
            _ => Path::new(&relative),
        };
        let folder = match project.folder(inside) {
            Ok(Some(folder)) => folder,
            Ok(None) => return Ok(Read::LeftOut(relative)),
            Err(broken) => {
                let path = crate::engine::relative(root, &root.join(&broken.path));
                let reason = format!(
                    "{}, so the Swift files below it were not linted",
                    broken.reason
                );
                return Ok(failed_file(path, reason));
            }
        };
        note_problems(&folder.configuration);
        let text = match rasp_write::read(file).map(String::from_utf8) {
            Ok(Ok(text)) => text,
            Ok(Err(_)) => return Ok(failed_file(relative, "it is not valid UTF-8".to_owned())),
            Err(error) => return Ok(failed_file(relative, error.to_string())),
        };
        work(file, &relative, &text, &folder)
    };
    let results: Vec<Result<Read<T>>> =
        crate::fmt::on_large_stacks(|| files.par_iter().map(read).collect())?;
    let mut done = Vec::with_capacity(files.len());
    let mut failures = Vec::new();
    let mut known = BTreeSet::new();
    let mut left_out = Vec::new();
    for result in results {
        match result? {
            Read::Done(value) => done.push(value),
            Read::Failed(failure) => {
                if known.insert((failure.path.clone(), failure.reason.clone())) {
                    failures.push(failure);
                }
            }
            Read::LeftOut(path) => left_out.push(path),
            Read::Skipped => {}
        }
    }
    if !left_out.is_empty() && left_out.len() == files.len() {
        note(format!(
            "`{CONFIG_FILE_NAME}` leaves out every Swift file here, so none was linted"
        ));
    }
    Ok(Outcome {
        done,
        failures,
        left_out,
    })
}

const fn failed_file<T>(path: String, reason: String) -> Read<T> {
    Read::Failed(FileFailure {
        tool: "swiftlint",
        path,
        reason,
    })
}

fn note_problems(configuration: &Configuration) {
    for warning in configuration.warnings() {
        note(warning.clone());
    }
    for rule in configuration.unsupported_rules() {
        note(format!(
            "the SwiftLint rule `{rule}` needs the Swift compiler, so rasp does not run it"
        ));
    }
}

const CONTRADICTION: &str =
    "it contradicts itself, so `rasp lint --fix` changed no Swift file it applies to";

pub(crate) fn fix(root: &Path, files: &[PathBuf], layouts: &Layouts<'_>) -> Fixed {
    let mut fixed = Fixed::default();
    let results = open(root).and_then(|project| {
        for_each(root, &project, files, |file, relative, text, folder| {
            let config = &folder.configuration;
            if !config.replaces_contradiction() {
                let layout = || layouts.at(file);
                let formatter = Formatter::new(&layout);
                let corrected = corrected((file, relative), text, config, &formatter);
                let corrected = corrected.transpose();
                return Ok(corrected.map_or(Read::Skipped, Read::Done));
            }
            let file = Path::new(relative);
            let contradicts = |folder: &&Path| {
                let below = folder.join(file.file_name().unwrap_or_default());
                project
                    .folder(&below)
                    .ok()
                    .flatten()
                    .is_some_and(|folder| folder.configuration.replaces_contradiction())
            };
            let folders = file.ancestors().skip(1).take_while(contradicts);
            let source = folders.last().unwrap_or_else(|| Path::new(""));
            let config = root.join(source).join(CONFIG_FILE_NAME);
            Ok(failed_file(
                crate::engine::relative(root, &config),
                CONTRADICTION.to_owned(),
            ))
        })
    });
    match results {
        Ok(results) => {
            let (done, failed): (Vec<_>, Vec<_>) =
                results.done.into_iter().partition(Result::is_ok);
            failed
                .into_iter()
                .filter_map(Result::err)
                .for_each(|error| fixed.fail(error));
            fixed.save(done.into_iter().flatten());
            let contradictions = results.failures.into_iter();
            contradictions
                .filter(|failure| failure.reason == CONTRADICTION)
                .for_each(|failure| fixed.fail(failure));
        }
        Err(error) => fixed.fail(error),
    }
    fixed
}

fn not_fixed(relative: &str, reason: &dyn std::fmt::Display) -> anyhow::Error {
    anyhow::Error::new(FileFailure {
        tool: "swiftlint",
        path: relative.to_owned(),
        reason: format!("lint --fix left it as it is: {reason}"),
    })
}

fn solved_problems(
    file: &Path,
    [before, after]: [&str; 2],
    config: &Configuration,
    formatter: &Formatter<'_>,
) -> usize {
    let check =
        |text: &str| lint::check(file, text, config, formatter).map(|checked| checked.violations);
    let (Ok(before), Ok(after)) = (check(before), check(after)) else {
        return 0;
    };
    super::solved(
        before.iter().map(|found| found.rule.as_ref()),
        after.iter().map(|found| found.rule.as_ref()),
    )
}

fn corrected(
    (file, relative): (&Path, &str),
    text: &str,
    config: &Configuration,
    formatter: &Formatter<'_>,
) -> Result<Option<Corrected>> {
    match lint::correct(file, text, config, formatter).map(|corrected| corrected.text) {
        Ok(fixed) => Ok((fixed != text).then(|| Corrected {
            problems: solved_problems(file, [text, &fixed], config, formatter),
            path: file.to_owned(),
            before: text.as_bytes().to_vec(),
            after: fixed.into_bytes(),
        })),
        Err(_)
            if matches!(
                lint::check(file, text, config, formatter),
                Err(LintError::InvalidSyntax(_))
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(not_fixed(relative, &error)),
    }
}

pub(crate) fn would_correct(
    root: &Path,
    files: &[PathBuf],
    layouts: &Layouts<'_>,
) -> Result<BTreeSet<(String, String)>> {
    let corrected = for_each(root, &open(root)?, files, |file, relative, text, folder| {
        let layout = || layouts.at(file);
        let rules = lint::correct(file, text, &folder.configuration, &Formatter::new(&layout))
            .map_or_else(|_| Vec::new(), |corrected| corrected.rules);
        let named = |rule: &str| (relative.to_owned(), format!("swiftlint/{rule}"));
        Ok(Read::Done(rules.into_iter().map(named).collect::<Vec<_>>()))
    })?;
    Ok(corrected.done.into_iter().flatten().collect())
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], layouts: &Layouts<'_>) -> Result<Linted> {
    lint_project(root, &open(root)?, files, layouts)
}

pub(crate) fn lint_with(root: &Path, files: &[PathBuf], config: &str) -> Result<Linted> {
    let project = Configuration::from_yaml(config)
        .and_then(|configuration| Project::with_configuration(root, configuration))
        .map_err(|error| anyhow!("{error}"))?;
    if let Some(reason) = project.root_configuration().broken_rules().first() {
        return Err(anyhow!("{reason}"));
    }
    lint_project(root, &project, files, &Layouts::default())
}

fn broken_rules(root: &Path, project: &Project) -> Vec<FileFailure> {
    project
        .broken_rules()
        .into_iter()
        .map(|(folder, reason)| FileFailure {
            tool: "swiftlint",
            path: crate::engine::relative(root, &root.join(folder).join(CONFIG_FILE_NAME)),
            reason,
        })
        .collect()
}

fn lint_project(
    root: &Path,
    project: &Project,
    files: &[PathBuf],
    layouts: &Layouts<'_>,
) -> Result<Linted> {
    let results = for_each(root, project, files, |file, relative, text, folder| {
        let layout = || layouts.at(file);
        let formatter = Formatter::new(&layout);
        let violations = match lint::check(file, text, &folder.configuration, &formatter) {
            Ok(checked) => {
                if !checked.rules_left_out.is_empty() {
                    note(format!(
                        "{relative} has code for another compiler version that rasp cannot read, so these rules did not check it: {}",
                        checked.rules_left_out.join(", ")
                    ));
                }
                checked.violations
            }
            Err(LintError::InvalidSyntax(error)) if error.is_nested_too_deeply() => {
                return Ok(failed_file(relative.to_owned(), error.to_string()));
            }
            Err(LintError::InvalidSyntax(error)) => {
                return Ok(Read::Done(vec![finding(
                    relative,
                    "syntax_error",
                    Severity::Error,
                    (error.line, error.column),
                    format!("this file was not linted: {}", error.message),
                )]));
            }
            Err(LintError::Unfinished(reason)) => {
                return Ok(failed_file(relative.to_owned(), reason));
            }
        };
        let violations = folder.without_known(Path::new(relative), text, violations);
        Ok(Read::Done(
            violations
                .into_iter()
                .map(|violation| {
                    finding(
                        relative,
                        &violation.rule,
                        if violation.severity == RuleSeverity::Error {
                            Severity::Error
                        } else {
                            Severity::Warn
                        },
                        (
                            violation.location.line,
                            violation.location.character.unwrap_or(1),
                        ),
                        violation.reason,
                    )
                })
                .collect(),
        ))
    })?;
    let mut found: Vec<Found> = results.done.into_iter().flatten().collect();
    found.extend(exceeded_thresholds(root, project, &found));
    let mut linted = Linted::from(found);
    linted.failed = results.failures;
    linted.failed.extend(broken_rules(root, project));
    let left_out = results.left_out.iter();
    linted.skipped = left_out
        .map(|path| Skipped::new(path, crate::skipped::LEFT_OUT_BY_SWIFTLINT))
        .collect();
    Ok(linted)
}

fn exceeded_thresholds(root: &Path, project: &Project, found: &[Found]) -> Vec<Found> {
    let exceeded = |(folder, threshold): (PathBuf, usize)| {
        let warnings = found
            .iter()
            .filter(|found| found.severity == Severity::Warn)
            .filter(|found| Path::new(&found.path).starts_with(&folder))
            .count();
        (warnings >= threshold).then(|| {
            finding(
                &crate::engine::relative(root, &root.join(folder).join(CONFIG_FILE_NAME)),
                "warning_threshold",
                Severity::Error,
                (1, 1),
                format!("Number of warnings exceeded threshold of {threshold}."),
            )
        })
    };
    project
        .thresholds()
        .into_iter()
        .filter_map(exceeded)
        .collect()
}

fn finding(
    path: &str,
    rule: &str,
    severity: Severity,
    (line, column): (usize, usize),
    message: String,
) -> Found {
    Found {
        rule: format!("swiftlint/{rule}").into(),
        severity,
        path: path.into(),
        line,
        column,
        end_line: line,
        end_column: column,
        message: message.into(),
        has_fix: true,
        fixes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_commas_that_the_formatter_writes_take_little_time() {
        let text = |count| format!("let walls = [\n{}]\n", "  [\n    1,\n  ],\n".repeat(count));
        let config = Configuration::default();
        crate::growth::in_a_straight_line("commas", 80_000, text, |text| {
            let found = lint::lint(Path::new("a.swift"), text, &config).unwrap();
            assert!(found.iter().all(|found| found.rule != "trailing_comma"));
        });
    }

    #[test]
    fn a_fix_does_not_write_over_an_edit_made_while_rasp_ran() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.swift");
        let edited = "let a = 1  \n// my edit\n";
        std::fs::write(&file, edited).unwrap();
        let config = Configuration::default();
        let layout = Arc::<FormatConfiguration>::default;
        let formatter = Formatter::new(&layout);
        let made = corrected((&file, "a.swift"), "let a = 1  \n", &config, &formatter).unwrap();
        let mut fixed = Fixed::default();
        fixed.save(made);
        assert_eq!((fixed.saves.len(), fixed.failures.len()), (0, 1));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);
        let mut fixed = Fixed::default();
        fixed.save(corrected((&file, "a.swift"), edited, &config, &formatter).unwrap());
        assert_eq!((fixed.saves.len(), fixed.failures.len()), (1, 0));
        let saved = "let a = 1\n// my edit\n";
        assert_eq!(std::fs::read_to_string(&file).unwrap(), saved);
    }
}
