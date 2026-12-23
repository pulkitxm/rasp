use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::linter::discovery::{PathDiscoveryOptions, paths_from_path_with_options};
use sqruff_lib::core::linter::linted_file::LintedFile;
use sqruff_lib::ignore::IgnoreFile;

use super::lint_cache::Linted;
use super::{Corrected, FileFailure, Fixed, Found};
use crate::diagnostic::Severity;
use crate::skipped::Skipped;

mod brackets;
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

fn with_rules(config: &FluffConfig, parse_errors: bool) -> Result<Linter> {
    let linter = Linter::new(config.clone(), None, None, parse_errors).map_err(|e| anyhow!(e))?;
    linter
        .set_ruleset(&rules::RULES)
        .map_err(|error| anyhow!("{}", error.value))?;
    Ok(linter)
}

fn linter(root: &Path, parse_errors: bool) -> Result<(Linter, FluffConfig)> {
    quiet();
    let config = config(root)?;
    Ok((with_rules(&config, parse_errors)?, config))
}

const BOM: char = '\u{feff}';

struct Unparsed {
    line: usize,
    column: usize,
    reason: String,
}

const UNPARSED: [&str; 4] = ["????", "PRS", "LXR", "TMP"];

fn first_error(file: &LintedFile) -> Option<Unparsed> {
    file.violations()
        .iter()
        .filter(|found| UNPARSED.contains(&found.rule_code()))
        .min_by_key(|found| (found.line_no, found.line_pos))
        .map(|error| Unparsed {
            line: error.line_no.max(1),
            column: error.line_pos.max(1),
            reason: error.description.trim_end_matches('.').to_owned(),
        })
}

fn fix_text(
    linter: &Linter,
    config: &FluffConfig,
    path: &Path,
    text: &str,
) -> Result<Result<String, Unparsed>> {
    let body = text.trim_start_matches(BOM);
    let file = linter
        .lint_string(body, Some(path.to_string_lossy().into_owned()), true)
        .map_err(|error| anyhow!("{}", error.value))?;
    let unparsable_ok = config
        .get("fix_even_unparsable", "core")
        .as_bool()
        .unwrap_or(false);
    if file.has_parse_or_templating_errors() && !unparsable_ok {
        return Ok(Err(first_error(&file).unwrap_or_else(|| Unparsed {
            line: 1,
            column: 1,
            reason: UNPARSABLE.to_owned(),
        })));
    }
    if !file.has_fixes() {
        return Ok(Ok(text.to_owned()));
    }
    let bom = text.get(..text.len() - body.len()).unwrap_or_default();
    Ok(Ok(format!("{bom}{}", file.fix_string())))
}

const UNPARSABLE: &str = "Unparsable section";

fn is_mistake(config: &FluffConfig, code: &str, message: &str) -> bool {
    match code {
        "????" => message.trim_end_matches('.') != UNPARSABLE,
        "LXR" => !config.get("dialect", "core").is_none(),
        _ => false,
    }
}

fn unparsed(config: &FluffConfig, text: &str, error: &Unparsed) -> anyhow::Error {
    let place = format!("{}:{}", error.line, error.column);
    let reason = &error.reason;
    let chosen = !config.get("dialect", "core").is_none();
    let tagged = ["{{", "{%", "{#"].iter().any(|tag| text.contains(tag));
    if tagged && !chosen {
        return crate::fmt::LeftAlone::new(
            "holds template tags, which sqruff cannot read; list it in .sqruffignore to leave it out",
        )
        .into();
    }
    if !tagged && brackets::never_closed(text) {
        return anyhow!("{place}: sqruff cannot parse it: {reason}");
    }
    crate::fmt::LeftAlone::new(if chosen {
        format!(
            "is not {} that sqruff can parse ({place}: {reason}); if the file is right, list it in .sqruffignore",
            config.dialect_kind().as_ref()
        )
    } else {
        format!("is not ANSI SQL ({place}: {reason}); set its `dialect` under [sqruff] in .sqruff")
    })
    .into()
}

fn only_moves_text(code: &str) -> bool {
    code.starts_with("LT") || matches!(code, "CP01" | "CP04" | "JJ01")
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    quiet();
    let mut config = config(&std::env::current_dir()?)?
        .make_child_from_path(path)
        .map_err(|error| anyhow!("{}", error.value))?;
    let allowed = with_rules(&config, true)?
        .rules()
        .map_err(|error| anyhow!("{}", error.value))?
        .iter()
        .map(|rule| rule.code())
        .filter(|code| only_moves_text(code))
        .map(|code| Value::String(code.into()))
        .collect();
    config.set_core_override("rule_allowlist", Value::Array(allowed));
    fix_text(&with_rules(&config, true)?, &config, path, text)?
        .map_err(|error| unparsed(&config, text.trim_start_matches(BOM), &error))
}

pub(crate) fn in_scope(root: &Path, files: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    crate::fmt::on_large_stack(|| within_limits(root, files))?
}

fn within_limits(root: &Path, files: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    let ignore = IgnoreFile::new_from_root(root)
        .map_err(|error| anyhow!("cannot read .sqruffignore: {error}"))?;
    let Ok(config) = config(root) else {
        return Ok(files);
    };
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
                .or_insert_with(|| Limits::new(&config, file));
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
    fn new(config: &FluffConfig, file: &Path) -> Self {
        let config = config.make_child_from_path(file).ok();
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
    let (linter, config) = linter(root, true)?;
    let mut fixed = Fixed::default();
    for file in files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        match fix_text(&linter, &config, file, &text) {
            Ok(Ok(after)) => fixed.save([Corrected {
                path: file.clone(),
                before: text.into_bytes(),
                after: after.into_bytes(),
            }]),
            Ok(Err(_)) => {}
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
    let (linter, config) = linter(root, true)?;
    let mut linted = Linted::default();
    for file in files {
        let path = crate::engine::relative(root, file);
        match lint_file(&linter, &config, file, &path) {
            Ok((found, None)) => linted.found.extend(found),
            Ok((found, Some((text, error)))) => {
                linted.found.extend(found);
                let why = unparsed(&config, &text, &error).to_string();
                linted.skipped.push(Skipped::new(&path, why));
            }
            Err(error) => linted.failed.push(FileFailure {
                tool: "sqruff",
                path,
                reason: format!("{error:#}"),
            }),
        }
    }
    if let Some(first) = linted.skipped.first() {
        let count = linted.skipped.len();
        let files = crate::style::plural(count, "SQL file");
        super::note(format!(
            "sqruff read only a part of {files}, for example {} {}",
            first.path, first.reason
        ));
    }
    Ok(linted)
}

type Parsed = (Vec<Found>, Option<(String, Unparsed)>);

fn lint_file(linter: &Linter, config: &FluffConfig, file: &Path, rel: &str) -> Result<Parsed> {
    let text = std::fs::read_to_string(file)?;
    let linted = linter
        .lint_string(
            text.trim_start_matches(BOM),
            Some(file.to_string_lossy().into_owned()),
            false,
        )
        .map_err(|error| anyhow!("{}", error.value))?;
    let is_wrong = linted
        .violations()
        .iter()
        .any(|violation| is_mistake(config, violation.rule_code(), &violation.description));
    let error = first_error(&linted).filter(|_| !is_wrong);
    let found = linted
        .violations()
        .iter()
        .filter(|violation| {
            let code = violation.rule_code();
            !UNPARSED.contains(&code) || is_mistake(config, code, &violation.description)
        })
        .map(|violation| Found {
            rule: match violation.rule_code() {
                "????" => "sqruff/PRS".to_owned(),
                code => format!("sqruff/{code}"),
            },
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
        .collect();
    let error = error.map(|error| (text.trim_start_matches(BOM).to_owned(), error));
    Ok((found, error))
}
