use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{LazyLock, OnceLock};

use anyhow::{Context as _, Result, bail};
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;

use super::Found;
use super::dart_runs::{self, Target};
use super::lint_cache::Linted;
use super::tool_key::Key;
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

pub(crate) fn format_identity(key: &mut Key) -> Option<()> {
    let dart = dart()?;
    key.binary(dart)?;
    let versions = version_files(dart)?;
    if !versions.iter().any(|version| version.is_file()) {
        return None;
    }
    key.files(versions);
    Some(())
}

fn version_files(dart: &Path) -> Option<[PathBuf; 2]> {
    let bin = std::fs::canonicalize(dart).ok()?.parent()?.to_path_buf();
    Some([
        bin.join("..").join("version"),
        bin.join("cache").join("dart-sdk").join("version"),
    ])
}

fn is_the_same_in_every_folder(dart: &Path) -> bool {
    version_files(dart).is_some_and(|versions| versions.iter().any(|version| version.is_file()))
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

#[derive(Default, Deserialize)]
#[serde(default)]
struct Pubspec {
    environment: BTreeMap<String, Option<String>>,
}

fn lower_bound(constraint: &str) -> Option<String> {
    let constraint = ['<', '>', '=', '^']
        .iter()
        .fold(constraint.to_owned(), |text, sign| {
            text.replace(&format!("{sign} "), &sign.to_string())
        });
    let version = constraint.split_whitespace().find_map(|part| {
        part.strip_prefix(">=")
            .or_else(|| part.strip_prefix(['^', '>']))
            .or_else(|| {
                part.starts_with(|c: char| c.is_ascii_digit())
                    .then_some(part)
            })
    })?;
    let mut numbers = version.split('.');
    let major: u32 = numbers.next()?.parse().ok()?;
    let minor: u32 = numbers.next()?.parse().ok()?;
    Some(format!("{major}.{minor}"))
}

fn has_packages(path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .any(|dir| dir.join(".dart_tool/package_config.json").is_file())
}

pub(super) fn language_version(path: &Path) -> Option<String> {
    let path = std::path::absolute(path).ok()?;
    if has_packages(&path) {
        return None;
    }
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join("pubspec.yaml"))
        .filter(|pubspec| pubspec.is_file())
        .find_map(|pubspec| {
            let text = crate::engine::read_text(pubspec).ok()?;
            let pubspec: Pubspec = serde_yaml_ng::from_str(&text).ok()?;
            lower_bound(pubspec.environment.get("sdk")?.as_deref()?)
        })
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut args = vec![
        "format".to_owned(),
        "--output=show".to_owned(),
        format!("--stdin-name={}", path.display()),
    ];
    if let Some(version) = language_version(path) {
        args.push(format!("--language-version={version}"));
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = run(&args, Some(text), dir, crate::child::Limits::per_file(1))?;
    if !output.status.success() {
        bail!("{}", super::reason_from(&output, "Could not format"));
    }
    Ok(String::from_utf8(output.stdout)?)
}

pub(super) const BATCH: usize = 64;

pub(super) type Source<'a> = (&'a Path, &'a str);

pub(crate) fn format_all(files: &[Source<'_>]) -> Vec<Result<String>> {
    let unchanged =
        |(path, text): &Source<'_>| std::fs::read(path).is_ok_and(|now| now == text.as_bytes());
    let shared = dart().is_some_and(|dart| is_the_same_in_every_folder(dart));
    let mut folders: HashMap<Option<&Path>, (Option<&Path>, Option<String>)> = HashMap::new();
    let mut groups: BTreeMap<(Option<&Path>, Option<String>), Vec<&Path>> = BTreeMap::new();
    for (path, _) in files.iter().filter(|source| unchanged(source)) {
        let folder = folders.entry(path.parent()).or_insert_with(|| {
            let own = path.parent().filter(|_| !shared);
            (own, language_version(path))
        });
        groups.entry(folder.clone()).or_default().push(path);
    }
    let formatted: HashMap<PathBuf, String> = groups
        .iter()
        .flat_map(|((_, version), group)| {
            let share = group.len().div_ceil(rayon::current_num_threads());
            group
                .chunks(share.clamp(1, BATCH))
                .map(move |chunk| (version.as_deref(), chunk))
        })
        .collect::<Vec<_>>()
        .into_par_iter()
        .flat_map_iter(|(version, chunk)| together(version, chunk))
        .collect();
    let elsewhere = files.iter().copied().enumerate();
    let elsewhere = elsewhere.filter(|(_, source)| shared && !unchanged(source));
    let copied = super::dart_copies::format_all(elsewhere.collect());
    files
        .par_iter()
        .enumerate()
        .map(|(at, source)| match formatted.get(source.0) {
            Some(formatted) if unchanged(source) => Ok(formatted.clone()),
            _ => copied
                .get(&at)
                .map_or_else(|| format(source.0, source.1), |text| Ok(text.clone())),
        })
        .collect()
}

#[derive(Deserialize)]
struct Formatted {
    path: PathBuf,
    source: String,
}

pub(super) fn together(version: Option<&str>, files: &[&Path]) -> Vec<(PathBuf, String)> {
    let [first, _, ..] = files else {
        return Vec::new();
    };
    let version = version.map(|version| format!("--language-version={version}"));
    let args: Option<Vec<&str>> = ["format", "--output=json"]
        .into_iter()
        .chain(version.as_deref())
        .map(Some)
        .chain(files.iter().map(|path| path.to_str()))
        .collect();
    let (Some(args), Some(dir)) = (args, first.parent()) else {
        return Vec::new();
    };
    let limits = crate::child::Limits::per_batch(files.len());
    let Ok(output) = run(&args, None, dir, limits) else {
        return Vec::new();
    };
    output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<Formatted>(line).ok())
        .map(|formatted| (formatted.path, formatted.source))
        .collect()
}

const FILES_PER_RUN: usize = 2000;
const BYTES_PER_RUN: usize = if cfg!(windows) { 24_000 } else { 200_000 };

const OPTIONS: &str = "analysis_options.yaml";

struct Options {
    include: Option<serde_yaml_ng::Value>,
    exclude: Vec<String>,
    has_plugins: bool,
}

impl From<&serde_yaml_ng::Value> for Options {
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

fn options(dir: &Path) -> Option<Options> {
    parsed(&dir.join(OPTIONS))
}

fn parsed(file: &Path) -> Option<Options> {
    let text = crate::engine::read_text(file).ok()?;
    let options: serde_yaml_ng::Value = serde_yaml_ng::from_str(&text).ok()?;
    Some(Options::from(&options))
}

fn is_unreadable(file: &Path) -> bool {
    crate::engine::read_text(file)
        .is_ok_and(|text| serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text).is_err())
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

fn excluded(options: &Options) -> Option<Excludes> {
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

#[derive(Default)]
struct Included(BTreeMap<PathBuf, Option<Vec<Excludes>>>);

impl Included {
    fn excludes(&mut self, folder: &Path) -> Option<&[Excludes]> {
        self.0
            .entry(folder.to_path_buf())
            .or_insert_with(|| {
                let has_options = folder.join(OPTIONS).is_file();
                has_options.then(|| included_excludes(folder))
            })
            .as_deref()
    }

    fn leaves_out_package(&mut self, holder: &Path, package: &Path) -> bool {
        let mut between = package.ancestors().take_while(|folder| *folder != holder);
        package != holder
            && package.starts_with(holder)
            && !between.any(|folder| folder.join(OPTIONS).is_file())
            && package
                .parent()
                .is_some_and(|parent| self.leaves_out(holder, parent))
    }

    fn leaves_out(&mut self, target: &Path, file: &Path) -> bool {
        for folder in file.ancestors().skip(1) {
            let Some(sets) = self.excludes(folder) else {
                continue;
            };
            let is_hidden = |set: &Excludes| {
                let ignored: BTreeSet<usize> = set.of(folder, target).collect();
                set.of(folder, file).any(|at| !ignored.contains(&at))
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
        .find(|dir| dir.join("package_config.json").is_file())?;
    let text = crate::engine::read_text(tool.join("package_config.json")).ok()?;
    let listed: Packages = serde_json::from_str(&text).ok()?;
    let package = listed
        .packages
        .into_iter()
        .find(|package| package.name == name)?;
    let root = located(&tool, &package.root)?;
    located(&located(&root, package.lib.as_deref().unwrap_or(""))?, file)
}

fn option_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = vec![dir.join(OPTIONS)];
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
            .filter_map(serde_yaml_ng::Value::as_str)
            .filter_map(|uri| included(dir, folder, uri));
        for file in named {
            if !files.contains(&file) {
                files.push(file);
            }
        }
    }
    files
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
                        .is_some_and(|set| set.matches(dir, file))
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
    Ok(text)
}

fn is_hidden_in(package: &Path, file: &Path) -> bool {
    file.strip_prefix(package).is_ok_and(|inside| {
        inside
            .components()
            .any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."))
    })
}

pub(super) fn is_left_out(roots: &HashSet<PathBuf>, file: &Path) -> bool {
    let is_linted = file
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| is_dart(name) || is_dart_config(name));
    if !is_linted {
        return false;
    }
    let root = file.ancestors().find(|dir| roots.contains(*dir));
    let outermost = || {
        file.ancestors()
            .skip(1)
            .filter(|dir| dir.join("pubspec.yaml").is_file())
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

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let files = in_scope(root, files);
    let mut wanted: BTreeSet<String> = BTreeSet::new();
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
        .filter_map(|line| Some(finding(root, line)?.path))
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
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for line in analyzed.texts.iter().flat_map(|text| text.lines()) {
        let Some(item) = finding(root, line) else {
            continue;
        };
        let is_new = seen.insert((
            item.path.clone(),
            item.line,
            item.column,
            item.rule.clone(),
            item.message.clone(),
        ));
        if !is_new {
            continue;
        }
        let is_told = line.starts_with("ERROR|") || is_uninstalled(root, &item);
        if wanted.contains(&item.path) || options.contains(&item.path) && is_told {
            found.push(item);
        } else if options.contains(&item.path) {
            super::note(format!(
                "dart analyze does not use all of {}:{}: {}",
                item.path, item.line, item.message
            ));
        }
    }
    let mut linted = Linted::from(found);
    let stopped = analyzed.stopped.into_iter();
    linted.failed = stopped
        .map(|(path, reason)| failure(root, &path, reason))
        .collect();
    Ok(linted)
}

fn failure(root: &Path, path: &Path, reason: String) -> super::FileFailure {
    super::FileFailure {
        tool: "dart",
        path: super::shown(root, path),
        reason,
    }
}

fn is_uninstalled(root: &Path, item: &Found) -> bool {
    item.rule == "dart/include_file_not_found"
        && item.message.contains("'package:")
        && !has_packages(&root.join(&item.path))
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
    use std::path::{Path, PathBuf};

    use super::{
        BYTES_PER_RUN, FILES_PER_RUN, Options, available, excluded, format, format_all,
        is_the_same_in_every_folder, lower_bound, runs, together,
    };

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
            let set = excluded(&Options::from(&options)).unwrap();
            let found = set.matches(Path::new("/p"), &Path::new("/p").join(file));
            assert_eq!(found, expected, "{pattern} {file}");
        }
    }

    #[test]
    fn the_language_version_is_the_lower_bound_of_the_sdk_constraint() {
        for (constraint, version) in [
            ("^3.5.0", Some("3.5")),
            (">=2.12.0 <4.0.0", Some("2.12")),
            ("<4.0.0 >=2.17.6", Some("2.17")),
            (">=3.0.0-0 <4.0.0", Some("3.0")),
            (">3.1.0", Some("3.1")),
            (">= 3.0.0", Some("3.0")),
            ("< 4.0.0 >= 2.17.6", Some("2.17")),
            ("3.2.1", Some("3.2")),
            ("<4.0.0", None),
            ("any", None),
            ("", None),
        ] {
            assert_eq!(lower_bound(constraint).as_deref(), version, "{constraint}");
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

    #[test]
    fn a_batch_prints_what_each_file_prints_alone() {
        if !available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let wide = "void main() { print(\"aaaaaaaaaaaaaaaaaaaaaa\", \"bbbbbbbbbbbbbbbbbbbb\", \"cccccccccccccccccccccccccccccc\"); }\n";
        let long = "void main() { print(\"aaaaaaaaaaaaaaaaaaaaaa\", \"bbbbbbbbbbbbbbbbbbbb\"); }\n";
        let sources = [
            ("a.dart", "void  main( ) { }\n"),
            ("broken.dart", "void (((\n"),
            ("empty.dart", ""),
            ("crlf.dart", "void  main() {}\r\n"),
            ("formatted_crlf.dart", "void main() {}\r\n"),
            ("bom.dart", "\u{feff}void main() {}\n"),
            ("old.dart", "// @dart=2.9\nvoid  main() {}\n"),
            ("off.dart", "// dart format off\nvoid  main() {}\n"),
            ("wide.dart", wide),
            ("tall/a.dart", wide),
            ("long.dart", long),
            ("narrow/deep/a b.dart", long),
        ];
        std::fs::create_dir_all(root.join("narrow/deep")).unwrap();
        std::fs::write(
            root.join("pubspec.yaml"),
            "name: a\nenvironment:\n  sdk: ^3.7.0\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("tall")).unwrap();
        std::fs::write(
            root.join("tall/pubspec.yaml"),
            "name: b\nenvironment:\n  sdk: ^3.0.0\n",
        )
        .unwrap();
        std::fs::write(
            root.join("narrow/analysis_options.yaml"),
            "formatter:\n  page_width: 40\n",
        )
        .unwrap();
        let paths: Vec<PathBuf> = sources
            .iter()
            .map(|(name, text)| {
                let path = root.join(name);
                std::fs::write(&path, text).unwrap();
                path
            })
            .collect();
        let files: Vec<(&Path, &str)> = paths
            .iter()
            .zip(sources)
            .map(|(path, (_, text))| (path.as_path(), text))
            .collect();
        let known = |result: anyhow::Result<String>| result.map_err(|error| error.to_string());
        let alone: Vec<_> = files
            .iter()
            .map(|(path, text)| known(format(path, text)))
            .collect();
        let batched: Vec<_> = format_all(&files).into_iter().map(known).collect();
        assert_eq!(batched, alone);
        assert!(alone[1].as_ref().unwrap_err().contains("broken.dart"));
        assert_ne!(alone[8], alone[9]);
        assert_ne!(alone[10], alone[11]);
        let targets: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        assert_eq!(together(None, &targets).len(), files.len() - 1);
        for ((path, _), (_, text)) in files.iter().zip(sources) {
            assert_eq!(std::fs::read_to_string(path).unwrap(), text);
        }
    }

    #[test]
    fn only_a_dart_beside_its_sdk_is_the_same_in_every_folder() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            path
        };
        let shim = write("shims/dart");
        let sdk = write("sdk/bin/dart");
        drop(write("sdk/version"));
        let flutter = write("flutter/bin/dart");
        drop(write("flutter/bin/cache/dart-sdk/version"));
        assert!(!is_the_same_in_every_folder(&shim));
        assert!(is_the_same_in_every_folder(&sdk));
        assert!(is_the_same_in_every_folder(&flutter));
    }

    #[test]
    fn a_file_that_changed_on_disk_is_formatted_from_the_text_that_was_read() {
        if !available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let paths = ["a.dart", "b.dart"].map(|name| dir.path().join(name));
        for path in &paths {
            std::fs::write(path, "void  edited() {}\n").unwrap();
        }
        let files: Vec<(&Path, &str)> = paths
            .iter()
            .map(|path| (path.as_path(), "void  read() {}\n"))
            .collect();
        for result in format_all(&files) {
            assert_eq!(result.unwrap(), "void read() {}\n");
        }
    }
}
