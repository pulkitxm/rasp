use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use rasp_infra::tflint;
use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use super::infra::{Official, note, within};
use super::lint_cache::Linted;
use super::{FileFailure, Fixed, Found};
use crate::child::Limits;
use crate::diagnostic::{Fix, Severity};

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TerraformLint {
    config: Option<String>,
    #[serde(default)]
    skip_plugins: bool,
}

const NAME: &str = "tflint";
const OWN: &str = "terraform/";
const TFLINT: Official = Official {
    name: NAME,
    env: "RASP_TFLINT",
};
const TERRAFORM: Official = Official {
    name: "terraform",
    env: "RASP_TERRAFORM",
};
const NOT_INSTALLED: &str = "Did you run \"tflint --init\"?";

pub(crate) const OPTIONAL: &[&str] = &[tflint::UNUSED_OUTPUT, tflint::UNUSED_MODULE];

const LINTED: &[&str] = &[".tf", ".tf.json", ".auto.tfvars"];
const FORMATTED: &[&str] = &[
    ".tf",
    ".tfvars",
    ".tftest.hcl",
    ".tfmock.hcl",
    ".tfquery.hcl",
];

pub(crate) fn is_terraform(name: &str) -> bool {
    FORMATTED.iter().any(|end| name.ends_with(end))
}

pub(crate) fn is_linted(name: &str) -> bool {
    name == "terraform.tfvars" || LINTED.iter().any(|end| name.ends_with(end))
}

pub(crate) fn format(text: &str) -> Result<String> {
    TERRAFORM.unused("rasp formats Terraform files itself");
    let limits = Limits::per_file(1);
    within("terraform", limits, || rasp_infra::hcl::format(text))
        .map_err(|over| anyhow!(over.reason))?
        .map_err(Into::into)
}

pub(crate) fn finds_unused(config: &crate::config::Config) -> bool {
    OPTIONAL.iter().any(|rule| super::named(config, rule))
}

pub(crate) fn config_file(root: &Path, options: &TerraformLint) -> Option<PathBuf> {
    options
        .config
        .as_ref()
        .map_or_else(|| own_config(root), |value| Some(root.join(value)))
}

fn own_config(dir: &Path) -> Option<PathBuf> {
    [".tflint.hcl", ".tflint.json"]
        .map(|name| dir.join(name))
        .into_iter()
        .find(|path| path.is_file())
}

fn in_hidden_dir(root: &Path, file: &str) -> bool {
    let is_outside = Path::new(file).is_absolute();
    let root = crate::slash::path(root);
    let mut around = root.split('/').filter(|_| is_outside);
    folder_of(file)
        .split('/')
        .skip_while(|part| around.next() == Some(part))
        .any(|part| part.starts_with('.'))
}

fn is_downloaded(file: &str) -> bool {
    folder_of(file)
        .split('/')
        .any(|part| matches!(part, ".terraform" | ".terragrunt-cache"))
}

fn folder_of(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(dir, _)| dir)
}

const fn shown(folder: &str) -> &str {
    if folder.is_empty() {
        "the project folder"
    } else {
        folder
    }
}

const fn lost(path: String, reason: String) -> FileFailure {
    FileFailure {
        tool: NAME,
        path,
        reason,
    }
}

struct Project<'a> {
    root: &'a Path,
    whole: &'a tflint::Project,
    config: Option<(PathBuf, String)>,
    config_name: String,
    unread: Option<FileFailure>,
    for_all: bool,
    selected: BTreeSet<String>,
    skip_plugins: bool,
}

fn open<'a>(
    root: &'a Path,
    whole: &'a tflint::Project,
    files: &[PathBuf],
    options: &TerraformLint,
) -> (Project<'a>, Vec<String>) {
    let config = config_file(root, options)
        .map(|path| match std::fs::read_to_string(&path) {
            Ok(text) => Ok((path, text)),
            Err(error) => Err(lost(
                crate::engine::relative(root, &path),
                format!("the tflint config cannot be read: {error}"),
            )),
        })
        .transpose();
    let (config, unread) = match config {
        Ok(config) => (config, None),
        Err(failure) => (None, Some(failure)),
    };
    let has_config =
        |folder: &str| options.config.is_none() && own_config(&root.join(folder)).is_some();
    let (hidden, selected): (BTreeSet<String>, BTreeSet<String>) = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .partition(|file| {
            in_hidden_dir(root, file) && (is_downloaded(file) || !has_config(folder_of(file)))
        });
    for file in hidden {
        note(format!(
            "{file} is not linted: tflint skips folders whose name starts with a dot"
        ));
    }
    let folders: BTreeSet<String> = selected
        .iter()
        .map(|file| folder_of(file).to_owned())
        .collect();
    let project = Project {
        root,
        whole,
        config_name: config
            .as_ref()
            .map_or_default(|(path, _)| crate::engine::relative(root, path)),
        config,
        unread,
        for_all: options.config.is_some(),
        selected,
        skip_plugins: options.skip_plugins,
    };
    (project, folders.into_iter().collect())
}

pub(crate) fn outside_digest(root: &Path, files: &[PathBuf]) -> Option<String> {
    let is_code = |file: &&PathBuf| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        [".tf", ".tf.json"].iter().any(|end| name.ends_with(end))
    };
    let folders = files.iter().filter(is_code);
    let folders: BTreeSet<PathBuf> = folders
        .filter_map(|file| Some(file.parent()?.to_path_buf()))
        .collect();
    let outside = tflint::called_outside(root, &folders);
    if outside.is_empty() {
        return None;
    }
    let mut hasher = Sha256::new();
    for path in outside {
        hasher.update(path.file_name().unwrap_or_default().as_encoded_bytes());
        hasher.update([0]);
        hasher.update(Sha256::digest(std::fs::read(&path).unwrap_or_default()));
    }
    Some(crate::output::hex(&hasher.finalize()))
}

fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

pub(crate) fn fix(
    root: &Path,
    files: &[PathBuf],
    options: &TerraformLint,
    is_on: &dyn Fn(&Found) -> bool,
) -> Fixed {
    let mut fixed = BTreeSet::new();
    let mut result = Fixed::default();
    let mut whole = tflint::Project::new(root);
    let mut left = files.to_vec();
    let mut is_fresh = true;
    loop {
        let before = super::digests(&left);
        let (project, folders) = open(root, &whole, &left, options);
        let runs = super::run_bounded(folders, cores(), |folder| project.folder(&folder));
        let mut found = Vec::new();
        for run in runs {
            let Ok(run) = run else {
                result.fail(anyhow!("the Terraform linter panicked"));
                return result;
            };
            found.extend(run.linted.found);
        }
        found.retain(|item| !item.fixes.is_empty() && is_on(item));
        let changed: BTreeSet<String> = found.iter().map(|item| item.path.clone()).collect();
        let mut outcome = crate::engine::Outcome::default();
        super::write_fixes(root, &mut found, &before, &mut outcome, &mut Vec::new());
        result.places += outcome.fixes_applied;
        if outcome.files_fixed == 0 {
            if is_fresh {
                break;
            }
            whole = tflint::Project::new(root);
            left = files.to_vec();
            is_fresh = true;
            continue;
        }
        is_fresh = false;
        let folders: BTreeSet<&str> = changed.iter().map(|path| folder_of(path)).collect();
        left.retain(|file| folders.contains(folder_of(&crate::engine::relative(root, file))));
        fixed.extend(changed);
    }
    result.files = fixed.len();
    result
}

pub(crate) fn lint(
    root: &Path,
    files: &[PathBuf],
    options: &TerraformLint,
    wanted: &[&str],
) -> Result<Linted> {
    let whole = tflint::Project::new(root);
    let (project, folders) = open(root, &whole, files, options);
    let runs = super::run_bounded(folders, cores(), |folder| project.folder(&folder));
    let mut linted = Linted::default();
    let mut plugins: BTreeMap<String, Plugins> = BTreeMap::new();
    for run in runs {
        let run = run.map_err(|_| anyhow!("the Terraform linter panicked"))?;
        linted.found.extend(run.linted.found);
        linted.lost.extend(run.linted.lost);
        for plugin in run.plugins {
            let known = plugins.entry(plugin.config).or_default();
            _ = known.names.insert(plugin.name);
            if !run.broken {
                _ = known.folders.insert(run.folder.clone());
            }
        }
    }
    if plugins.is_empty() {
        TFLINT.unused("rasp runs the rules of tflint itself, and no tflint plugin is enabled");
    }
    for (config, enabled) in plugins {
        project.run_plugins(&config, &enabled, &mut linted)?;
    }
    if !wanted.is_empty() {
        project.unused(wanted, &mut linted)?;
    }
    let mut named = HashSet::new();
    linted
        .lost
        .retain(|failure| named.insert((failure.path.clone(), failure.reason.clone())));
    let mut seen = HashSet::new();
    linted.found.retain(|finding| {
        seen.insert((
            finding.path.clone(),
            finding.line,
            finding.column,
            finding.rule.clone(),
            finding.message.clone(),
        ))
    });
    Ok(linted)
}

#[derive(Default)]
struct Plugins {
    names: BTreeSet<String>,
    folders: BTreeSet<String>,
}

struct Run {
    folder: String,
    broken: bool,
    linted: Linted,
    plugins: Vec<tflint::Plugin>,
}

impl Project<'_> {
    fn folder(&self, folder: &str) -> Run {
        let mut run = Run {
            folder: folder.to_owned(),
            broken: false,
            linted: Linted::default(),
            plugins: Vec::new(),
        };
        if !self.has_module(folder) {
            note(format!(
                "{} is not linted, because its folder has no `.tf` files",
                self.name_of(folder)
            ));
            return run;
        }
        let shared =
            self.for_all || folder.is_empty() || own_config(&self.root.join(folder)).is_none();
        if let Some(failure) = self.unread.as_ref().filter(|_| shared) {
            run.broken = true;
            run.linted.lost.push(failure.clone());
            return run;
        }
        let config = self.config.as_ref().filter(|_| shared);
        let config = config.map(|(path, text)| (path.as_path(), text.as_str()));
        let report = within(NAME, Limits::per_file(1), || {
            self.whole.lint(&[PathBuf::from(folder)], config)
        });
        let report = match report {
            Ok(Ok(report)) => report,
            Ok(Err(error)) => {
                run.broken = true;
                let name = shown(&self.config_name).to_owned();
                run.linted.lost.push(lost(name, error.to_string()));
                return run;
            }
            Err(over) => {
                let path = if over.path.is_empty() {
                    shown(folder).to_owned()
                } else {
                    over.path
                };
                run.broken = true;
                run.linted.lost.push(lost(path, over.reason));
                return run;
            }
        };
        report.notices.into_iter().for_each(note);
        run.plugins = report.plugins;
        run.broken = !report.unchecked.is_empty();
        run.linted.found = report
            .findings
            .into_iter()
            .map(|finding| self.found(finding))
            .filter(|finding| self.wants(&finding.path))
            .collect();
        self.silence(&mut run.linted.found);
        for unchecked in report.unchecked {
            let cause = self.found(unchecked.cause);
            if self.wants(&cause.path) {
                note(format!(
                    "{} was not linted completely: the other rules run when the error in {} is fixed",
                    self.name_of(&unchecked.dir),
                    cause.path
                ));
                continue;
            }
            run.linted.lost.push(lost(
                self.name_of(&unchecked.dir),
                format!(
                    "it needs {}, which has an error in line {}: {}",
                    cause.path, cause.line, cause.message
                ),
            ));
        }
        run
    }

    fn silence(&self, found: &mut Vec<Found>) {
        let mut silent = HashMap::new();
        found.retain(|item| {
            if !item.rule.starts_with(OWN) {
                return true;
            }
            let is_silent = silent.entry(item.path.clone()).or_insert_with(|| {
                let text = std::fs::read_to_string(self.root.join(&item.path));
                crate::engine::suppressed(&text.unwrap_or_default())
            });
            !is_silent(item.line, &item.rule)
        });
    }

    fn unused(&self, wanted: &[&str], linted: &mut Linted) -> Result<()> {
        let limits = Limits::per_file(1);
        let folders = match within(NAME, limits, || self.whole.folders()) {
            Ok(folders) => folders,
            Err(over) => {
                linted.lost.push(lost(over.path, over.reason));
                return Ok(());
            }
        };
        let runs = super::run_bounded(folders, cores(), |folder| {
            within(NAME, limits, || self.whole.outline(&folder))
        });
        let mut outlines = Vec::new();
        for run in runs {
            match run.map_err(|_| anyhow!("the Terraform linter panicked"))? {
                Ok(outline) => outlines.push(outline),
                Err(over) => linted.lost.push(lost(over.path, over.reason)),
            }
        }
        if !linted.lost.is_empty() {
            return Ok(());
        }
        match within(NAME, limits, || self.whole.unused(&outlines)) {
            Ok(findings) => {
                let mut found: Vec<Found> = findings
                    .into_iter()
                    .filter(|finding| wanted.contains(&finding.rule))
                    .map(|finding| self.found(finding))
                    .filter(|found| self.wants(&found.path))
                    .collect();
                self.silence(&mut found);
                linted.found.extend(found);
            }
            Err(over) => linted.lost.push(lost(over.path, over.reason)),
        }
        Ok(())
    }

    fn has_module(&self, folder: &str) -> bool {
        let is_code = |name: &str| [".tf", ".tf.json"].iter().any(|end| name.ends_with(end));
        let mut selected = self.selected.iter();
        selected.any(|file| folder_of(file) == folder && is_code(file))
            || std::fs::read_dir(self.root.join(folder)).map_or(true, |entries| {
                entries
                    .flatten()
                    .any(|entry| is_code(&entry.file_name().to_string_lossy()))
            })
    }

    fn name_of(&self, folder: &str) -> String {
        let mut files = self
            .selected
            .iter()
            .filter(|file| folder_of(file) == folder);
        match (files.next(), files.next()) {
            (Some(file), None) => file.clone(),
            _ => shown(folder).to_owned(),
        }
    }

    fn wants(&self, path: &str) -> bool {
        path == self.config_name
            || self.selected.contains(path)
            || path.ends_with(".tflint.hcl")
            || path.ends_with(".tflint.json")
            || !self.root.join(path).exists()
    }

    fn found(&self, finding: tflint::Finding) -> Found {
        Found {
            rule: if finding.rule.starts_with(OWN) {
                finding.rule.to_owned()
            } else {
                format!("tflint/{}", finding.rule)
            },
            severity: match finding.severity {
                tflint::Severity::Error => Severity::Error,
                tflint::Severity::Warning | tflint::Severity::Notice => Severity::Warn,
            },
            path: if finding.path.is_empty() {
                self.config_name.clone()
            } else {
                finding.path
            },
            line: finding.line,
            column: finding.column,
            end_line: finding.end_line,
            end_column: finding.end_column,
            message: finding.message,
            fixes: finding
                .cut
                .map(|cut| Fix {
                    start: cut.start,
                    end: cut.end,
                    replacement: String::new(),
                })
                .into_iter()
                .collect(),
        }
    }

    fn run_plugins(&self, config: &str, enabled: &Plugins, linted: &mut Linted) -> Result<()> {
        let names: Vec<&str> = enabled.names.iter().map(String::as_str).collect();
        let names = names.join(", ");
        let config = if config.is_empty() {
            &self.config_name
        } else {
            config
        };
        if self.skip_plugins {
            note(format!(
                "the rules of the tflint plugins {names} in {config} did not run, because `skip_plugins` is set"
            ));
            return Ok(());
        }
        let Some(binary) = TFLINT.find() else {
            linted.lost.push(lost(
                config.to_owned(),
                format!(
                    "the rules of its plugins {names} did not run, because rasp does not have them and tflint is not installed. Install tflint or set RASP_TFLINT, or accept this with `skip_plugins = true` under `[lint.terraform]` in rasp.toml"
                ),
            ));
            return Ok(());
        };
        let folders: Vec<&String> = enabled.folders.iter().collect();
        let (first, rest) = folders.split_at(folders.len().min(1));
        let mut runs = super::run_bounded(first.to_vec(), 1, |folder| {
            self.official(&binary, (folder, config), true)
        });
        runs.extend(super::run_bounded(rest.to_vec(), cores(), |folder| {
            self.official(&binary, (folder, config), false)
        }));
        for (folder, run) in folders.into_iter().zip(runs) {
            match run.map_err(|_| anyhow!("the run of tflint panicked"))? {
                Ok(found) => linted.found.extend(found),
                Err(error) => {
                    let error = format!("{error:#}");
                    let reason = format!(
                        "the rules of the plugins {names} in {config} did not run: {error}"
                    );
                    linted.lost.push(lost(self.name_of(folder), reason));
                }
            }
        }
        Ok(())
    }

    fn official(
        &self,
        binary: &Path,
        (folder, config): (&str, &str),
        may_install: bool,
    ) -> Result<Vec<Found>> {
        let dir = self.root.join(folder);
        let mut args = vec!["--format=json".to_owned(), "--force".to_owned()];
        if let Some((path, _)) = &self.config
            && config == self.config_name
        {
            let path = std::path::absolute(path)?;
            args.push(format!("--config={}", path.display()));
        }
        let limits = Limits::per_file(self.selected.len());
        let mut output = TFLINT.run(binary, &args, &dir, limits)?;
        let mentions = |output: &std::process::Output| {
            String::from_utf8_lossy(&output.stdout).contains(&NOT_INSTALLED.replace('"', "\\\""))
        };
        if may_install && std::env::var_os("RASP_OFFLINE").is_none() && mentions(&output) {
            let mut init = args.clone();
            init.push("--init".to_owned());
            let installed = TFLINT.run(binary, &init, &dir, limits)?;
            if !installed.status.success() {
                bail!("tflint --init failed: {}", super::reason(&installed));
            }
            output = TFLINT.run(binary, &args, &dir, limits)?;
        }
        let Ok(report) = serde_json::from_slice::<Report>(&output.stdout) else {
            bail!("{}", super::reason(&output));
        };
        if let Some(error) = report.errors.first() {
            bail!("{}", error.message.trim());
        }
        Ok(report
            .issues
            .into_iter()
            .filter(|issue| !tflint::has_rule(&issue.rule.name))
            .map(|issue| issue.found(self.root, &dir))
            .filter(|found| self.wants(&found.path))
            .collect())
    }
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
    message: String,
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

impl Issue {
    fn found(self, root: &Path, dir: &Path) -> Found {
        Found {
            rule: format!("tflint/{}", self.rule.name),
            severity: if self.rule.severity == "error" {
                Severity::Error
            } else {
                Severity::Warn
            },
            path: crate::engine::relative(root, &tflint::normal(&dir.join(&self.range.filename))),
            line: self.range.start.line.max(1),
            column: self.range.start.column.max(1),
            end_line: self.range.end.line.max(1),
            end_column: self.range.end.column.max(1),
            message: self.message,
            fixes: Vec::new(),
        }
    }
}
