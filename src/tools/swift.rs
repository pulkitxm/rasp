use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow};
use rasp_swift::format::config::{Configuration as FormatConfiguration, config_path};
use rasp_swift::format::ignore::is_ignored;
use rasp_swift::lint;
use rasp_swift::lint::LintError;
use rasp_swift::lint::config::Configuration;
use rasp_swift::lint::config_file::CONFIG_FILE_NAME;
use rasp_swift::lint::options::Severity as RuleSeverity;
use rasp_swift::lint::project::{Folder, Project};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{Corrected, FileFailure, Fixed, Found, note};
use crate::diagnostic::Severity;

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
            .find(|config| config.is_file())
    };
    find(".swiftformat").filter(|_| find(".swift-format").is_none())
}

fn by_swift_format(path: &Path) -> Result<(), crate::fmt::LeftAlone> {
    swiftformat_config(path).map_or(Ok(()), |config| {
        Err(super::project_formatter::formatted_by(
            "SwiftFormat",
            &config,
            path,
            "add a .swift-format file to use swift-format",
        ))
    })
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    by_swift_format(path)?;
    if !text.starts_with("#!") {
        return format_code(path, text);
    }
    let is_line_break = |next: char| matches!(next, '\n' | '\r');
    let (shebang, rest) = text.split_at(text.find(is_line_break).unwrap_or(text.len()));
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix(is_line_break))
        .unwrap_or(rest);
    let formatted = format_code(path, &format!("\n{rest}"))?;
    if formatted.trim_start() == rest.trim_start() && rest.contains("swift-format-ignore-file") {
        return Ok(text.to_owned());
    }
    let formatted = formatted.trim_start_matches(is_line_break);
    let gap = if rest
        .trim_start_matches([' ', '\t'])
        .starts_with(is_line_break)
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

fn format_code(path: &Path, text: &str) -> Result<String> {
    if is_ignored(path) {
        return Ok(text.to_owned());
    }
    rasp_swift::format::format(text, &format_configuration(path)?)
        .map_err(|error| anyhow!("{error}"))
}

fn format_configuration(path: &Path) -> Result<FormatConfiguration> {
    let Some(config) = config_path(path) else {
        return Ok(FormatConfiguration::default());
    };
    let text = std::fs::read_to_string(&config)
        .with_context(|| format!("cannot read {}", config.display()))?;
    FormatConfiguration::from_json(&text)
        .map_err(|error| anyhow!("cannot read {}: {error}", config.display()))
}

fn open(root: &Path) -> Result<Project> {
    Project::open(root).map_err(|error| anyhow!("{error}"))
}

enum Read<T> {
    Done(T),
    Skipped,
    LeftOut,
    Failed(FileFailure),
}

fn for_each<T: Send>(
    root: &Path,
    project: &Project,
    files: &[PathBuf],
    work: impl Fn(&Path, &str, &str, &Folder) -> Result<Read<T>> + Sync,
) -> Result<(Vec<T>, Vec<FileFailure>)> {
    note_problems(project.root_configuration());
    let read = |file: &PathBuf| -> Result<Read<T>> {
        let relative = crate::engine::relative(root, file);
        let folder = match project.folder(Path::new(&relative)) {
            Ok(Some(folder)) => folder,
            Ok(None) => return Ok(Read::LeftOut),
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
        let text = match std::fs::read(file).map(String::from_utf8) {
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
    let mut left_out = 0;
    for result in results {
        match result? {
            Read::Done(value) => done.push(value),
            Read::Failed(failure) => {
                if known.insert((failure.path.clone(), failure.reason.clone())) {
                    failures.push(failure);
                }
            }
            Read::LeftOut => left_out += 1,
            Read::Skipped => {}
        }
    }
    if left_out > 0 && left_out == files.len() {
        note(format!(
            "`{CONFIG_FILE_NAME}` leaves out every Swift file here, so none was linted"
        ));
    }
    Ok((done, failures))
}

const fn failed_file<T>(path: String, reason: String) -> Read<T> {
    Read::Failed(FileFailure {
        tool: "swiftlint",
        path,
        reason,
    })
}

const fn stopped_file<T>(path: String, reason: String) -> Read<T> {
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

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    let mut fixed = Fixed::default();
    let results = open(root).and_then(|project| {
        if project.root_configuration().replaces_contradiction() && !files.is_empty() {
            fixed.fail(anyhow::Error::new(FileFailure {
                tool: "swiftlint",
                path: CONFIG_FILE_NAME.to_owned(),
                reason: "it contradicts itself, so `rasp lint --fix` changed no Swift file"
                    .to_owned(),
            }));
        }
        for_each(root, &project, files, |file, relative, text, folder| {
            if folder.configuration.replaces_contradiction() {
                return Ok(Read::Skipped);
            }
            Ok(
                match fix_file(file, relative, text, &folder.configuration) {
                    Ok(Some(corrected)) => Read::Done(Ok(corrected)),
                    Ok(None) => Read::Skipped,
                    Err(error) => Read::Done(Err(error)),
                },
            )
        })
    });
    match results {
        Ok((results, _)) => {
            let mut corrected = Vec::new();
            for result in results {
                match result {
                    Ok(file) => corrected.push(file),
                    Err(error) => fixed.fail(error),
                }
            }
            fixed.save(corrected);
        }
        Err(error) => fixed.fail(error),
    }
    fixed
}

fn fix_file(
    file: &Path,
    relative: &str,
    text: &str,
    config: &Configuration,
) -> Result<Option<Corrected>> {
    let fixed = match lint::fix(file, text, config) {
        Ok(fixed) => fixed,
        Err(_)
            if matches!(
                lint::check(file, text, config),
                Err(LintError::InvalidSyntax(_))
            ) =>
        {
            return Ok(None);
        }
        Err(error) => {
            return Err(anyhow::Error::new(FileFailure {
                tool: "swiftlint",
                path: relative.to_owned(),
                reason: format!("lint --fix left it as it is: {error}"),
            }));
        }
    };
    if fixed == text {
        return Ok(None);
    }
    Ok(Some(Corrected {
        path: file.to_path_buf(),
        before: text.as_bytes().to_vec(),
        after: fixed.into_bytes(),
    }))
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    lint_project(root, &open(root)?, files)
}

pub(crate) fn lint_with(root: &Path, files: &[PathBuf], config: &str) -> Result<Linted> {
    let project = Configuration::from_yaml(config)
        .and_then(|configuration| Project::with_configuration(root, configuration))
        .map_err(|error| anyhow!("{error}"))?;
    if let Some(reason) = project.root_configuration().broken_rules().first() {
        return Err(anyhow!("{reason}"));
    }
    lint_project(root, &project, files)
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

fn lint_project(root: &Path, project: &Project, files: &[PathBuf]) -> Result<Linted> {
    let (found, mut failed) = for_each(root, project, files, |file, relative, text, folder| {
        let violations = match lint::check(file, text, &folder.configuration) {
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
                return Ok(stopped_file(relative.to_owned(), error.to_string()));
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
                return Ok(stopped_file(relative.to_owned(), reason));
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
    let mut found: Vec<Found> = found.into_iter().flatten().collect();
    found.extend(exceeded_thresholds(root, project, &found));
    let mut linted = Linted::from(found);
    failed.extend(broken_rules(root, project));
    linted.failed = failed;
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
        rule: format!("swiftlint/{rule}"),
        severity,
        path: path.to_owned(),
        line,
        column,
        end_line: line,
        end_column: column,
        message,
        fixes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use rasp_swift::lint::config::Configuration;

    use super::{Fixed, fix_file};

    #[test]
    fn a_file_edited_while_it_is_fixed_keeps_the_edit() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.swift");
        let (read, edited) = ("let a = 1;\n", "let edited = 2;\n");
        let config = Configuration::default();
        let save = |text: &str| {
            let mut fixed = Fixed::default();
            fixed.save(fix_file(&file, "a.swift", text, &config).unwrap());
            (fixed.files, fixed.failures.len())
        };
        std::fs::write(&file, edited).unwrap();
        assert_eq!(save(read), (0, 1));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);
        assert_eq!(save(edited), (1, 0));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "let edited = 2\n");
    }
}
