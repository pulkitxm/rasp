use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::linter::discovery::{PathDiscoveryOptions, paths_from_path_with_options};
use sqruff_lib::ignore::IgnoreFile;

use super::lint_cache::Linted;
use super::{Corrected, FileFailure, Fixed, Found};
use crate::diagnostic::Severity;

mod prepared;
mod rules;

use prepared::{Prepared, Use, prepared, valid_rules};

pub(crate) fn is_sql(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("sql"))
}

fn quiet() {
    if log::max_level() > log::LevelFilter::Warn {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

fn fix_text(linter: &Linter, unparsable_ok: bool, path: &Path, text: &str) -> Result<String> {
    let file = linter
        .lint_string(text, Some(path.to_string_lossy().into_owned()), true)
        .map_err(|error| anyhow!("{}", error.value))?;
    if !file.has_fixes() || (file.has_parse_or_templating_errors() && !unparsable_ok) {
        return Ok(text.to_owned());
    }
    Ok(file.fix_string())
}

fn fixes_unparsable(config: &FluffConfig) -> bool {
    config
        .get("fix_even_unparsable", "core")
        .as_bool()
        .unwrap_or(false)
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    quiet();
    let Prepared { linter, config } = &*prepared(path, Use::Format)?;
    fix_text(linter, fixes_unparsable(config), path, text)
}

pub(crate) fn in_scope(root: &Path, files: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    crate::fmt::on_large_stack(|| within_limits(root, files))?
}

fn within_limits(root: &Path, files: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    let ignore = IgnoreFile::new_from_root(root)
        .map_err(|error| anyhow!("cannot read .sqruffignore: {error}"))?;
    if prepared::settings(root).is_err() {
        return Ok(files);
    }
    let mut limits = HashMap::new();
    Ok(files
        .into_iter()
        .filter(|file| {
            if !is_sql(&file.to_string_lossy()) {
                return true;
            }
            if ignored(root, &ignore, file) {
                return false;
            }
            let limits = limits
                .entry(file.parent().map(Path::to_path_buf))
                .or_insert_with(|| Limits::new(file));
            let reason = limits.exceeded_by(file);
            if let Some(reason) = &reason {
                crate::skipped::report(file, reason);
            }
            reason.is_none()
        })
        .collect())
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

const BYTE_LIMIT: &str = "large_file_skip_byte_limit";
const CHAR_LIMIT: &str = "large_file_skip_char_limit";

struct Limits {
    bytes: Option<i128>,
    chars: Option<i128>,
}

impl Limits {
    fn new(file: &Path) -> Self {
        let config = prepared::config(file).ok();
        let limit = |key| {
            match config.as_ref()?.get(key, "core") {
                Value::Int(limit) => Some(i128::from(*limit)),
                Value::String(limit) => limit.trim().parse().ok(),
                _ => None,
            }
            .filter(|limit| *limit != 0)
        };
        Self {
            bytes: limit(BYTE_LIMIT),
            chars: limit(CHAR_LIMIT),
        }
    }

    fn exceeded_by(&self, file: &Path) -> Option<String> {
        let over = |size: usize, unit: &str, key: &str, limit: Option<i128>| {
            limit
                .filter(|limit| i128::try_from(size).is_ok_and(|size| size > *limit))
                .map(|limit| format!("{size} {unit} is over the {key} of {limit}"))
        };
        let bytes = usize::try_from(std::fs::metadata(file).ok()?.len()).ok()?;
        over(bytes, "bytes", BYTE_LIMIT, self.bytes).or_else(|| {
            let limit = self.chars?;
            let text = std::fs::read_to_string(file).ok()?;
            over(text.chars().count(), "characters", CHAR_LIMIT, Some(limit))
        })
    }
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    crate::fmt::on_large_stack(|| fix_files(root, files))
        .flatten()
        .unwrap_or_else(|error| Err(error).into())
}

fn fix_files(root: &Path, files: &[PathBuf]) -> Result<Fixed> {
    quiet();
    let Prepared { linter, config } = &*prepared(root, Use::Fix)?;
    _ = valid_rules(linter)?;
    let unparsable_ok = fixes_unparsable(config);
    let mut fixed = Fixed::default();
    for file in files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let after = prepared(file, Use::Fix)
            .and_then(|prepared| fix_text(&prepared.linter, unparsable_ok, file, &text));
        match after {
            Ok(after) => fixed.save([Corrected {
                path: file.clone(),
                before: text.into_bytes(),
                after: after.into_bytes(),
            }]),
            Err(error) => {
                let path = crate::engine::relative(root, file);
                fixed.fail(error.context(format!("cannot fix {path}")));
            }
        }
    }
    Ok(fixed)
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    crate::fmt::on_large_stack(|| lint_files(root, files))?
}

fn lint_files(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    quiet();
    _ = valid_rules(&prepared(root, Use::Lint)?.linter)?;
    let mut linted = Linted::default();
    for file in files {
        let path = crate::engine::relative(root, file);
        match lint_file(file, &path) {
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

fn lint_file(file: &Path, rel: &str) -> Result<Vec<Found>> {
    let text = std::fs::read_to_string(file)?;
    let linted = prepared(file, Use::Lint)?
        .linter
        .lint_string(&text, Some(file.to_string_lossy().into_owned()), false)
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
