use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use anyhow::{Context as _, Result, bail};
use rayon::prelude::*;
use serde::Deserialize;

use super::Found;
use super::dart_runs::{self, Target};
use super::lint_cache::Linted;
use super::tool_key::Key;
use crate::diagnostic::Severity;

pub(crate) fn is_dart(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "dart")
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
        .with_context(|| format!("cannot run {}", dart.display()))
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

fn language_version(path: &Path) -> Option<String> {
    let path = std::path::absolute(path).ok()?;
    let resolved = |dir: &Path| dir.join(".dart_tool/package_config.json").is_file();
    if path.ancestors().skip(1).any(resolved) {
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

const BATCH: usize = 64;

type Source<'a> = (&'a Path, &'a str);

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
    files
        .par_iter()
        .map(|source| match formatted.get(source.0) {
            Some(formatted) if unchanged(source) => Ok(formatted.clone()),
            _ => format(source.0, source.1),
        })
        .collect()
}

#[derive(Deserialize)]
struct Formatted {
    path: PathBuf,
    source: String,
}

fn together(version: Option<&str>, files: &[&Path]) -> Vec<(PathBuf, String)> {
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

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Options {
    include: Option<serde_yaml_ng::Value>,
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
    let mut size = 0;
    for (target, files) in targets {
        size += files;
        match runs.last_mut() {
            Some(run) if size <= FILES_PER_RUN => run.push(target),
            _ => {
                runs.push(vec![target]);
                size = files;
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

fn options(dir: &Path) -> Option<Options> {
    parsed(&dir.join("analysis_options.yaml"))
}

fn parsed(file: &Path) -> Option<Options> {
    let text = crate::engine::read_text(file).ok()?;
    serde_yaml_ng::from_str(&text).ok()
}

fn excluded(options: Options) -> Option<globset::GlobSet> {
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

fn matches(set: &globset::GlobSet, folder: &Path, file: &Path) -> bool {
    file.strip_prefix(folder).is_ok_and(|rel| {
        rel.ancestors()
            .filter(|part| !part.as_os_str().is_empty())
            .any(|part| set.is_match(part))
    })
}

#[derive(Default)]
struct Included(BTreeMap<PathBuf, Vec<globset::GlobSet>>);

impl Included {
    fn hides(&mut self, root: &Path, target: &Target) -> bool {
        target
            .path
            .ancestors()
            .skip(1)
            .take_while(|dir| dir.starts_with(root))
            .any(|dir| {
                let sets = self
                    .0
                    .entry(dir.to_path_buf())
                    .or_insert_with(|| included_excludes(dir));
                sets.iter()
                    .any(|set| target.files.iter().any(|file| matches(set, dir, file)))
            })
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

fn included_excludes(dir: &Path) -> Vec<globset::GlobSet> {
    let mut sets = Vec::new();
    let mut seen = BTreeSet::new();
    let mut queue = vec![dir.join("analysis_options.yaml")];
    while let Some(file) = queue.pop() {
        let Some(options) = Some(&file)
            .filter(|file| seen.insert((*file).clone()))
            .and_then(|file| parsed(file))
        else {
            continue;
        };
        let folder = file.parent().unwrap_or(dir);
        let include = options.include.clone().unwrap_or_default();
        let several = include.as_sequence().map_or(&[][..], Vec::as_slice);
        queue.extend(
            std::iter::once(&include)
                .chain(several)
                .filter_map(serde_yaml_ng::Value::as_str)
                .filter_map(|uri| included(dir, folder, uri)),
        );
        if seen.len() > 1 {
            sets.extend(excluded(options));
        }
    }
    sets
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
                        .or_insert_with(|| excluded(self::options(dir)?))
                        .as_ref()
                        .is_some_and(|set| matches(set, dir, file))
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
    Some(Found {
        rule: format!("dart/{}", code.to_ascii_lowercase()),
        severity: if severity == "INFO" {
            Severity::Warn
        } else {
            Severity::Error
        },
        path: crate::engine::relative(root, &locate(root, file)),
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

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    if !available() {
        return Ok(Linted::default());
    }
    let files = in_scope(root, files);
    let wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let mut targets: BTreeMap<PathBuf, Target> = BTreeMap::new();
    let mut scopes: BTreeMap<&Path, Option<PathBuf>> = BTreeMap::new();
    for file in &files {
        let scope = scopes
            .entry(file.parent().unwrap_or(root))
            .or_insert_with(|| plugin_scope(root, file));
        let whole = scope.is_some();
        let path = scope.clone().or_else(|| package(file)).map_or_else(
            || file.clone(),
            |holder| dart_runs::dot_folder(&holder, file).unwrap_or(holder),
        );
        targets
            .entry(path.clone())
            .or_insert_with(|| Target::new(path, whole))
            .files
            .push(file.clone());
    }
    let mut included = Included::default();
    let mut targets: BTreeMap<PathBuf, Target> =
        dart_runs::merged(targets, FILES_PER_RUN, |target| {
            included.hides(root, target)
        })
        .into_iter()
        .map(|target| (target.path.clone(), target))
        .collect();
    let sizes = targets
        .iter()
        .map(|(path, target)| (path.clone(), target.files.len()))
        .collect();
    let runs = runs(sizes)
        .into_iter()
        .map(|run| run.iter().filter_map(|path| targets.remove(path)).collect())
        .collect();
    let analyzed = dart_runs::analyze(runs, |run| {
        let mut args = vec!["analyze".to_owned(), "--format=machine".to_owned()];
        args.extend(run.iter().map(|target| target.path.display().to_string()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let limits = crate::child::Limits::per_file(dart_runs::size(run));
        analyzed(&self::run(&args, None, root, limits)?)
    })?;
    let mut seen = BTreeSet::new();
    let found: Vec<Found> = analyzed
        .texts
        .iter()
        .flat_map(|text| text.lines())
        .filter(|line| seen.insert(*line))
        .filter_map(|line| finding(root, line))
        .filter(|item| wanted.contains(&item.path))
        .collect();
    let mut linted = Linted::from(found);
    linted.failed = analyzed
        .stopped
        .into_iter()
        .map(|(path, reason)| super::FileFailure {
            tool: "dart",
            path: crate::engine::relative(root, &path),
            reason,
        })
        .collect();
    Ok(linted)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{
        FILES_PER_RUN, available, format, format_all, is_the_same_in_every_folder, lower_bound,
        runs, together,
    };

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
