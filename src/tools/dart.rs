use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{LazyLock, OnceLock};
use std::time::Instant;

use anyhow::{Context as _, Result, bail};
use rasp_dart::config::ConfigCache;
use rasp_dart::{Error, Options};

use super::Found;
use super::lint_cache::Linted;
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

fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |line| line.chars().count())
        + 1;
    (line, column)
}

static CONFIG: LazyLock<ConfigCache> = LazyLock::new(ConfigCache::default);

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let settings = CONFIG.settings(path).map_err(anyhow::Error::msg)?;
    let limit = crate::child::Limits::per_file(1).time();
    let options = Options {
        deadline: limit.and_then(|limit| Instant::now().checked_add(limit)),
        ..settings.options.clone()
    };
    rasp_dart::format(text, &options).map_err(|error| match (error, limit) {
        (Error::TimedOut, Some(limit)) => crate::child::Stopped::after("dart format", limit).into(),
        (Error::Syntax { offset, message } | Error::Unsupported { offset, message }, _) => {
            let (line, column) = position(text, offset);
            anyhow::anyhow!("line {line}, column {column}: {message}")
        }
        (error, _) => error.into(),
    })
}

fn package(file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join("pubspec.yaml").is_file())
        .map(Path::to_path_buf)
}

const TARGETS_PER_RUN: usize = 128;

pub(crate) fn fix(_: &Path, files: &[PathBuf]) -> Result<usize> {
    if !available() {
        return Ok(0);
    }
    let before: Vec<_> = files.iter().map(|f| std::fs::read(f).ok()).collect();
    let packages: BTreeSet<PathBuf> = files.iter().filter_map(|file| package(file)).collect();
    for package in packages {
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

fn syntax_findings(file: &Path, rel: &str) -> Result<Vec<Found>, String> {
    let settings = CONFIG.settings(file)?;
    if settings.is_excluded(file) {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
    let enabled = settings.rules.enabled();
    let findings = match rasp_dart::lint::lint(&text, file, &settings, &enabled) {
        Ok(findings) => findings,
        Err(Error::Syntax { offset, message }) => {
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
        Err(error) => return Err(error.to_string()),
    };
    Ok(findings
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

fn lint_syntax(root: &Path, files: &[PathBuf]) -> Linted {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let results = super::run_bounded(files.iter().collect(), cores, |file| {
        syntax_findings(file, &crate::engine::relative(root, file))
    });
    let mut linted = Linted::from(Vec::new());
    for (file, result) in files.iter().zip(results) {
        match result.unwrap_or_else(|_| Err("the Dart rules stopped early".to_owned())) {
            Ok(found) => linted.found.extend(found),
            Err(reason) => linted.failed.push(super::FileFailure {
                tool: "rasp",
                path: crate::engine::relative(root, file),
                reason,
            }),
        }
    }
    linted
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    if !available() {
        return Ok(lint_syntax(root, files));
    }
    let wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let targets: BTreeSet<PathBuf> = files
        .iter()
        .map(|file| package(file).unwrap_or_else(|| file.clone()))
        .collect();
    let targets: Vec<PathBuf> = targets.into_iter().collect();
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for chunk in targets.chunks(TARGETS_PER_RUN) {
        let mut args = vec!["analyze".to_owned(), "--format=machine".to_owned()];
        args.extend(chunk.iter().map(|target| target.display().to_string()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = run(
            &args,
            None,
            root,
            crate::child::Limits::per_file(files.len()),
        )?;
        let text = analyzed(&output)?;
        found.extend(
            text.lines()
                .filter(|line| seen.insert((*line).to_owned()))
                .filter_map(|line| finding(root, line))
                .filter(|item| wanted.contains(&item.path)),
        );
    }
    Ok(found.into())
}
