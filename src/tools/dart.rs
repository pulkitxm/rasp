use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use rasp_dart::config::{ConfigCache, Exclusion, Note, Settings};
use rasp_dart::lint::Libraries;
use rasp_dart::{Error, Options, Version};
use regex::Regex;
use rustc_hash::FxHashSet;

use super::dart_runs::{self, Target};
use super::lint_cache::Linted;
use super::{Corrected, Fixed, Found};
use crate::diagnostic::Severity;
use crate::skipped::Skipped;
use crate::text::Text;

pub(crate) fn is_dart(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| rasp_dart::is_dart_extension(ext))
}

pub(crate) fn is_dart_config(name: &str) -> bool {
    matches!(name, "pubspec.yaml" | "analysis_options.yaml")
}

pub(super) fn dart() -> Option<&'static PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            if let Some(path) = crate::variables::path("RASP_DART") {
                return Some(path);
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
    path.ancestors().skip(1).any(has_resolved)
}

fn has_resolved(folder: &Path) -> bool {
    rasp_write::is_there(&folder.join(".dart_tool/package_config.json"))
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
    let mut newer = None;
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
            Note::NewerLanguage { version } => newer = newer.max(Some(version)),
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
    if let Some(Version { major, minor }) = newer {
        let latest = Version::LATEST;
        notes.push(format!(
            "some Dart files ask for language version {major}.{minor}, and rasp read them with the rules of {}.{}, the newest it knows",
            latest.major, latest.minor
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
    options.deadline = time.and_then(|time| rasp_write::watched_time().checked_add(time));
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

const OPTIONS: &str = "analysis_options.yaml";
pub(super) const EXCLUDED: &str = "left out by analysis_options.yaml";

struct Analysis {
    include: Option<serde_yaml_ng::Value>,
    exclude: Vec<String>,
    has_plugins: bool,
}

impl From<&serde_yaml_ng::Value> for Analysis {
    fn from(options: &serde_yaml_ng::Value) -> Self {
        let set = |key: &str| options.get(key).filter(|value| !value.is_null());
        let exclude = set("analyzer").and_then(|analyzer| analyzer.get("exclude")?.as_sequence());
        let exclude = exclude.into_iter().flatten();
        Self {
            include: set("include").cloned(),
            exclude: exclude
                .filter_map(|pattern| pattern.as_str().map(str::to_owned))
                .collect(),
            has_plugins: set("plugins").is_some(),
        }
    }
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
        .filter(|dir| options(dir).is_some_and(|options| options.has_plugins))
        .last()
        .map(Path::to_path_buf)
}

fn options(dir: &Path) -> Option<Analysis> {
    parsed(&dir.join(OPTIONS))
}

fn parsed(file: &Path) -> Option<Analysis> {
    let text = rasp_write::own_text(file)?;
    let options: serde_yaml_ng::Value = serde_yaml_ng::from_str(&text).ok()?;
    Some(Analysis::from(&options))
}

fn is_unreadable(file: &Path) -> bool {
    rasp_write::own_text(file)
        .is_some_and(|text| serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text).is_err())
}

fn reads_unreadable(options: &Path) -> bool {
    let folder = options.parent().unwrap_or_else(|| Path::new(""));
    option_files(folder).iter().any(|file| is_unreadable(file))
}

struct Excludes {
    set: globset::GlobSet,
    by_character: BTreeSet<usize>,
}

impl Excludes {
    fn of(&self, folder: &Path, file: &Path) -> impl Iterator<Item = usize> {
        let rel = file.strip_prefix(folder).unwrap_or_else(|_| Path::new(""));
        rel.ancestors()
            .filter(|part| !part.as_os_str().is_empty() && self.set.is_match(part))
            .flat_map(move |part| {
                let is_plain = part.as_os_str().is_ascii();
                let found = self.set.matches(part).into_iter();
                found.filter(move |at| is_plain || !self.by_character.contains(at))
            })
    }

    fn matches(&self, folder: &Path, file: &Path) -> bool {
        self.of(folder, file).next().is_some()
    }
}

fn excluded(options: &Analysis) -> Option<Excludes> {
    let mut set = globset::GlobSetBuilder::new();
    let mut by_character = BTreeSet::new();
    let patterns = options.exclude.iter();
    let globs = patterns
        .filter_map(|pattern| understood(pattern))
        .filter_map(|pattern| {
            let mut glob = globset::GlobBuilder::new(&pattern);
            glob.literal_separator(true).build().ok()
        });
    for (at, glob) in globs.enumerate() {
        if glob.glob().contains(['?', '[']) {
            _ = by_character.insert(at);
        }
        _ = set.add(glob);
    }
    Some(Excludes {
        set: set.build().ok()?,
        by_character,
    })
}

fn understood(pattern: &str) -> Option<String> {
    static ALIKE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"^(?:[^\[\]()\\]|\[[!^]?(?:[0-9A-Za-z_](?:-[0-9A-Za-z_])?)+-?\])*$").ok()
    });
    let is_read_alike = ALIKE.as_ref().is_some_and(|alike| alike.is_match(pattern))
        && pattern.matches('{').count() == pattern.matches('}').count();
    let parts = pattern.split('/').enumerate();
    let parts = parts.filter(|(at, part)| *at == 0 || !part.is_empty());
    let parts: Vec<String> = parts.map(|(_, part)| crossing(part)).collect();
    let joined = parts.join("/").replace("[!", "[!/").replace("[^", "[!/");
    is_read_alike.then_some(joined)
}

fn crossing(part: &str) -> String {
    let mut depth = 0;
    let has_plain_comma = part.chars().any(|c| {
        depth += match c {
            '{' => 1,
            '}' => -1,
            _ => 0,
        };
        depth < 0 || depth == 0 && c == ','
    });
    match part.split_once("**").filter(|_| part != "**") {
        Some((before, after)) if depth == 0 && !has_plain_comma => {
            let after = after.replace("**", "*");
            format!("{{{before}*{after},{before}*/**/*{after}}}")
        }
        _ => part.to_owned(),
    }
}

fn judged<'a>(folder: &Path, file: &'a Path) -> &'a Path {
    let mut judged = file;
    let mut resolved = None;
    for dir in file.ancestors().skip(1).take_while(|dir| *dir != folder) {
        if has_resolved(dir) {
            resolved = Some(dir);
        }
        if resolved.is_some() && rasp_write::is_file(&dir.join(OPTIONS)) {
            judged = resolved.take().unwrap_or(judged);
        }
    }
    judged
}

#[derive(Default)]
pub(super) struct Included(BTreeMap<PathBuf, Option<Vec<Excludes>>>);

impl Included {
    fn excludes(&mut self, folder: &Path) -> Option<&[Excludes]> {
        self.0
            .entry(folder.to_path_buf())
            .or_insert_with(|| {
                let has_options = rasp_write::is_there(&folder.join(OPTIONS));
                has_options.then(|| included_excludes(folder))
            })
            .as_deref()
    }

    fn leaves_out_package(&mut self, holder: &Path, package: &Path) -> bool {
        let mut between = package.ancestors().take_while(|folder| *folder != holder);
        package != holder
            && package.starts_with(holder)
            && !between.any(|folder| rasp_write::is_there(&folder.join(OPTIONS)))
            && package
                .parent()
                .is_some_and(|parent| self.leaves_out(holder, parent))
    }

    pub(super) fn leaves_out(&mut self, target: &Path, file: &Path) -> bool {
        for folder in file.ancestors().skip(1) {
            let Some(sets) = self.excludes(folder) else {
                continue;
            };
            let is_hidden = |set: &Excludes| {
                let ignored: BTreeSet<usize> = set.of(folder, target).collect();
                let is_named = |path| set.of(folder, path).any(|at| !ignored.contains(&at));
                is_named(file) && is_named(judged(folder, file))
            };
            if sets.iter().any(is_hidden) {
                return true;
            }
            if target.starts_with(folder) {
                break;
            }
        }
        false
    }
}

#[derive(serde::Deserialize)]
struct Packages {
    packages: Vec<Package>,
}

#[derive(serde::Deserialize)]
struct Package {
    name: String,
    #[serde(rename = "rootUri")]
    root: String,
    #[serde(rename = "packageUri")]
    lib: Option<String>,
}

fn located(folder: &Path, uri: &str) -> Option<PathBuf> {
    if uri.starts_with("file:") {
        return url::Url::parse(uri).ok()?.to_file_path().ok();
    }
    let path = percent_encoding::percent_decode_str(uri)
        .decode_utf8()
        .ok()?;
    Some(super::tidy_sources::cleaned(&folder.join(&*path)))
}

fn included(dir: &Path, folder: &Path, uri: &str) -> Option<PathBuf> {
    let Some(inside) = uri.strip_prefix("package:") else {
        return located(folder, uri);
    };
    let (name, file) = inside.split_once('/')?;
    let tool = dir
        .ancestors()
        .map(|dir| dir.join(".dart_tool"))
        .find(|dir| rasp_write::is_there(&dir.join("package_config.json")))?;
    let text = rasp_write::own_text(&tool.join("package_config.json"))?;
    let listed: Packages = serde_json::from_str(&text).ok()?;
    let package = listed
        .packages
        .into_iter()
        .find(|package| package.name == name)?;
    let root = located(&tool, &package.root)?;
    located(&located(&root, package.lib.as_deref().unwrap_or(""))?, file)
}

fn option_files(dir: &Path) -> Vec<PathBuf> {
    included_files(dir, dir).0
}

fn included_files(dir: &Path, package: &Path) -> (Vec<PathBuf>, bool) {
    let mut files = vec![dir.join(OPTIONS)];
    let mut is_complete = true;
    let mut at = 0;
    while let Some(file) = files.get(at).cloned() {
        at += 1;
        let Some(include) = parsed(&file).and_then(|options| options.include) else {
            continue;
        };
        let folder = file.parent().unwrap_or(dir);
        let several = include.as_sequence().map_or(&[][..], Vec::as_slice);
        let named = std::iter::once(&include)
            .chain(several)
            .filter_map(serde_yaml_ng::Value::as_str);
        for uri in named {
            let file = included(package, folder, uri);
            is_complete &=
                !uri.starts_with("package:") || file.as_deref().is_some_and(rasp_write::is_file);
            files.extend(file.filter(|file| !files.contains(file)));
        }
    }
    (files, is_complete)
}

fn has_its_rules(file: &Path) -> bool {
    let folder = file.parent().unwrap_or(file);
    let package = package(file).unwrap_or_else(|| folder.to_path_buf());
    let mut above = folder.ancestors();
    above
        .find(|dir| rasp_write::is_file(&dir.join(OPTIONS)))
        .is_none_or(|dir| included_files(dir, &package).1)
}

fn is_met(root: &Path, item: &Found, wanted: &BTreeSet<String>) -> bool {
    let Some(folder) = item.path.strip_suffix(OPTIONS) else {
        return false;
    };
    let mut below = wanted
        .iter()
        .filter(|rel| is_dart(rel) && rel.starts_with(folder))
        .peekable();
    below.peek().is_some() && below.all(|rel| has_its_rules(&root.join(rel)))
}

fn included_excludes(dir: &Path) -> Vec<Excludes> {
    let files = option_files(dir).into_iter().skip(1);
    files.filter_map(|file| excluded(&parsed(&file)?)).collect()
}

pub(super) fn in_scope(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let mut options: HashMap<PathBuf, Option<Excludes>> = HashMap::new();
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
                        .or_insert_with(|| excluded(&self::options(dir)?))
                        .as_ref()
                        .is_some_and(|set| {
                            set.matches(dir, file) && set.matches(dir, judged(dir, file))
                        })
                })
        })
        .cloned()
        .collect()
}

pub(super) fn package(file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|dir| rasp_write::is_there(&dir.join("pubspec.yaml")))
        .map(Path::to_path_buf)
}

fn fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => field.extend(chars.next().map(|escaped| match escaped {
                'n' => '\n',
                'r' => '\r',
                other => other,
            })),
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
    Some(Found {
        rule: format!("dart/{}", code.to_ascii_lowercase()).into(),
        severity: if severity == "INFO" {
            Severity::Warn
        } else {
            Severity::Error
        },
        path: crate::engine::relative(root, &path).into(),
        line: line_no,
        column,
        end_line: line_no,
        end_column: column,
        message: message.replace(['\n', '\r'], " ").into(),
        has_fix: true,
        fixes: Vec::new(),
    })
}

fn analyzed(output: &Output) -> Result<String> {
    if !matches!(output.status.code(), Some(0..=3)) {
        bail!("dart analyze failed: {}", super::reason(output));
    }
    let text = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    if !output.status.success() && !text.lines().any(|line| fields(line).len() == 8) {
        let hint = if output.stderr.trim_ascii().is_empty() {
            "; `dart analyze` without a format shows why, often a broken analysis_options.yaml"
        } else {
            ""
        };
        bail!("dart analyze failed: {}{hint}", super::reason(output));
    }
    let is_told = |line: &str| fields(line).len() == 8;
    let printed = String::from_utf8_lossy(&output.stdout);
    let mut lines = printed.lines().filter(|line| !line.trim().is_empty());
    if lines.any(|line| starts_a_finding(line) && !is_told(line))
        || !printed.trim().is_empty() && !printed.lines().any(is_told)
    {
        bail!("dart analyze failed: its report cannot be read");
    }
    Ok(text)
}

fn starts_a_finding(line: &str) -> bool {
    ["ERROR|", "WARNING|", "INFO|"]
        .iter()
        .any(|level| line.starts_with(level))
}

fn not_text(root: &Path, rel: &str) -> Option<super::FileFailure> {
    if !is_dart(rel) {
        return None;
    }
    let bytes = rasp_write::own_file(&root.join(rel))?;
    std::str::from_utf8(&bytes)
        .is_err()
        .then(|| super::FileFailure {
            tool: "dart",
            path: rel.to_owned(),
            reason: "it is not UTF-8 text, and Dart reports nothing for such a file".to_owned(),
        })
}

fn is_hidden_in(package: &Path, file: &Path) -> bool {
    file.strip_prefix(package).is_ok_and(|inside| {
        inside
            .components()
            .any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."))
    })
}

pub(crate) fn is_left_out(named: &FxHashSet<&Path>, file: &Path) -> bool {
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
            .filter(|dir| rasp_write::is_there(&dir.join("pubspec.yaml")))
            .last()
    };
    root.is_some_and(|root| is_hidden_in(root, file))
        && outermost().is_some_and(|package| is_hidden_in(package, file))
}

fn options_above(root: &Path, files: &[PathBuf]) -> BTreeSet<String> {
    let folders: BTreeSet<&Path> = files
        .iter()
        .flat_map(|file| file.ancestors().skip(1))
        .filter(|dir| dir.starts_with(root))
        .collect();
    folders
        .into_iter()
        .map(|dir| crate::engine::relative(root, &dir.join(OPTIONS)))
        .collect()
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
    let text = rasp_write::read_to_string(file)?;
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
                rule: "dart/syntax_error".into(),
                severity: Severity::Error,
                path: rel.into(),
                line,
                column,
                end_line: line,
                end_column: column,
                message: message.into(),
                fixes: Vec::new(),
                has_fix: false,
            }]);
        }
        Err((error, time)) => return Err(stopped(error, RULES, time)),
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
            rule: format!("dart/{}", finding.rule).into(),
            path: rel.into(),
            line: finding.line,
            column: finding.column,
            end_line: finding.end_line,
            end_column: finding.end_column,
            message: finding.message.into(),
            fixes: Vec::new(),
            has_fix: true,
        })
        .collect())
}

const RULES: &str = "the Dart rules";

enum Attempt {
    Unchanged,
    Changed(Corrected),
    Refused(Error),
}

fn fixed(file: &Path) -> Result<Attempt> {
    let Some(_working) = rasp_crash::working(RULES, file) else {
        return Ok(Attempt::Unchanged);
    };
    let settings = settings(file, false).map_err(anyhow::Error::msg)?;
    if settings.exclusion(file) != Exclusion::No {
        return Ok(Attempt::Unchanged);
    }
    let Some(before) = rasp_write::own_utf8(file) else {
        return Ok(Attempt::Unchanged);
    };
    let admitted = admitted(&before, &settings.options, Work::Fixing)?;
    match rasp_dart::lint::fix(&before, file, &admitted.options, &settings, &LIBRARIES) {
        Ok(after) if after == before => Ok(Attempt::Unchanged),
        Ok(after) => Ok(Attempt::Changed(Corrected {
            problems: {
                let lint = |text: &str| {
                    let options = &admitted.options;
                    rasp_dart::lint::lint(text, file, options, &settings, &LIBRARIES)
                        .map_or_else(|_| Vec::new(), |linted| linted.findings)
                };
                let (before, after) = (lint(&before), lint(&after));
                super::solved(
                    before.iter().map(|finding| finding.rule),
                    after.iter().map(|finding| finding.rule),
                )
            },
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

fn corrected_rules(root: &Path, file: &Path) -> Result<Vec<(String, String)>> {
    let Attempt::Changed(corrected) = fixed(file)? else {
        return Ok(Vec::new());
    };
    let text = String::from_utf8(corrected.after)?;
    let settings = settings(file, false).map_err(anyhow::Error::msg)?;
    let admitted = admitted(&text, &settings.options, Work::Linting)?;
    let left = rasp_dart::lint::lint(&text, file, &admitted.options, &settings, &LIBRARIES)?;
    let rel = crate::engine::relative(root, file);
    let mut before: BTreeMap<Text, usize> = BTreeMap::new();
    for found in syntax_findings(file, &rel)? {
        *before.entry(found.rule).or_default() += 1;
    }
    let still = |rule: &str| {
        let findings = left.findings.iter();
        findings
            .filter(|finding| rule.strip_prefix("dart/") == Some(finding.rule))
            .count()
    };
    Ok(before
        .into_iter()
        .filter(|(rule, count)| still(rule) < *count)
        .map(|(rule, _)| (rel.clone(), rule.into()))
        .collect())
}

pub(super) fn would_correct(root: &Path, files: &[PathBuf]) -> Result<BTreeSet<(String, String)>> {
    anyhow::ensure!(dart().is_none(), "`dart fix` corrects these files");
    let mut made = BTreeSet::new();
    let files = sources(&in_scope(root, files));
    for (_, rules) in in_parallel(root, &files, |file| corrected_rules(root, file)) {
        made.extend(rules?);
    }
    Ok(made)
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
        let _working = super::begin(RULES, root, file)?;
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

fn drop_left_out(
    root: &Path,
    targets: &mut BTreeMap<PathBuf, Target>,
    included: &mut Included,
    wanted: &mut BTreeSet<String>,
) {
    let holders: BTreeSet<PathBuf> = targets.keys().cloned().collect();
    targets.retain(|path, target| {
        let is_out = path
            .ancestors()
            .filter(|folder| holders.contains(*folder))
            .any(|holder| included.leaves_out_package(holder, path));
        if is_out {
            for file in &target.files {
                _ = wanted.remove(&crate::engine::relative(root, file));
            }
        }
        !is_out
    });
}

fn left_out(root: &Path, files: &[PathBuf], wanted: &BTreeSet<String>) -> Vec<Skipped> {
    files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .filter(|rel| !wanted.contains(rel))
        .map(|rel| Skipped::by_design(&rel, EXCLUDED))
        .collect()
}

pub(crate) fn lint(root: &Path, named: &[PathBuf]) -> Result<Linted> {
    let files = in_scope(root, named);
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    if !available() {
        wanted.extend(files.iter().map(|file| crate::engine::relative(root, file)));
        let mut linted = lint_syntax(root, &files);
        linted.skipped.extend(left_out(root, named, &wanted));
        return Ok(linted);
    }
    let mut included = Included::default();
    let mut targets: BTreeMap<PathBuf, Target> = BTreeMap::new();
    let mut scopes: BTreeMap<&Path, Option<PathBuf>> = BTreeMap::new();
    for file in &files {
        let scope = scopes
            .entry(file.parent().unwrap_or(root))
            .or_insert_with(|| plugin_scope(root, file));
        let whole = scope.is_some();
        let path = scope.clone().or_else(|| package(file)).map_or_else(
            || file.clone(),
            |holder| dart_runs::dot_part(&holder, file).unwrap_or(holder),
        );
        if included.leaves_out(&path, file) {
            continue;
        }
        _ = wanted.insert(crate::engine::relative(root, file));
        targets
            .entry(path.clone())
            .or_insert_with(|| Target::new(path, whole))
            .files
            .push(file.clone());
    }
    drop_left_out(root, &mut targets, &mut included, &mut wanted);
    let (with_plugins, plain): (Vec<Target>, Vec<Target>) =
        dart_runs::merged(targets, FILES_PER_RUN, |holder, target| {
            let mut files = target.files.iter();
            files.any(|file| included.leaves_out(holder, file))
        })
        .into_iter()
        .partition(|target| target.whole);
    let sizes = plain
        .iter()
        .map(|target| (target.path.clone(), target.files.len()))
        .collect();
    let mut plain: BTreeMap<PathBuf, Target> = plain
        .into_iter()
        .map(|target| (target.path.clone(), target))
        .collect();
    let runs = runs(sizes)
        .into_iter()
        .map(|run| run.iter().filter_map(|path| plain.remove(path)).collect())
        .chain(with_plugins.into_iter().map(|target| vec![target]))
        .collect();
    let options = options_above(root, &files);
    let analyze = |run: &[Target]| {
        let mut args = vec!["analyze".to_owned(), "--format=machine".to_owned()];
        args.extend(run.iter().map(|target| target.path.display().to_string()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let limits = crate::child::Limits::per_file(dart_runs::size(run));
        analyzed(&self::run(&args, None, root, limits)?)
    };
    let mut analyzed = dart_runs::analyze(runs, analyze);
    if let Some(crash) = analyzed.crash.take_if(|_| analyzed.texts.is_empty()) {
        return Err(crash);
    }
    let lines = analyzed.texts.iter().flat_map(|text| text.lines());
    let reported: BTreeSet<String> = lines
        .filter(|line| line.starts_with("ERROR|") && line.contains(OPTIONS))
        .filter_map(|line| Some(finding(root, line)?.path.into()))
        .collect();
    let unread: Vec<Target> = options
        .difference(&reported)
        .map(|rel| root.join(rel))
        .filter(|file| reads_unreadable(file))
        .map(|file| Target {
            files: vec![file.clone()],
            ..Target::new(file, false)
        })
        .collect();
    if !unread.is_empty() {
        let more = dart_runs::analyze(vec![unread], analyze);
        analyzed.texts.extend(more.texts);
        analyzed.stopped.extend(more.stopped);
    }
    let mut linted = Linted::from(kept(root, &analyzed.texts, &options, &wanted));
    linted.skipped = left_out(root, named, &wanted);
    linted.unlinted = wanted
        .iter()
        .filter(|rel| {
            let file = root.join(rel);
            let mut stopped = analyzed.stopped.iter();
            stopped.any(|(path, _)| file.starts_with(path))
        })
        .cloned()
        .collect();
    linted.failed = analyzed
        .stopped
        .into_iter()
        .map(|(path, reason)| super::FileFailure {
            tool: "dart",
            path: super::shown(root, &path),
            reason,
        })
        .chain(wanted.iter().filter_map(|rel| not_text(root, rel)))
        .collect();
    Ok(linted)
}

fn kept(
    root: &Path,
    texts: &[String],
    options: &BTreeSet<String>,
    wanted: &BTreeSet<String>,
) -> Vec<Found> {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for line in texts.iter().flat_map(|text| text.lines()) {
        if !seen.insert(line) {
            continue;
        }
        let Some(item) = finding(root, line) else {
            continue;
        };
        let is_ours = options.contains(item.path.as_str());
        let is_error = line.starts_with("ERROR|");
        if is_uninstalled(root, &item) && is_met(root, &item, wanted) {
            continue;
        }
        if wanted.contains(item.path.as_str())
            || is_ours && (is_error || is_uninstalled(root, &item))
        {
            found.push(item);
        } else if is_ours {
            super::note(format!(
                "dart analyze does not use all of {}:{}: {}",
                item.path, item.line, item.message
            ));
        }
    }
    found
}

fn has_its_packages(options: &Path) -> bool {
    package(options)
        .and_then(|package| super::dart_packages::is_installed(&package))
        .unwrap_or_else(|| has_packages(options))
}

fn is_uninstalled(root: &Path, item: &Found) -> bool {
    item.rule == "dart/include_file_not_found"
        && item.message.contains("'package:")
        && !has_its_packages(&root.join(&item.path))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Uninstalled {
    Finding,
    Notice,
    Hidden,
}

pub(super) fn uninstalled_rules(
    root: &Path,
    found: &mut Vec<Found>,
    mut shown: impl FnMut(&str) -> Uninstalled,
) -> Option<String> {
    let mut files = BTreeSet::new();
    found.retain(|item| {
        if !is_uninstalled(root, item) {
            return true;
        }
        let shown = shown(&item.path);
        if shown == Uninstalled::Notice {
            _ = files.insert(item.path.clone());
        }
        shown == Uninstalled::Finding
    });
    let first = files.first()?;
    let more = match files.len() - 1 {
        0 => String::new(),
        more => format!(" (and {more} more)"),
    };
    Some(format!(
        "{first}{more} includes the rules of a package that is not installed, so its Dart files were checked without them; run `dart pub get`"
    ))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rasp_dart::Options;

    use super::{
        Analysis, BYTES_PER_RUN, FILES_PER_RUN, SEARCH_SHARE, Work, admitted, excluded, runs,
    };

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
    fn an_exclude_pattern_matches_what_dart_matches() {
        for (pattern, file, expected) in [
            ("**/*.g.dart", "a.g.dart", true),
            ("**/*.g.dart", "lib/m/a.g.dart", true),
            ("**.g.dart", "a.g.dart", true),
            ("**.g.dart", "lib/m/a.g.dart", true),
            ("lib/**.g.dart", "lib/a.g.dart", true),
            ("lib/**.g.dart", "lib/m/n/a.g.dart", true),
            ("lib/**.g.dart", "test/a.g.dart", false),
            ("lib/**.g.dart", "lib/a.dart", false),
            ("lib/**.{g,freezed}.dart", "lib/m/a.freezed.dart", true),
            ("lib/{a,b}/**", "lib/b/c.dart", true),
            ("{lib/**,bin}", "bin/c.dart", true),
            ("lib/m**dart", "lib/m/a.dart", true),
            ("lib/*.dart", "lib/m/a.dart", false),
            ("packages", "packages/q/lib/a.dart", true),
            ("lib/gen/", "lib/gen/a.dart", true),
            ("lib//gen/**", "lib/gen/a.dart", true),
            ("**.g.dart,**.freezed.dart", "lib/a.g.dart", false),
            ("lib/**.g.dart, **.freezed.dart", "lib/a.g.dart", false),
            ("lib/gen/**,**.g.dart", "lib/gen/a.dart", false),
            ("a,lib**", "lib/a.dart", false),
            ("lib/??.dart", "lib/\u{e9}.dart", false),
            ("lib/[!a]?.dart", "lib/\u{e9}.dart", false),
            ("lib/??.dart", "lib/ab.dart", true),
            ("lib/??.dart", "lib/a.dart", false),
            ("**/x?.dart", "xy.dart", true),
            ("**/[xy]y.dart", "lib/m/xy.dart", true),
            ("lib/[a-c]*.dart", "lib/cat.dart", true),
            ("lib/[a-c]*.dart", "lib/dog.dart", false),
            ("lib/[!a].dart", "lib/b.dart", true),
            ("lib/[^a].dart", "lib/a.dart", false),
            ("lib[!a]b.dart", "lib/b.dart", false),
            ("lib/[]a].dart", "lib/a.dart", false),
            ("lib/{?,ab}.dart", "lib/ab.dart", true),
            ("lib/(old)/**", "lib/(old)/a.dart", false),
            ("lib/{a", "lib/{a", false),
        ] {
            let text = format!("analyzer:\n  exclude: [\"{pattern}\"]\n");
            let options: serde_yaml_ng::Value = serde_yaml_ng::from_str(&text).unwrap();
            let set = excluded(&Analysis::from(&options)).unwrap();
            let found = set.matches(Path::new("/p"), &Path::new("/p").join(file));
            assert_eq!(found, expected, "{pattern} {file}");
        }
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
