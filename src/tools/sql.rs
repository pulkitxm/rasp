use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow};
use sqruff_lib::core::config::FluffConfig;
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::linter::discovery::{PathDiscoveryOptions, paths_from_path_with_options};
use sqruff_lib::ignore::IgnoreFile;

use self::fixed::{Fixed, Setup};
use self::limits::Limits;
use super::lint_cache::Linted;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;
use crate::fmt::Left;

mod fixed;
mod guard;
mod lexer;
mod limits;
mod rules;

pub(crate) fn is_sql(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("sql"))
}

fn quiet() {
    if log::max_level() > log::LevelFilter::Warn {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

fn config(root: &Path) -> Result<FluffConfig> {
    FluffConfig::from_path(root, None, false, None).map_err(|error| anyhow!("{}", error.value))
}

fn config_of(base: &FluffConfig, file: &Path) -> Result<FluffConfig> {
    base.make_child_from_path(file)
        .map_err(|error| anyhow!("{}", error.value))
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    quiet();
    let config = config_of(&config(&std::env::current_dir()?)?, path)?;
    Limits::new(&config)?.require(text)?;
    match Setup::new(config, text, true)?.fix(path, text)? {
        Fixed::Text(fixed) => Ok(fixed),
        Fixed::Unparsed(reason) => Err(Left(reason).into()),
        Fixed::Refused(difference) => Err(refused(&difference)),
    }
}

fn refused(difference: &guard::Difference) -> anyhow::Error {
    anyhow!("formatting would damage {difference}, so the file was left as it is")
}

pub(crate) fn in_scope(
    root: &Path,
    files: Vec<PathBuf>,
    stdin: Option<&str>,
) -> Result<Vec<PathBuf>> {
    crate::fmt::on_large_stack(|| within_limits(root, files, stdin))?
}

fn within_limits(root: &Path, files: Vec<PathBuf>, stdin: Option<&str>) -> Result<Vec<PathBuf>> {
    let ignore = IgnoreFile::new_from_root(root)
        .map_err(|error| anyhow!("cannot read .sqruffignore: {error}"))?;
    let Ok(config) = config(root) else {
        return Ok(files);
    };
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
        let limits = match limits.get(&parent) {
            Some(limits) => *limits,
            None => {
                let found = match config_of(&config, &file) {
                    Ok(config) => Some(Limits::new(&config)?),
                    Err(_) => None,
                };
                _ = limits.insert(parent, found);
                found
            }
        };
        let reason = limits
            .filter(|limits| !limits.fail)
            .and_then(|limits| match stdin {
                Some(text) => limits.exceeded_by_text(text),
                None => limits.exceeded_by(&file),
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

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Result<usize> {
    crate::fmt::on_large_stack(|| fix_files(root, files))?
}

fn fix_files(root: &Path, files: &[PathBuf]) -> Result<usize> {
    quiet();
    let base = config(root)?;
    let mut fixed = 0;
    for file in files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let config = config_of(&base, file)?;
        if Limits::new(&config)?.require(&text).is_err() {
            continue;
        }
        let updated = match Setup::new(config, &text, false)?.fix(file, &text)? {
            Fixed::Text(updated) => updated,
            Fixed::Unparsed(reason) => {
                crate::skipped::report(file, &format!("it {reason}"));
                continue;
            }
            Fixed::Refused(difference) => {
                crate::skipped::report(file, &refused(&difference));
                continue;
            }
        };
        if updated != text {
            crate::engine::overwrite(file, &text, &updated)?;
            fixed += 1;
        }
    }
    Ok(fixed)
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    crate::fmt::on_large_stack(|| lint_files(root, files))?
}

fn lint_files(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    quiet();
    let config = config(root)?;
    let linter = fixed::with_rules(&config, false)?;
    let mut linted = Linted::default();
    for file in files {
        let path = crate::engine::relative(root, file);
        match lint_file(&linter, &config, file, &path) {
            Ok(found) => linted.found.extend(found),
            Err(error) => linted.failed.push(FileFailure {
                tool: "sqruff",
                path,
                reason: format!("{error:#}"),
            }),
        }
    }
    Ok(linted)
}

fn lint_file(linter: &Linter, config: &FluffConfig, file: &Path, rel: &str) -> Result<Vec<Found>> {
    let source = std::fs::read_to_string(file)?;
    Limits::new(&config_of(config, file)?)?.require(&source)?;
    let text = source
        .strip_prefix(fixed::BYTE_ORDER_MARK)
        .unwrap_or(&source);
    let linted = linter
        .lint_string(text, Some(file.to_string_lossy().into_owned()), false)
        .map_err(|error| anyhow!("{}", error.value))?;
    Ok(linted
        .violations()
        .iter()
        .map(|violation| Found {
            rule: format!("sqruff/{}", violation.rule_code()),
            severity: if violation.warning {
                Severity::Warn
            } else {
                Severity::Error
            },
            path: rel.to_owned(),
            line: violation.line_no,
            column: violation.line_pos,
            end_line: violation.line_no,
            end_column: violation.line_pos,
            message: violation.description.clone(),
            fixes: Vec::new(),
        })
        .collect())
}
