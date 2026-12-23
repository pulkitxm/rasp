use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, OnceLock, PoisonError};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

use super::lint_cache::Linted;
use super::tool_key::Key;
use super::{Fixed, Found, Unfixed};
use crate::diagnostic::Severity;

pub(crate) fn is_dart(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "dart")
}

fn dart() -> Option<&'static PathBuf> {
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
    let bin = std::fs::canonicalize(dart).ok()?.parent()?.to_path_buf();
    let versions = [
        bin.join("..").join("version"),
        bin.join("cache").join("dart-sdk").join("version"),
    ];
    if !versions.iter().any(|version| version.is_file()) {
        return None;
    }
    key.files(versions);
    Some(())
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

const FILES_PER_RUN: usize = 2000;

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Options {
    analyzer: Option<Analyzer>,
    plugins: Option<serde_yaml_ng::Value>,
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Analyzer {
    exclude: Option<Vec<String>>,
}

fn runs(targets: BTreeMap<PathBuf, usize>) -> Vec<Vec<PathBuf>> {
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

fn in_scope(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let mut options: std::collections::HashMap<PathBuf, Option<globset::GlobSet>> =
        std::collections::HashMap::new();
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

fn package(file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join("pubspec.yaml").is_file())
        .map(Path::to_path_buf)
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Result<Fixed> {
    if !available() {
        return Ok(Fixed::default());
    }
    let files = in_scope(root, files);
    let before = super::digests(&files);
    let packages: BTreeSet<PathBuf> = files.iter().filter_map(|file| package(file)).collect();
    let mut unfixed = Vec::new();
    for package in packages {
        let limits = crate::child::Limits::per_file(files.len());
        match run(&["fix", "--apply"], None, &package, limits) {
            Ok(output) if !output.status.success() => bail!(
                "dart fix failed in {}: {}",
                package.display(),
                super::reason(&output)
            ),
            Ok(_) => {}
            Err(error) if super::hit_a_limit(&error) => {
                unfixed.push(Unfixed::new(&package.display().to_string(), &error));
            }
            Err(error) => return Err(error),
        }
    }
    Ok(Fixed::since(&before, unfixed))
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
    let mut targets: BTreeMap<PathBuf, usize> = BTreeMap::new();
    let mut scopes: BTreeMap<&Path, Option<PathBuf>> = BTreeMap::new();
    for file in &files {
        let scope = scopes
            .entry(file.parent().unwrap_or(root))
            .or_insert_with(|| plugin_scope(root, file));
        let target = scope
            .clone()
            .or_else(|| package(file))
            .unwrap_or_else(|| file.clone());
        *targets.entry(target).or_default() += 1;
    }
    let mut linted = Linted::default();
    let seen = Mutex::new(BTreeSet::new());
    let check = |rels: &[String]| {
        let mut args = vec!["analyze".to_owned(), "--format=machine".to_owned()];
        args.extend(rels.iter().map(|rel| root.join(rel).display().to_string()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = run(
            &args,
            None,
            root,
            crate::child::Limits::per_file(files.len()),
        )?;
        let text = analyzed(&output)?;
        let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(text
            .lines()
            .filter(|line| seen.insert((*line).to_owned()))
            .filter_map(|line| finding(root, line))
            .filter(|item| wanted.contains(&item.path))
            .collect())
    };
    for targets in runs(targets) {
        linted.append(super::lint_batches("dart analyze", root, &targets, check)?);
    }
    Ok(linted)
}

#[cfg(test)]
mod tests {
    use super::{FILES_PER_RUN, lower_bound, runs};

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
}
