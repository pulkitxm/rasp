use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::{Result, anyhow, bail};
use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::linter::discovery::{PathDiscoveryOptions, paths_from_path_with_options};
use sqruff_lib::ignore::IgnoreFile;

use super::lint_cache::Linted;
use super::{Corrected, FileFailure, Fixed, Found, WrongSetting};
use crate::diagnostic::Severity;

mod rules;
mod settings;

pub(crate) fn is_sql(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("sql"))
}

const ENGINE: &str = "sqruff";
const FIXED: &str = "sqruff fixes";
const SETTINGS: [&str; 5] = [
    ".sqruff",
    ".sqruff.ini",
    ".sqlfluff",
    "sqruff.toml",
    "pyproject.toml",
];

fn quiet() {
    if log::max_level() > log::LevelFilter::Warn {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

fn config(root: &Path) -> Result<FluffConfig> {
    reading_settings(root, || {
        let root = dunce::simplified(root);
        settings::check_files(root)?;
        let config = FluffConfig::from_path(root, None, false, None)
            .map_err(|error| anyhow!("{}", error.value))?;
        settings::check_rules(&config)?;
        Ok(config)
    })
}

fn reading_settings<T>(root: &Path, read: impl FnOnce() -> Result<T>) -> Result<T> {
    let place = SETTINGS
        .iter()
        .map(|name| root.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| root.to_path_buf());
    if let Some(crash) = rasp_crash::crash_of(ENGINE, &place) {
        rasp_crash::tell(ENGINE, &place);
        let place = match crate::engine::relative(root, &place) {
            name if name.is_empty() => root.display().to_string(),
            name => name,
        };
        bail!(
            "sqruff cannot use the settings in {place}: it crashed: {}",
            crash.reason
        );
    }
    let _working = rasp_crash::working(ENGINE, &place);
    read()
}

fn config_for(config: &FluffConfig, file: &Path) -> Result<FluffConfig> {
    let file = dunce::simplified(file);
    settings::check_files(file)?;
    let config = config
        .make_child_from_path(file)
        .map_err(|error| anyhow!("{}", error.value))?;
    settings::check_rules(&config)?;
    Ok(config)
}

#[derive(Default)]
struct SettingsFolders {
    known: HashMap<PathBuf, Option<PathBuf>>,
}

impl SettingsFolders {
    fn of(&mut self, file: &Path) -> Option<PathBuf> {
        let folder = file.parent()?;
        if let Some(known) = self.known.get(folder) {
            return known.clone();
        }
        let nearest = folder
            .ancestors()
            .find(|folder| SETTINGS.iter().any(|name| folder.join(name).exists()))
            .map(Path::to_path_buf);
        drop(self.known.insert(folder.to_path_buf(), nearest.clone()));
        nearest
    }
}

struct Folders {
    config: FluffConfig,
    settings: SettingsFolders,
    known: HashMap<Option<PathBuf>, Result<FluffConfig, Unusable>>,
}

struct Unusable {
    wrong: Option<WrongSetting>,
    reason: String,
}

impl Folders {
    fn new(config: FluffConfig) -> Self {
        Self {
            config,
            settings: SettingsFolders::default(),
            known: HashMap::new(),
        }
    }

    fn of(&mut self, file: &Path) -> Result<&FluffConfig> {
        let known = self.known.entry(self.settings.of(file)).or_insert_with(|| {
            config_for(&self.config, file).map_err(|error| Unusable {
                reason: format!("{error:#}"),
                wrong: error.downcast().ok(),
            })
        });
        known.as_ref().map_err(|unusable| {
            unusable
                .wrong
                .clone()
                .map_or_else(|| anyhow!("{}", unusable.reason), anyhow::Error::from)
        })
    }
}

fn check_own_settings(config: &FluffConfig, text: &str) -> Result<()> {
    if !text.contains("-- sqlfluff:") && !text.contains("-- sqruff:") {
        return Ok(());
    }
    settings::check_text(config, text)?;
    let mut own = config.clone();
    if own.process_raw_file_for_config(text).is_err() {
        return Ok(());
    }
    settings::check_rules(&own)?;
    let sections = |config: &FluffConfig| config.raw.get("rules").cloned().unwrap_or_default();
    let written = sections(&own);
    let known = sections(config);
    let cleared = |section: &str| {
        written
            .as_map()
            .and_then(|written| written.get(section))
            .is_none_or(|section| section.as_map().is_none())
    };
    let broken: Vec<&String> = known
        .as_map()
        .into_iter()
        .flatten()
        .filter(|(section, options)| options.as_map().is_some() && cleared(section))
        .map(|(section, _)| section)
        .collect();
    if broken.is_empty() {
        return Ok(());
    }
    drop(own.raw.insert("rules".to_owned(), known.clone()));
    let used = with_rules(&own, false)?;
    let used = used.rules().map_err(|error| anyhow!("{}", error.value))?;
    used.iter()
        .find(|rule| broken.iter().any(|section| *section == rule.config_ref()))
        .map_or(Ok(()), |rule| {
            Err(WrongSetting(format!(
                "the sqruff setting in the file names no option of {rule}: write `-- sqlfluff:rules:{rule}:OPTION:VALUE`",
                rule = rule.config_ref()
            ))
            .into())
        })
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
    let linter = reading_settings(root, || with_rules(&config, parse_errors))?;
    Ok((linter, config))
}

fn fix_text(linter: &Linter, config: &FluffConfig, path: &Path, text: &str) -> Result<String> {
    let file = linter
        .lint_string(text, Some(path.to_string_lossy().into_owned()), true)
        .map_err(|error| anyhow!("{}", error.value))?;
    let unparsable_ok = config
        .get("fix_even_unparsable", "core")
        .as_bool()
        .unwrap_or(false);
    if !file.has_fixes() || (file.has_parse_or_templating_errors() && !unparsable_ok) {
        return Ok(text.to_owned());
    }
    Ok(file.fix_string())
}

fn only_moves_text(code: &str) -> bool {
    code.starts_with("LT") || matches!(code, "CP01" | "CP04" | "JJ01")
}

const MOST_FORMATTERS: usize = 4;

struct SqlFormatter {
    above: settings::Raw,
    own: settings::Raw,
    linter: Linter,
    config: FluffConfig,
}

thread_local! {
    static FORMATTERS: RefCell<Vec<Rc<SqlFormatter>>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    quiet();
    let formatter = formatter(path)?;
    check_own_settings(&formatter.config, text)?;
    fix_text(&formatter.linter, &formatter.config, path, text)
}

fn formatter(path: &Path) -> Result<Rc<SqlFormatter>> {
    let root = std::env::current_dir()?;
    let above = reading_settings(&root, || settings::read(&root))?;
    let own = settings::read(dunce::simplified(path))?;
    let known = FORMATTERS.with_borrow(|known| {
        known
            .iter()
            .find(|known| known.above == above && known.own == own)
            .cloned()
    });
    if let Some(known) = known {
        return Ok(known);
    }
    let mut config = config_for(&config(&root)?, path)?;
    let allowed = with_rules(&config, true)?
        .rules()
        .map_err(|error| anyhow!("{}", error.value))?
        .iter()
        .map(|rule| rule.code())
        .filter(|code| only_moves_text(code))
        .map(|code| Value::String(code.into()))
        .collect();
    config.set_core_override("rule_allowlist", Value::Array(allowed));
    let formatter = Rc::new(SqlFormatter {
        above,
        own,
        linter: with_rules(&config, true)?,
        config,
    });
    FORMATTERS.with_borrow_mut(|known| {
        known.truncate(MOST_FORMATTERS - 1);
        known.insert(0, Rc::clone(&formatter));
    });
    Ok(formatter)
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
    let mut settings = SettingsFolders::default();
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
                .entry(settings.of(file))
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
        let file = dunce::simplified(file);
        let config = settings::check_files(file)
            .ok()
            .and_then(|()| config.make_child_from_path(file).ok());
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
    let mut folders = Folders::new(config);
    let mut fixed = Fixed::default();
    for file in files {
        let before = rasp_crash::kept(FIXED, file).is_some();
        let Some(_working) = rasp_crash::working(ENGINE, file) else {
            fixed.files += usize::from(before);
            continue;
        };
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let Ok(config) = folders.of(file) else {
            continue;
        };
        if check_own_settings(config, &text).is_err() {
            continue;
        }
        let saved = match fix_text(&linter, config, file, &text) {
            Ok(after) => {
                let corrected = Corrected {
                    path: file.clone(),
                    before: text.into_bytes(),
                    after: after.into_bytes(),
                };
                fixed.save_and(&corrected, || {
                    rasp_crash::keep(FIXED, file, String::new());
                })
            }
            Err(error) => {
                let path = crate::engine::relative(root, file);
                fixed.fail(error.context(format!("cannot fix {path}")));
                false
            }
        };
        if before && !saved {
            fixed.files += 1;
        }
    }
    Ok(fixed)
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    crate::fmt::on_large_stack(|| lint_files(root, files))?
}

fn lint_files(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let (linter, config) = linter(root, false)?;
    let mut folders = Folders::new(config);
    let mut linted = Linted::default();
    for file in files {
        let path = crate::engine::relative(root, file);
        if let Some(reason) = rasp_crash::left_out(ENGINE, file) {
            rasp_crash::tell(ENGINE, file);
            linted.failed.push(FileFailure {
                tool: ENGINE,
                path,
                reason,
            });
            continue;
        }
        let _working = rasp_crash::working(ENGINE, file);
        match lint_file(&linter, &mut folders, file, &path) {
            Ok(found) => linted.found.extend(found),
            Err(error) => linted.failed.push(FileFailure {
                tool: ENGINE,
                path,
                reason: format!("{error:#}"),
            }),
        }
    }
    Ok(linted)
}

fn lint_file(linter: &Linter, folders: &mut Folders, file: &Path, rel: &str) -> Result<Vec<Found>> {
    let text = std::fs::read_to_string(file)?;
    check_own_settings(folders.of(file)?, &text)?;
    let linted = linter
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_that_change_between_two_files_are_read_again() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.sql");
        for (policy, wanted) in [
            ("upper", "SELECT a FROM b\n"),
            ("lower", "select a from b\n"),
            ("upper", "SELECT a FROM b\n"),
        ] {
            let settings = format!(
                "[sqruff:rules:capitalisation.keywords]\ncapitalisation_policy = {policy}\n"
            );
            std::fs::write(folder.path().join(".sqruff"), settings).unwrap();
            assert_eq!(format(&path, "Select a From b\n").unwrap(), wanted);
        }
    }
}
