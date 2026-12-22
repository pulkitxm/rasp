use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use anyhow::{Context as _, Result, bail};
use rayon::prelude::*;
use serde::Deserialize;

use super::Found;
use super::tool_key::Key;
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
        .with_context(|| format!("cannot run {}", dart.display()))
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let name = format!("--stdin-name={}", path.display());
    let output = run(
        &["format", "--output=show", &name],
        Some(text),
        dir,
        crate::child::Limits::per_file(1),
    )?;
    if !output.status.success() {
        bail!("{}", super::reason(&output));
    }
    Ok(String::from_utf8(output.stdout)?)
}

const BATCH: usize = 64;

const VERSIONS: [&str; 3] = [".tool-versions", "mise.toml", ".mise.toml"];

type Source<'a> = (&'a Path, &'a str);

fn pinned_dir(path: &Path) -> Option<&Path> {
    path.ancestors()
        .skip(1)
        .find(|dir| VERSIONS.iter().any(|name| dir.join(name).is_file()))
}

pub(crate) fn format_all(files: &[Source<'_>]) -> Vec<Result<String>> {
    let mut groups: BTreeMap<Option<&Path>, Vec<Source<'_>>> = BTreeMap::new();
    for source in files {
        groups
            .entry(pinned_dir(source.0))
            .or_default()
            .push(*source);
    }
    let chunks: Vec<&[Source<'_>]> = groups
        .values()
        .flat_map(|group| {
            let share = group.len().div_ceil(rayon::current_num_threads());
            group.chunks(share.clamp(1, BATCH))
        })
        .collect();
    let formatted: HashMap<PathBuf, String> =
        chunks.into_par_iter().flat_map_iter(together).collect();
    files
        .par_iter()
        .map(|(path, text)| match formatted.get(*path) {
            Some(formatted) if std::fs::read(path).is_ok_and(|now| now == text.as_bytes()) => {
                Ok(formatted.clone())
            }
            _ => format(path, text),
        })
        .collect()
}

#[derive(Deserialize)]
struct Formatted {
    path: PathBuf,
    source: String,
}

fn together(files: &[Source<'_>]) -> Vec<(PathBuf, String)> {
    let [(first, _), _, ..] = files else {
        return Vec::new();
    };
    let args: Option<Vec<&str>> = ["format", "--output=json"]
        .into_iter()
        .map(Some)
        .chain(files.iter().map(|(path, _)| path.to_str()))
        .collect();
    let (Some(args), Some(dir)) = (args, first.parent()) else {
        return Vec::new();
    };
    let Ok(output) = run(&args, None, dir, crate::child::Limits::per_file(1)) else {
        return Vec::new();
    };
    output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<Formatted>(line).ok())
        .map(|formatted| (formatted.path, formatted.source))
        .collect()
}

fn packages(files: &[PathBuf]) -> BTreeSet<PathBuf> {
    files
        .iter()
        .filter_map(|file| {
            file.ancestors()
                .skip(1)
                .find(|dir| dir.join("pubspec.yaml").is_file())
                .map(Path::to_path_buf)
        })
        .collect()
}

pub(crate) fn fix(_: &Path, files: &[PathBuf]) -> Result<usize> {
    if !available() {
        return Ok(0);
    }
    let before: Vec<_> = files.iter().map(|f| std::fs::read(f).ok()).collect();
    for package in packages(files) {
        let output = run(
            &["fix", "--apply"],
            None,
            &package,
            crate::child::Limits::per_file(files.len()),
        )?;
        if !output.status.success() {
            bail!(
                "dart fix failed in {}: {}",
                package.display(),
                super::reason(&output)
            );
        }
    }
    Ok(files
        .iter()
        .zip(before)
        .filter(|(file, old)| std::fs::read(file).ok() != *old)
        .count())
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

fn locate(package: &Path, file: &str) -> PathBuf {
    let base = plain(&package.to_string_lossy());
    let full = plain(file);
    full.strip_prefix(&base).map_or_else(
        || PathBuf::from(file),
        |rest| {
            let tail = file.get(file.len() - rest.len()..).unwrap_or(rest);
            package.join(tail.trim_start_matches(['/', '\\']))
        },
    )
}

fn finding(root: &Path, package: &Path, line: &str) -> Option<Found> {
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
        path: crate::engine::relative(root, &locate(package, file)),
        line: line_no,
        column,
        end_line: line_no,
        end_column: column,
        message: message.clone(),
        fixes: Vec::new(),
    })
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Vec<Found>> {
    if !available() {
        return Ok(Vec::new());
    }
    let wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let mut found = Vec::new();
    for package in packages(files) {
        let output = run(
            &["analyze", "--format=machine"],
            None,
            &package,
            crate::child::Limits::per_file(files.len()),
        )?;
        let text = String::from_utf8_lossy(&output.stderr).into_owned()
            + &String::from_utf8_lossy(&output.stdout);
        found.extend(
            text.lines()
                .filter_map(|line| finding(root, &package, line))
                .filter(|item| wanted.contains(&item.path)),
        );
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{available, format, format_all, together};

    #[test]
    fn a_batch_prints_what_each_file_prints_alone() {
        if !available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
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
            ("wide.dart", long),
            ("narrow/deep/a b.dart", long),
        ];
        std::fs::create_dir_all(root.join("narrow/deep")).unwrap();
        std::fs::write(
            root.join("pubspec.yaml"),
            "name: a\nenvironment:\n  sdk: ^3.7.0\n",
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
        assert_eq!(together(&files).len(), files.len() - 1);
        for ((path, _), (_, text)) in files.iter().zip(sources) {
            assert_eq!(std::fs::read_to_string(path).unwrap(), text);
        }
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
