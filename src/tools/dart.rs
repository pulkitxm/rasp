use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use rasp_dart::config::{ConfigCache, Exclusion, Note, Settings};
use rasp_dart::lint::Libraries;
use rasp_dart::{Error, Options};

use super::lint_cache::Linted;
use super::{Corrected, Fixed, Found};
use crate::diagnostic::Severity;

pub(crate) fn is_dart(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "dart")
}

pub(crate) fn is_dart_config(name: &str) -> bool {
    matches!(name, "pubspec.yaml" | "analysis_options.yaml")
}

pub(super) fn dart() -> Option<&'static PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            if let Some(path) = std::env::var_os("RASP_DART") {
                return Some(PathBuf::from(path));
            }
            let names: &[&str] = if cfg!(windows) {
                &["dart.exe", "dart.bat"]
            } else {
                &["dart"]
            };
            std::env::split_paths(&std::env::var_os("PATH")?).find_map(|dir| {
                names
                    .iter()
                    .map(|name| dir.join(name))
                    .find(|path| path.is_file())
            })
        })
        .as_ref()
}

pub(crate) fn available() -> bool {
    dart().is_some()
}

fn run(
    args: &[&str],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    let dart = dart().context("the Dart SDK is not installed; install it or set RASP_DART")?;
    let mut command = Command::new(dart);
    _ = command.args(args).current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| crate::child::blame(error, "dart", dart))
}

fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = text.get(..offset).unwrap_or(text);
    let before = before.strip_prefix('\u{feff}').unwrap_or(before);
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |line| line.encode_utf16().count())
        + 1;
    (line, column)
}

static CONFIG: LazyLock<ConfigCache> = LazyLock::new(ConfigCache::default);
static NOTES: LazyLock<Mutex<BTreeSet<Note>>> = LazyLock::new(Mutex::default);
static LIBRARIES: LazyLock<Libraries> = LazyLock::new(Libraries::default);
static UNCHECKED: LazyLock<Mutex<Unchecked>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Unchecked {
    in_places: BTreeSet<&'static str>,
    of_a_package: BTreeSet<&'static str>,
}

fn has_packages(path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .any(|dir| dir.join(".dart_tool/package_config.json").is_file())
}

fn settings(path: &Path, is_formatting: bool) -> Result<Arc<Settings>, String> {
    let settings = CONFIG.settings(path)?;
    let notes = if is_formatting {
        &settings.notes
    } else {
        &settings.lint_notes
    };
    if !notes.is_empty() {
        NOTES
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(notes.iter().cloned());
    }
    Ok(settings)
}

fn shown(file: &Path) -> String {
    let current = std::env::current_dir().unwrap_or_default();
    file.strip_prefix(&current)
        .unwrap_or(file)
        .display()
        .to_string()
}

pub(crate) fn take_notes() -> Vec<String> {
    let notes = std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner));
    let mut includes: BTreeMap<(String, bool), Vec<PathBuf>> = BTreeMap::new();
    let mut damaged = Vec::new();
    let mut projects = Vec::new();
    let mut uncertain = Vec::new();
    for note in notes {
        match note {
            Note::MissingInclude {
                include,
                file,
                is_dependency,
            } => {
                let key = (include, is_dependency);
                includes.entry(key).or_default().push(file);
            }
            Note::DamagedPackages { file } => damaged.push(file),
            Note::DamagedProject { file } => projects.push(file),
            Note::UncertainStyle { file } => uncertain.push(file),
        }
    }
    let all = |files: &[PathBuf]| match files {
        [file] => shown(file),
        [file, others @ ..] => format!("{} and {} more", shown(file), others.len()),
        [] => String::new(),
    };
    let mut notes: Vec<String> = includes
        .iter()
        .map(|((include, is_dependency), files)| {
            let remedy = match (include.starts_with("package:"), is_dependency) {
                (true, true) => "; run `dart pub get` to use them",
                (true, false) => "; add the package to pubspec.yaml and run `dart pub get` to use them",
                (false, _) => "",
            };
            format!(
                "`{include}` was not found, so its settings are missing for Dart files (included by {}){remedy}",
                all(files)
            )
        })
        .collect();
    if !damaged.is_empty() {
        notes.push(format!(
            "{} cannot be read, so the language version of Dart files comes from pubspec.yaml; run `dart pub get` to write it again",
            all(&damaged)
        ));
    }
    if !projects.is_empty() {
        notes.push(format!(
            "{} cannot be read, so rasp may not know the language version of Dart files and the versions of their lint packages",
            all(&projects)
        ));
    }
    if !uncertain.is_empty() {
        notes.push(format!(
            "rasp formats Dart files the way the newest version of a lint package asks for, and its other versions ask for another style (included by {}); run `dart pub get` to use the right one",
            all(&uncertain)
        ));
    }
    let unchecked = std::mem::take(&mut *UNCHECKED.lock().unwrap_or_else(PoisonError::into_inner));
    let named = |rules: &BTreeSet<&str>| {
        let rules: Vec<String> = rules.iter().map(|rule| format!("`{rule}`")).collect();
        rules.join(", ")
    };
    if !unchecked.of_a_package.is_empty() {
        notes.push(format!(
            "Dart files were not checked with {}, because that depends on the version of a lint package, and pubspec.yaml allows several or a nested package uses another one; run `dart pub get` or use one version to check them",
            named(&unchecked.of_a_package)
        ));
    }
    if !unchecked.in_places.is_empty() {
        notes.push(format!(
            "some places in Dart files were not checked with {}, because that needs a package or type that rasp cannot read there; run `dart pub get` and `dart analyze` to check them",
            named(&unchecked.in_places)
        ));
    }
    notes
}

const SEARCH_SHARE: u64 = 256 << 20;
const SCAN_PER_SOURCE_BYTE: u64 = 50;

struct Admitted {
    options: Options,
    time: Option<Duration>,
    _memory: crate::child::Held<'static>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    Formatting,
    Fixing,
    Linting,
}

impl Work {
    const fn share(self) -> u64 {
        match self {
            Self::Formatting | Self::Fixing => 1,
            Self::Linting => 2,
        }
    }

    const fn search(self) -> u64 {
        match self {
            Self::Formatting => SEARCH_SHARE,
            Self::Fixing | Self::Linting => 0,
        }
    }
}

fn admitted(text: &str, options: &Options, work: Work) -> Result<Admitted, Error> {
    let limits = crate::child::Limits::per_file(1);
    let share = work.share();
    let mut options = Options {
        memory_limit: limits
            .memory_bytes()
            .map(|limit| limit.saturating_mul(share)),
        ..options.clone()
    };
    let needed = {
        let _scan = crate::child::hold_memory(text.len() as u64 * SCAN_PER_SOURCE_BYTE);
        rasp_dart::estimated_memory(text, &options).map_err(|error| match error {
            Error::OverMemory { needed, limit } => Error::OverMemory {
                needed: needed.div_ceil(share),
                limit: limit.div_euclid(share),
            },
            error => error,
        })?
    };
    let memory = crate::child::hold_memory(needed.div_ceil(share).saturating_add(work.search()));
    let time = limits.duration();
    options.deadline = time.and_then(|time| Instant::now().checked_add(time));
    options.estimated_memory = Some(needed);
    Ok(Admitted {
        options,
        time,
        _memory: memory,
    })
}

fn stopped(error: Error, what: &'static str, limit: Option<Duration>) -> anyhow::Error {
    match (error, limit) {
        (Error::TimedOut, Some(limit)) => crate::child::Stopped::after(what, limit).into(),
        (error, _) => error.into(),
    }
}

pub(crate) fn format_identity(path: &Path) -> Option<u128> {
    let settings = settings(path, true).ok()?;
    let options = format!("{:?}", settings.options);
    Some(crate::cache::content(options.as_bytes()))
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let settings = settings(path, true).map_err(anyhow::Error::msg)?;
    let admitted = admitted(text, &settings.options, Work::Formatting)
        .map_err(|error| described(text, error, None))?;
    rasp_dart::format(text, &admitted.options)
        .map_err(|error| described(text, error, admitted.time))
}

fn described(text: &str, error: Error, time: Option<Duration>) -> anyhow::Error {
    match error {
        Error::Syntax { offset, message } | Error::Unsupported { offset, message } => {
            let (line, column) = position(text, offset);
            anyhow::anyhow!("line {line}, column {column}: {message}")
        }
        error => anyhow::anyhow!("{:#}", stopped(error, "the Dart formatter", time)),
    }
}

const FILES_PER_RUN: usize = 2000;
const BYTES_PER_RUN: usize = if cfg!(windows) { 24_000 } else { 200_000 };

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Analysis {
    analyzer: Option<Analyzer>,
    plugins: Option<serde_yaml_ng::Value>,
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Analyzer {
    exclude: Option<Vec<String>>,
}

pub(super) fn runs(targets: BTreeMap<PathBuf, usize>) -> Vec<Vec<PathBuf>> {
    let mut runs: Vec<Vec<PathBuf>> = Vec::new();
    let (mut size, mut length) = (0, 0);
    for (target, files) in targets {
        let bytes = target.as_os_str().len() + 3;
        size += files;
        length += bytes;
        match runs.last_mut() {
            Some(run) if size <= FILES_PER_RUN && length <= BYTES_PER_RUN => run.push(target),
            _ => {
                runs.push(vec![target]);
                (size, length) = (files, bytes);
            }
        }
    }
    runs
}

fn plugin_scope(root: &Path, file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .filter(|dir| options(dir).is_some_and(|options| options.plugins.is_some()))
        .last()
        .map(Path::to_path_buf)
}

fn options(dir: &Path) -> Option<Analysis> {
    let text = crate::engine::read_text(dir.join("analysis_options.yaml")).ok()?;
    serde_yaml_ng::from_str(&text).ok()
}

fn excluded_by(dir: &Path) -> Option<globset::GlobSet> {
    let options = options(dir)?;
    let mut set = globset::GlobSetBuilder::new();
    for pattern in options.analyzer?.exclude? {
        if let Ok(glob) = globset::GlobBuilder::new(&pattern)
            .literal_separator(true)
            .build()
        {
            _ = set.add(glob);
        }
    }
    set.build().ok()
}

pub(super) fn in_scope(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let mut options: HashMap<PathBuf, Option<globset::GlobSet>> = HashMap::new();
    files
        .iter()
        .filter(|file| {
            !file
                .ancestors()
                .skip(1)
                .take_while(|dir| dir.starts_with(root))
                .any(|dir| {
                    options
                        .entry(dir.to_path_buf())
                        .or_insert_with(|| excluded_by(dir))
                        .as_ref()
                        .zip(file.strip_prefix(dir).ok())
                        .is_some_and(|(set, rel)| {
                            rel.ancestors()
                                .filter(|part| !part.as_os_str().is_empty())
                                .any(|part| set.is_match(part))
                        })
                })
        })
        .cloned()
        .collect()
}

pub(super) fn package(file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join("pubspec.yaml").is_file())
        .map(Path::to_path_buf)
}

fn fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => field.extend(chars.next()),
            '|' => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    fields
}

fn plain(path: &str) -> String {
    path.trim_start_matches(r"\\?\").to_ascii_lowercase()
}

fn locate(root: &Path, file: &str) -> PathBuf {
    let base = plain(&root.to_string_lossy());
    let full = plain(file);
    full.strip_prefix(&base).map_or_else(
        || PathBuf::from(file),
        |rest| {
            let tail = file.get(file.len() - rest.len()..).unwrap_or(rest);
            root.join(tail.trim_start_matches(['/', '\\']))
        },
    )
}

fn finding(root: &Path, line: &str) -> Option<Found> {
    let [severity, _, code, file, line_no, column, _, message] = &fields(line)[..] else {
        return None;
    };
    let line_no: usize = line_no.parse().ok()?;
    let column: usize = column.parse().ok()?;
    let path = locate(root, file);
    if code == "INCLUDE_FILE_NOT_FOUND" && message.contains("'package:") && !has_packages(&path) {
        let path = crate::engine::relative(root, &path);
        return Some(super::unchecked::dart_rules(
            path,
            line_no,
            column,
            message.clone(),
        ));
    }
    Some(Found {
        rule: format!("dart/{}", code.to_ascii_lowercase()),
        severity: if severity == "INFO" {
            Severity::Warn
        } else {
            Severity::Error
        },
        path: crate::engine::relative(root, &path),
        line: line_no,
        column,
        end_line: line_no,
        end_column: column,
        message: message.clone(),
        fixes: Vec::new(),
    })
}

fn analyzed(output: &Output) -> Result<String> {
    if !matches!(output.status.code(), Some(0..=3)) {
        bail!("dart analyze failed: {}", super::reason(output));
    }
    Ok(String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout))
}

fn is_hidden_in(package: &Path, file: &Path) -> bool {
    file.strip_prefix(package).is_ok_and(|inside| {
        inside
            .components()
            .any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."))
    })
}

pub(crate) fn is_left_out(named: &HashSet<&Path>, file: &Path) -> bool {
    let is_linted = file
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| is_dart(name) || is_dart_config(name));
    if !is_linted {
        return false;
    }
    let root = file.ancestors().find(|dir| named.contains(dir));
    let outermost = || {
        file.ancestors()
            .skip(1)
            .filter(|dir| dir.join("pubspec.yaml").is_file())
            .last()
    };
    root.is_some_and(|root| is_hidden_in(root, file))
        && outermost().is_some_and(|package| is_hidden_in(package, file))
}

fn own_part(packages: &BTreeSet<&Path>, package: &Path, file: &Path) -> PathBuf {
    if is_hidden_in(package, file) {
        return file.to_path_buf();
    }
    let holds_another = |dir: &Path| {
        packages
            .range::<Path, _>((Bound::Excluded(dir), Bound::Unbounded))
            .next()
            .is_some_and(|next| next.starts_with(dir))
    };
    file.ancestors()
        .take_while(|part| part.starts_with(package) && !holds_another(part))
        .last()
        .unwrap_or(file)
        .to_path_buf()
}

fn syntax_findings(file: &Path, rel: &str) -> Result<Vec<Found>> {
    let settings = settings(file, false).map_err(anyhow::Error::msg)?;
    match settings.exclusion(file) {
        Exclusion::No => {}
        Exclusion::Yes => return Ok(Vec::new()),
        Exclusion::Unknown(options) => {
            return Err(anyhow::anyhow!(
                "only some versions of the lint package that {} includes leave this file out, so it was not checked; run `dart pub get` to use the right version",
                shown(&options)
            ));
        }
    }
    let text = std::fs::read_to_string(file)?;
    let linted = match admitted(&text, &settings.options, Work::Linting)
        .map_err(|error| (error, None))
        .and_then(|admitted| {
            rasp_dart::lint::lint(&text, file, &admitted.options, &settings, &LIBRARIES)
                .map_err(|error| (error, admitted.time))
        }) {
        Ok(linted) => linted,
        Err((Error::Syntax { offset, message }, _)) => {
            let (line, column) = position(&text, offset);
            return Ok(vec![Found {
                rule: "dart/syntax_error".to_owned(),
                severity: Severity::Error,
                path: rel.to_owned(),
                line,
                column,
                end_line: line,
                end_column: column,
                message,
                fixes: Vec::new(),
            }]);
        }
        Err((error, time)) => return Err(stopped(error, "the Dart rules", time)),
    };
    {
        let mut unchecked = UNCHECKED.lock().unwrap_or_else(PoisonError::into_inner);
        unchecked.in_places.extend(&linted.uncertain);
        unchecked.of_a_package.extend(&settings.uncertain_rules);
    }
    Ok(linted
        .findings
        .into_iter()
        .map(|finding| Found {
            severity: match settings.rules.severity(finding.rule) {
                rasp_dart::lint::Severity::Info => Severity::Warn,
                _ => Severity::Error,
            },
            rule: format!("dart/{}", finding.rule),
            path: rel.to_owned(),
            line: finding.line,
            column: finding.column,
            end_line: finding.end_line,
            end_column: finding.end_column,
            message: finding.message,
            fixes: Vec::new(),
        })
        .collect())
}

enum Attempt {
    Unchanged,
    Changed(Corrected),
    Refused(Error),
}

fn fixed(file: &Path) -> Result<Attempt> {
    let settings = settings(file, false).map_err(anyhow::Error::msg)?;
    if settings.exclusion(file) != Exclusion::No {
        return Ok(Attempt::Unchanged);
    }
    let Ok(before) = std::fs::read_to_string(file) else {
        return Ok(Attempt::Unchanged);
    };
    let admitted = admitted(&before, &settings.options, Work::Fixing)?;
    match rasp_dart::lint::fix(&before, file, &admitted.options, &settings, &LIBRARIES) {
        Ok(after) if after == before => Ok(Attempt::Unchanged),
        Ok(after) => Ok(Attempt::Changed(Corrected {
            path: file.to_path_buf(),
            before: before.into_bytes(),
            after: after.into_bytes(),
        })),
        Err(error @ Error::TooManyRounds) => Ok(Attempt::Refused(error)),
        Err(error) => Err(stopped(error, "the fixes of the Dart rules", admitted.time)),
    }
}

fn in_parallel<T: Send>(
    root: &Path,
    files: &[PathBuf],
    work: impl Fn(&Path) -> Result<T> + Sync,
) -> Vec<(String, Result<T>)> {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let results = super::run_bounded(files.iter().collect(), cores, |file| work(file));
    files
        .iter()
        .zip(results)
        .map(|(file, result)| {
            let stopped = |_| Err(anyhow::anyhow!("the Dart rules stopped early"));
            (
                crate::engine::relative(root, file),
                result.unwrap_or_else(stopped),
            )
        })
        .collect()
}

fn sources(files: &[PathBuf]) -> Vec<PathBuf> {
    files
        .iter()
        .filter(|file| file.to_str().is_some_and(is_dart))
        .cloned()
        .collect()
}

pub(super) fn fix_syntax(root: &Path, files: &[PathBuf]) -> Fixed {
    let mut fixed_files = Fixed::default();
    for (path, result) in in_parallel(root, &sources(&in_scope(root, files)), fixed) {
        match result {
            Ok(Attempt::Unchanged) => {}
            Ok(Attempt::Changed(corrected)) => fixed_files.save([corrected]),
            Ok(Attempt::Refused(reason)) => {
                fixed_files.note(format!("{path} was not fixed, because {reason}"));
            }
            Err(reason) => fixed_files.fail(reason.context(path)),
        }
    }
    fixed_files
}

fn lint_syntax(root: &Path, files: &[PathBuf]) -> Linted {
    let mut linted = Linted::from(Vec::new());
    let results = in_parallel(root, &sources(files), |file| {
        syntax_findings(file, &crate::engine::relative(root, file))
    });
    for (path, result) in results {
        match result {
            Ok(found) => linted.found.extend(found),
            Err(reason) => linted.failed.push(super::FileFailure {
                tool: super::Linter::Dart.runner(),
                path,
                reason: format!("{reason:#}"),
            }),
        }
    }
    if !files.is_empty() {
        linted
            .absent
            .push(super::missing::Absent::dart(files.to_vec()));
    }
    linted
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let files = in_scope(root, files);
    if !available() {
        return Ok(lint_syntax(root, &files));
    }
    let wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let mut scopes: BTreeMap<&Path, Option<PathBuf>> = BTreeMap::new();
    let mut packages = Vec::with_capacity(files.len());
    for file in &files {
        let scope = scopes
            .entry(file.parent().unwrap_or(root))
            .or_insert_with(|| plugin_scope(root, file));
        packages.push(
            scope
                .clone()
                .or_else(|| package(file))
                .unwrap_or_else(|| file.clone()),
        );
    }
    let all: BTreeSet<&Path> = packages.iter().map(PathBuf::as_path).collect();
    let mut targets: BTreeMap<PathBuf, usize> = BTreeMap::new();
    for (file, package) in files.iter().zip(&packages) {
        *targets.entry(own_part(&all, package, file)).or_default() += 1;
    }
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for run_targets in runs(targets) {
        let mut args = vec!["analyze".to_owned(), "--format=machine".to_owned()];
        args.extend(
            run_targets
                .iter()
                .map(|target| target.display().to_string()),
        );
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = run(
            &args,
            None,
            root,
            crate::child::Limits::per_file(files.len()),
        )?;
        let text = analyzed(&output)?;
        let findings: Vec<Found> = text
            .lines()
            .filter_map(|line| finding(root, line))
            .collect();
        if findings.is_empty() && !output.status.success() {
            let hint = if output.stderr.trim_ascii().is_empty() {
                "; `dart analyze` without a format shows why, often a broken analysis_options.yaml"
            } else {
                ""
            };
            bail!("dart analyze failed: {}{hint}", super::reason(&output));
        }
        for item in findings {
            let is_wanted = if super::unchecked::is_marker(&item) {
                let folder = Path::new(&item.path).parent();
                wanted
                    .iter()
                    .any(|file| folder.is_some_and(|folder| Path::new(file).starts_with(folder)))
            } else {
                wanted.contains(&item.path)
            };
            if is_wanted {
                if seen.insert((
                    item.path.clone(),
                    item.line,
                    item.column,
                    item.rule.clone(),
                    item.message.clone(),
                )) {
                    found.push(item);
                }
            } else if item.path.ends_with("analysis_options.yaml")
                && !super::unchecked::is_marker(&item)
            {
                super::note(format!(
                    "dart analyze does not use all of {}:{}: {}",
                    item.path, item.line, item.message
                ));
            }
        }
    }
    Ok(found.into())
}

#[cfg(test)]
mod tests {
    use rasp_dart::Options;

    use super::{BYTES_PER_RUN, FILES_PER_RUN, SEARCH_SHARE, Work, admitted, runs};

    #[test]
    fn a_file_keeps_its_memory_until_it_is_done() {
        let source = "var a = 1;\n";
        let formatting = admitted(source, &Options::default(), Work::Formatting);
        assert!(formatting.is_ok());
        assert!(crate::child::held_memory() > SEARCH_SHARE);
        drop(formatting);
        let linting = admitted(source, &Options::default(), Work::Linting);
        assert!(linting.is_ok_and(|admitted| admitted.options.estimated_memory > Some(0)));
    }

    #[test]
    fn packages_are_spread_over_runs_by_their_number_of_files() {
        let targets = [
            ("a", 1),
            ("b", FILES_PER_RUN - 1),
            ("c", 1),
            ("d", FILES_PER_RUN * 3),
            ("e", 5),
            ("f", 6),
        ];
        let names: Vec<Vec<String>> =
            runs(targets.map(|(name, files)| (name.into(), files)).into())
                .iter()
                .map(|run| {
                    run.iter()
                        .map(|target| target.display().to_string())
                        .collect()
                })
                .collect();
        assert_eq!(
            names,
            [vec!["a", "b"], vec!["c"], vec!["d"], vec!["e", "f"]]
        );
    }

    #[test]
    fn the_paths_of_one_run_fit_in_a_command_line() {
        let folder = "folder/".repeat(20);
        let targets = (0..4000).map(|at| (format!("{folder}{at:04}.dart").into(), 0));
        let runs = runs(targets.collect());
        assert_eq!(runs.iter().map(Vec::len).sum::<usize>(), 4000);
        assert!(runs.len() > 1, "one run got every path");
        for run in &runs {
            let bytes: usize = run.iter().map(|path| path.as_os_str().len() + 3).sum();
            assert!(bytes <= BYTES_PER_RUN, "{bytes}");
        }
    }
}
