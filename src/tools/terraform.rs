use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow, bail};
use rayon::prelude::*;
use serde::Deserialize;

use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::{FileFailure, Found, run_tool};
use crate::child::Stopped;
#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TerraformLint {
    config: Option<String>,
}
use crate::diagnostic::Severity;

pub(crate) static TERRAFORM: Tool = Tool {
    name: "terraform",
    version: "1.17.3",
    env: "RASP_TERRAFORM",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://releases.hashicorp.com/terraform/1.17.3/terraform_1.17.3_linux_amd64.zip",
            sha256: "c020da3e2b9e6ab1484119034bfe4233aa2b1669fc10e2455edded020ccd0510",
            archive: Archive::Zip,
            member: "terraform",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://releases.hashicorp.com/terraform/1.17.3/terraform_1.17.3_linux_arm64.zip",
            sha256: "f776c79bfd8ab9c2ddef36a2a2c27b8b44f9cd0ab56f7e6ce1e39e5884a985db",
            archive: Archive::Zip,
            member: "terraform",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://releases.hashicorp.com/terraform/1.17.3/terraform_1.17.3_darwin_amd64.zip",
            sha256: "f5dc415ff9368b0856f3c97c90191bf4715f9f9cfcbd6e9c9926515cd1f9f2c4",
            archive: Archive::Zip,
            member: "terraform",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://releases.hashicorp.com/terraform/1.17.3/terraform_1.17.3_darwin_arm64.zip",
            sha256: "1ec818694f4905a016f34daf131ea6e8a058d1c8fb031eca3b63a19d1f22d184",
            archive: Archive::Zip,
            member: "terraform",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://releases.hashicorp.com/terraform/1.17.3/terraform_1.17.3_windows_amd64.zip",
            sha256: "21755094fca331f6e29c07f8cb43fbf2827416ed35798eea32fcf6dade10b1b9",
            archive: Archive::Zip,
            member: "terraform.exe",
        },
    ],
};

pub(crate) static TFLINT: Tool = Tool {
    name: "tflint",
    version: "0.66.0",
    env: "RASP_TFLINT",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/terraform-linters/tflint/releases/download/v0.66.0/tflint_linux_amd64.zip",
            sha256: "22be11cadc25cd02401e94c0ccc91aa63467debb8485c2a755d98f4c0a9d1e2e",
            archive: Archive::Zip,
            member: "tflint",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/terraform-linters/tflint/releases/download/v0.66.0/tflint_linux_arm64.zip",
            sha256: "1105a0a5ddee7cdac7957a3475571a946b839192ea1bc0c722c6c4686001067e",
            archive: Archive::Zip,
            member: "tflint",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/terraform-linters/tflint/releases/download/v0.66.0/tflint_darwin_amd64.zip",
            sha256: "e2d98b60adb2602a252ee9efb036e237edf13c8fda91f4d513d3357e1a01a889",
            archive: Archive::Zip,
            member: "tflint",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/terraform-linters/tflint/releases/download/v0.66.0/tflint_darwin_arm64.zip",
            sha256: "859b26af07ead7e65cee7eec9d050b2e2571dc28395b7a39191cae088cd67803",
            archive: Archive::Zip,
            member: "tflint",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/terraform-linters/tflint/releases/download/v0.66.0/tflint_windows_amd64.zip",
            sha256: "e3acd1d89c735ce6e09108c9277f26076ebeb385c1f77a73c1cbf1826ed626a7",
            archive: Archive::Zip,
            member: "tflint.exe",
        },
    ],
};

pub(crate) fn is_terraform(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "tf" | "tfvars"))
        || [".tftest.hcl", ".tfmock.hcl", ".tfquery.hcl"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let args = ["fmt".to_owned(), "-no-color".to_owned(), "-".to_owned()];
    let output = run_tool(
        &TERRAFORM,
        &args,
        Some(text),
        path.parent(),
        crate::child::Limits::per_file(1),
    )?;
    if !output.status.success() {
        let message = super::message::message(&String::from_utf8_lossy(&output.stderr))
            .replace("<stdin>", &path.display().to_string());
        bail!("{message}");
    }
    Ok(with_end_of(text, String::from_utf8(output.stdout)?))
}

fn with_end_of(text: &str, mut formatted: String) -> String {
    if !text.ends_with('\n') && formatted.ends_with('\n') {
        _ = formatted.pop();
    }
    formatted
}

const BATCH: usize = 256;

pub(crate) fn format_all(files: &[(&Path, &str)]) -> Vec<Result<String>> {
    files.par_chunks(BATCH).flat_map(format_batch).collect()
}

fn format_batch(files: &[(&Path, &str)]) -> Vec<Result<String>> {
    let mut formatted = format_together(files).unwrap_or_default();
    formatted.resize(files.len(), None);
    files
        .par_iter()
        .zip(formatted)
        .map(|((path, text), formatted)| formatted.map_or_else(|| format(path, text), Ok))
        .collect()
}

fn format_together(files: &[(&Path, &str)]) -> Result<Vec<Option<String>>> {
    if files.len() == 1 {
        return Ok(Vec::new());
    }
    let dir = tempfile::tempdir()?;
    let target = |index: usize| dir.path().join(format!("{index}.tf"));
    for (index, (_, text)) in files.iter().enumerate() {
        std::fs::write(target(index), text)?;
    }
    let output = run_tool(
        &TERRAFORM,
        &["fmt", "-no-color", "-list=false", "."].map(str::to_owned),
        None,
        Some(dir.path()),
        crate::child::Limits::per_batch(files.len()),
    )?;
    let reason = String::from_utf8_lossy(&output.stderr);
    let broken: Vec<usize> = reason.lines().filter_map(broken_file).collect();
    let errors = reason
        .lines()
        .filter(|line| line.starts_with("Error: "))
        .count();
    if !output.status.success() && (errors == 0 || broken.len() < errors) {
        bail!("{reason}");
    }
    files
        .iter()
        .enumerate()
        .map(|(index, (_, text))| {
            if broken.contains(&index) {
                return Ok(None);
            }
            let formatted = std::fs::read_to_string(target(index))?;
            Ok(Some(with_end_of(text, formatted)))
        })
        .collect()
}

fn broken_file(line: &str) -> Option<usize> {
    let (name, _) = line
        .trim_start()
        .strip_prefix("on ")?
        .split_once(".tf line ")?;
    name.parse().ok()
}

#[derive(Deserialize)]
struct Report {
    #[serde(default)]
    issues: Vec<Issue>,
    #[serde(default)]
    errors: Vec<Problem>,
}

#[derive(Deserialize)]
struct Issue {
    rule: Rule,
    message: String,
    range: Range,
}

#[derive(Deserialize)]
struct Rule {
    name: String,
    severity: String,
}

#[derive(Deserialize)]
struct Problem {
    #[serde(default)]
    summary: Option<String>,
    message: String,
    range: Option<Range>,
}

impl Problem {
    fn place(&self) -> Option<&Range> {
        self.range
            .as_ref()
            .filter(|range| !range.filename.is_empty())
    }

    fn text(&self) -> String {
        match &self.summary {
            Some(summary) if !summary.is_empty() => format!("{summary}: {}", self.message),
            _ => self.message.clone(),
        }
    }
}

fn is_downloaded(dir: &str) -> bool {
    dir.split('/').any(|part| part == ".terraform")
}

fn has_module(root: &Path, dir: &str) -> bool {
    std::fs::read_dir(root.join(dir)).map_or(true, |entries| {
        entries.filter_map(std::io::Result::ok).any(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let terraform = Path::new(&name)
                .extension()
                .is_some_and(|extension| extension == "tf");
            !name.starts_with('.')
                && (terraform || name.ends_with(".tf.json"))
                && !entry.file_type().is_ok_and(|kind| kind.is_dir())
        })
    })
}

const fn place(dir: &str) -> &str {
    if dir.is_empty() { "." } else { dir }
}

fn unlinted(dir: &str, reason: String) -> FileFailure {
    FileFailure {
        tool: TFLINT.name,
        path: place(dir).to_owned(),
        reason,
    }
}

fn report(root: &Path, config: Option<&Path>, dir: &str, files: usize) -> Result<Report> {
    let dir = place(dir);
    ask(root, config, format!("--chdir={dir}"), files)?
        .map_err(|reason| anyhow!("tflint failed in {dir}: {reason}"))
}

fn reads_config(config: Option<&Path>) -> Result<bool> {
    let empty = tempfile::tempdir()?;
    ask(empty.path(), config, "--recursive".to_owned(), 1)?
        .map(|report| report.errors.is_empty())
        .map_err(|reason| anyhow!("tflint failed: {reason}"))
}

fn ask(
    cwd: &Path,
    config: Option<&Path>,
    place: String,
    files: usize,
) -> Result<Result<Report, String>> {
    let mut args = vec!["--format=json".to_owned(), "--force".to_owned(), place];
    if let Some(config) = config {
        args.push(format!("--config={}", config.display()));
    }
    let output = run_tool(
        &TFLINT,
        &args,
        None,
        Some(cwd),
        crate::child::Limits::per_file(files),
    )?;
    Ok(serde_json::from_slice(&output.stdout).map_err(|_| super::reason(&output)))
}

#[derive(Deserialize)]
struct Range {
    filename: String,
    start: Position,
    end: Position,
}

#[derive(Deserialize)]
struct Position {
    line: usize,
    column: usize,
}

const CONFIG: &str = ".tflint.hcl";

fn config_file(root: &Path, options: &TerraformLint) -> Result<Option<PathBuf>> {
    if let Some(value) = &options.config {
        let path = root.join(value);
        if !path.is_file() {
            bail!("tflint config {} does not exist", path.display());
        }
        return Ok(Some(path));
    }
    let default = root.join(CONFIG);
    Ok(default.is_file().then_some(default))
}

fn init_plugins(root: &Path, config: &Path, dir: Option<&str>) -> Result<()> {
    let text = std::fs::read_to_string(config)?;
    if !text.contains("plugin ") {
        return Ok(());
    }
    let mut args = vec![
        "--init".to_owned(),
        format!("--config={}", config.display()),
    ];
    args.extend(dir.map(|dir| format!("--chdir={dir}")));
    let output = run_tool(
        &TFLINT,
        &args,
        None,
        Some(root),
        crate::child::Limits::per_file(1),
    )?;
    if !output.status.success() {
        bail!(
            "tflint --init failed: {}{}",
            String::from_utf8_lossy(&output.stdout).trim(),
            super::reason(&output)
        );
    }
    Ok(())
}

fn position(root: &Path, range: &Range) -> (String, usize, usize, usize, usize) {
    (
        crate::engine::relative(root, &root.join(&range.filename)),
        range.start.line.max(1),
        range.start.column.max(1),
        range.end.line.max(1),
        range.end.column.max(1),
    )
}

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], options: &TerraformLint) -> Result<Linted> {
    let selected: HashSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let modules = selected
        .iter()
        .map(|path| dir_of(path))
        .filter(|dir| !is_downloaded(dir))
        .fold(BTreeMap::new(), |mut counts, dir| {
            *counts.entry(dir).or_default() += 1;
            counts
        });
    let (own, shared): (Vec<&str>, Vec<&str>) = modules.keys().copied().partition(|dir| {
        options.config.is_none() && !dir.is_empty() && root.join(dir).join(CONFIG).is_file()
    });
    let mut linted = if shared.is_empty() {
        Linted::default()
    } else {
        let config = config_file(root, options)?;
        if let Some(config) = &config {
            init_plugins(root, config, None)?;
        }
        let (seen, empty): (Vec<&str>, Vec<&str>) = shared
            .iter()
            .copied()
            .partition(|dir| has_module(root, dir));
        let mut scope = Scope {
            config: config.as_deref(),
            own_config: false,
            folders: &shared,
        };
        let mut linted = lint_modules(root, &scope, &selected, &modules, &seen)?;
        let unsure = seen.is_empty() || !(linted.failed.is_empty() || empty.is_empty());
        if unsure && !reads_config(scope.config)? {
            scope.folders = &[];
            for failed in lint_modules(root, &scope, &selected, &modules, &empty)?.failed {
                if linted.failed.iter().all(|known| known.path != failed.path) {
                    linted.failed.push(failed);
                }
            }
        }
        linted
    };
    let ready: Vec<Result<PathBuf>> = own
        .iter()
        .map(|dir| {
            let config = root.join(dir).join(CONFIG);
            init_plugins(root, &config, Some(dir))?;
            Ok(config)
        })
        .collect();
    let results: Vec<Result<Linted>> = own
        .par_iter()
        .zip(ready)
        .map(|(dir, config)| {
            let scope = Scope {
                config: Some(&config?),
                own_config: true,
                folders: &[dir],
            };
            lint_modules(root, &scope, &selected, &modules, &[dir])
        })
        .collect();
    for (dir, result) in own.into_iter().zip(results) {
        match result {
            Ok(module) => {
                linted.found.extend(module.found);
                linted.failed.extend(module.failed);
            }
            Err(error) => linted.failed.push(FileFailure {
                tool: TFLINT.name,
                path: format!("{dir}/{CONFIG}"),
                reason: format!("{error:#}"),
            }),
        }
    }
    Ok(linted)
}

fn reported(root: &Path, issue: Issue) -> Found {
    let (path, line, column, end_line, end_column) = position(root, &issue.range);
    Found {
        rule: format!("tflint/{}", issue.rule.name),
        severity: match issue.rule.severity.as_str() {
            "error" => Severity::Error,
            _ => Severity::Warn,
        },
        path,
        line,
        column,
        end_line,
        end_column,
        message: issue.message,
        fixes: Vec::new(),
    }
}

fn stopped_elsewhere(
    root: &Path,
    dir: &str,
    config: Option<&str>,
    errors: &[Problem],
) -> Option<FileFailure> {
    let is_own = |error: &Problem| {
        error.place().is_none_or(|range| {
            let path = position(root, range).0;
            dir_of(&path) == dir || config == Some(&path)
        })
    };
    if errors.iter().any(is_own) {
        return None;
    }
    let error = errors.first()?;
    let (path, line, ..) = position(root, error.place()?);
    Some(unlinted(
        dir,
        format!("{path}, line {line}: {}", error.text()),
    ))
}

struct Scope<'a> {
    config: Option<&'a Path>,
    own_config: bool,
    folders: &'a [&'a str],
}

fn lint_modules(
    root: &Path,
    scope: &Scope<'_>,
    selected: &HashSet<String>,
    files: &BTreeMap<&str, usize>,
    modules: &[&str],
) -> Result<Linted> {
    let Scope {
        config,
        own_config,
        folders,
    } = *scope;
    let hung = OnceLock::new();
    let answered = AtomicBool::new(false);
    let reports: Vec<Option<Result<Report>>> = modules
        .par_iter()
        .map(|dir| {
            if hung.get().is_some() && !answered.load(Ordering::Relaxed) {
                return None;
            }
            let report = report(root, config, dir, files.get(dir).copied().unwrap_or(1));
            match &report {
                Ok(_) => answered.store(true, Ordering::Relaxed),
                Err(error) => {
                    if error
                        .downcast_ref::<Stopped>()
                        .is_some_and(Stopped::ran_out_of_time)
                    {
                        drop(hung.set(format!("{error:#} in {}", place(dir))));
                    }
                }
            }
            Some(report)
        })
        .collect();
    if !reports.iter().flatten().any(Result::is_ok) {
        let error = reports.into_iter().flatten().find_map(Result::err);
        return error.map_or_else(|| Ok(Linted::default()), Err);
    }
    let wanted = |path: &str| {
        folders.contains(&dir_of(path)) && (selected.contains(path) || !root.join(path).exists())
    };
    let mut linted = Linted::default();
    let mut problems = Vec::new();
    let mut known = HashSet::new();
    let config_path = config.map(|config| crate::engine::relative(root, config));
    for (dir, report) in modules.iter().zip(reports) {
        let report = match report {
            Some(Ok(report)) => report,
            Some(Err(error)) => {
                linted.failed.push(unlinted(dir, format!("{error:#}")));
                continue;
            }
            None => {
                let cause = hung.get().map_or("", String::as_str);
                linted
                    .failed
                    .push(unlinted(dir, format!("not started, because {cause}")));
                continue;
            }
        };
        let issues = report.issues.into_iter();
        linted.found.extend(
            issues
                .map(|issue| reported(root, issue))
                .filter(|item| wanted(&item.path)),
        );
        let unplaced = report.errors.iter().find(|error| error.place().is_none());
        if let Some(error) = unplaced.filter(|_| !own_config) {
            linted
                .failed
                .push(unlinted(dir, error.message.trim().to_owned()));
            continue;
        }
        linted.failed.extend(stopped_elsewhere(
            root,
            dir,
            config_path.as_deref(),
            &report.errors,
        ));
        problems.extend(report.errors);
    }
    for problem in problems {
        let Some(range) = problem.place() else {
            bail!("tflint failed: {}", problem.text());
        };
        let (path, line, column, end_line, end_column) = position(root, range);
        if !wanted(&path) {
            let stops = folders.contains(&dir_of(&path)) || config_path.as_ref() == Some(&path);
            if stops && linted.failed.iter().all(|failed| failed.path != path) {
                linted.failed.push(FileFailure {
                    tool: TFLINT.name,
                    reason: format!("line {line}: {}", problem.text()),
                    path,
                });
            }
            continue;
        }
        if !known.insert((path.clone(), line, column, problem.text())) {
            continue;
        }
        linted.found.push(Found {
            rule: "tflint/error".to_owned(),
            severity: Severity::Error,
            path,
            line,
            column,
            end_line,
            end_column,
            message: problem.text(),
            fixes: Vec::new(),
        });
    }
    Ok(linted)
}
