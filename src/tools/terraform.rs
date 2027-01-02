use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use rasp_infra::tflint;
use rayon::prelude::*;
use serde::Deserialize;

use super::infra::{Official, note, within};
use super::lint_cache::Linted;
use super::{EngineFailure, FileFailure, Found};
use crate::child::{Limits, Stopped};
use crate::config::Config;
use crate::diagnostic::{Fix, Severity};
use crate::skipped::Skipped;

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

pub(crate) const OPTIONAL: [&str; 2] = [tflint::UNUSED_OUTPUT, tflint::UNUSED_MODULE];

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

pub(crate) fn wanted(config: &Config) -> Vec<&'static str> {
    let optional = OPTIONAL.into_iter();
    optional.filter(|rule| super::named(config, rule)).collect()
}

fn config_file(root: &Path, options: &TerraformLint) -> Option<PathBuf> {
    options
        .config
        .as_ref()
        .map_or_else(|| own_config(root), |value| Some(root.join(value)))
}

fn own_config(dir: &Path) -> Option<PathBuf> {
    [".tflint.hcl", ".tflint.json"]
        .map(|name| dir.join(name))
        .into_iter()
        .find(|path| rasp_write::is_there(path))
}

fn in_hidden_dir(file: &str) -> bool {
    let is_project = |dir: &&Path| {
        let mut names = crate::config::FILE_NAMES.iter().chain(&[".git"]);
        names.any(|name| rasp_write::exists(&dir.join(name)))
    };
    let path = Path::new(file);
    let folder = path.parent().unwrap_or(path);
    let below = if path.is_absolute() {
        let project = folder.ancestors().find(is_project).unwrap_or(folder);
        folder.strip_prefix(project).unwrap_or(folder)
    } else {
        folder
    };
    let mut parts = below.components();
    parts.any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."))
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
) -> (Project<'a>, Vec<String>, BTreeSet<String>) {
    let config = config_file(root, options)
        .map(|path| match rasp_write::read_to_string(&path) {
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
            is_downloaded(file) || (in_hidden_dir(file) && !has_config(folder_of(file)))
        });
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
    (project, folders.into_iter().collect(), hidden)
}

fn folders_of(root: &Path, files: &[PathBuf]) -> HashMap<PathBuf, String> {
    let folder = |file: &PathBuf| folder_of(&crate::engine::relative(root, file)).to_owned();
    files
        .iter()
        .map(|file| (file.clone(), folder(file)))
        .collect()
}

pub(crate) fn fix(
    root: &Path,
    files: &[PathBuf],
    options: &TerraformLint,
    is_on: impl Fn(&Found) -> bool,
    unfixed: &mut Vec<EngineFailure>,
) -> (HashMap<PathBuf, usize>, usize) {
    let mut fixed = HashMap::new();
    let mut places = 0;
    let folders = folders_of(root, files);
    let mut left = files.to_vec();
    let mut whole = tflint::Project::new(root);
    let mut is_fresh = true;
    loop {
        let before = super::digests(left.par_iter());
        let (project, folders_left, _) = open(root, &whole, &left, options);
        let runs = super::run_bounded(folders_left, super::cores(), |folder| {
            project.folder(&folder)
        });
        let mut found: Vec<Found> = runs
            .into_iter()
            .flatten()
            .flat_map(|run| run.linted.found)
            .filter(|item| !item.fixes.is_empty() && is_on(item))
            .collect();
        let written = super::write_fixes(root, &mut found, &before, unfixed);
        places += rasp_write::tally(&written).problems;
        if written.is_empty() {
            if is_fresh {
                return (fixed, places);
            }
            whole = tflint::Project::new(root);
            files.clone_into(&mut left);
            is_fresh = true;
            continue;
        }
        is_fresh = false;
        let again: BTreeSet<&String> = written
            .keys()
            .filter_map(|file| folders.get(file))
            .collect();
        left.retain(|file| folders.get(file).is_some_and(|dir| again.contains(dir)));
        fixed.extend(written);
    }
}

pub(crate) fn lint(
    root: &Path,
    files: &[PathBuf],
    options: &TerraformLint,
    wanted: &[&str],
) -> Result<Linted> {
    let whole = tflint::Project::new(root);
    let (project, folders, hidden) = open(root, &whole, files, options);
    let hidden_files: Vec<Skipped> = hidden
        .iter()
        .map(|file| Skipped::new(file, "in a folder that tflint skips"))
        .collect();
    for file in hidden {
        note(format!(
            "{file} is not linted: tflint skips folders whose name starts with a dot"
        ));
    }
    let runs = super::run_bounded(folders, super::cores(), |folder| project.folder(&folder));
    let mut linted = Linted {
        skipped: hidden_files,
        ..Linted::default()
    };
    let mut plugins: BTreeMap<String, Plugins> = BTreeMap::new();
    for run in runs {
        let run = run.map_err(|_| anyhow!("the Terraform linter panicked"))?;
        linted.found.extend(run.linted.found);
        linted.failed.extend(run.linted.failed);
        linted.skipped.extend(run.linted.skipped);
        linted.unlinted.extend(run.linted.unlinted);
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
        .failed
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
            run.linted.skipped = self
                .files_in(folder)
                .iter()
                .map(|file| Skipped::new(file, "in a folder without `.tf` files"))
                .collect();
            return run;
        }
        let shared =
            self.for_all || folder.is_empty() || own_config(&self.root.join(folder)).is_none();
        if let Some(failure) = self.unread.as_ref().filter(|_| shared) {
            run.broken = true;
            run.linted.unlinted = self.files_in(folder);
            run.linted.failed.push(failure.clone());
            return run;
        }
        let place = self.root.join(folder);
        let Some(_working) = rasp_crash::working(NAME, &place) else {
            rasp_crash::tell(NAME, &place);
            run.broken = true;
            run.linted.unlinted = self.files_in(folder);
            let reason = rasp_crash::left_out(NAME, &place).unwrap_or_default();
            run.linted.failed.push(lost(self.name_of(folder), reason));
            return run;
        };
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
                run.linted.unlinted = self.files_in(folder);
                run.linted.failed.push(lost(name, error.to_string()));
                return run;
            }
            Err(over) => {
                let path = if over.path.is_empty() {
                    shown(folder).to_owned()
                } else {
                    over.path
                };
                run.broken = true;
                run.linted.unlinted = self.files_in(folder);
                run.linted.failed.push(lost(path, over.reason));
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
            run.linted.unlinted.extend(self.files_in(&unchecked.dir));
            run.linted.failed.push(lost(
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
        let own = found.iter().filter(|item| item.rule.starts_with(OWN));
        let paths: BTreeSet<String> = own.map(|item| item.path.to_string()).collect();
        let texts: Vec<(String, String)> = paths
            .into_iter()
            .map(|path| {
                let text = rasp_write::own_utf8(&self.root.join(&path));
                (path, text.unwrap_or_default())
            })
            .collect();
        let silent: HashMap<&str, _> = texts
            .iter()
            .map(|(path, text)| (path.as_str(), crate::engine::suppressed(text)))
            .collect();
        found.retain(|item| {
            let is_silent = silent.get(item.path.as_str());
            !item.rule.starts_with(OWN) || !is_silent.is_some_and(|at| at(item.line, &item.rule))
        });
    }

    fn unused(&self, wanted: &[&str], linted: &mut Linted) -> Result<()> {
        let limits = Limits::per_file(1);
        let _reading = rasp_crash::reading(NAME, self.root);
        let folders = match within(NAME, limits, || self.whole.folders()) {
            Ok(folders) => folders,
            Err(over) => {
                linted.failed.push(lost(over.path, over.reason));
                return Ok(());
            }
        };
        let runs = super::run_bounded(folders, super::cores(), |folder| {
            let place = self.root.join(&folder);
            let Some(_working) = rasp_crash::working(NAME, &place) else {
                rasp_crash::tell(NAME, &place);
                let reason = rasp_crash::left_out(NAME, &place).unwrap_or_default();
                let folder = crate::engine::relative(self.root, &place);
                return Err(lost(self.name_of(&folder), reason));
            };
            within(NAME, limits, || self.whole.outline(&folder))
                .map_err(|over| lost(over.path, over.reason))
        });
        let mut outlines = Vec::new();
        for run in runs {
            match run.map_err(|_| anyhow!("the Terraform linter panicked"))? {
                Ok(outline) => outlines.push(outline),
                Err(failure) => linted.failed.push(failure),
            }
        }
        if !linted.failed.is_empty() {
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
            Err(over) => linted.failed.push(lost(over.path, over.reason)),
        }
        Ok(())
    }

    fn has_module(&self, folder: &str) -> bool {
        let is_code = |name: &str| [".tf", ".tf.json"].iter().any(|end| name.ends_with(end));
        let mut selected = self.selected.iter();
        selected.any(|file| folder_of(file) == folder && is_code(file))
            || rasp_write::list(&self.root.join(folder)).map_or(true, |entries| {
                entries.iter().any(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    is_code(&name)
                        && !name.starts_with('.')
                        && !entry.file_type().is_ok_and(|kind| kind.is_dir())
                })
            })
    }

    fn files_in(&self, folder: &str) -> Vec<String> {
        self.selected
            .iter()
            .filter(|file| folder_of(file) == folder)
            .cloned()
            .collect()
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
            || !rasp_write::exists(&self.root.join(path))
    }

    fn found(&self, finding: tflint::Finding) -> Found {
        let fixes = finding.cut.map(|cut| Fix {
            start: cut.start,
            end: cut.end,
            replacement: String::new(),
        });
        Found {
            rule: if finding.rule.starts_with(OWN) {
                finding.rule.into()
            } else {
                format!("tflint/{}", finding.rule).into()
            },
            severity: match finding.severity {
                tflint::Severity::Error => Severity::Error,
                tflint::Severity::Warning | tflint::Severity::Notice => Severity::Warn,
            },
            path: if finding.path.is_empty() {
                self.config_name.as_str().into()
            } else {
                finding.path.into()
            },
            line: finding.line,
            column: finding.column,
            end_line: finding.end_line,
            end_column: finding.end_column,
            message: finding.message.into(),
            has_fix: fixes.is_some(),
            fixes: fixes.into_iter().collect(),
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
            linted.unlinted.extend(
                enabled
                    .folders
                    .iter()
                    .flat_map(|folder| self.files_in(folder)),
            );
            linted.failed.push(lost(
                config.to_owned(),
                format!(
                    "the rules of its plugins {names} did not run, because rasp does not have them and tflint is not installed. Install tflint or set RASP_TFLINT, or accept this with `skip_plugins = true` under `[lint.terraform]` in rasp.toml"
                ),
            ));
            return Ok(());
        };
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let folders: Vec<&String> = enabled.folders.iter().collect();
        let (first, rest) = folders.split_at(folders.len().min(1));
        let mut runs = super::run_bounded(first.to_vec(), 1, |folder| {
            self.official(&binary, (folder, config), true)
        });
        let hung = runs.iter().flatten().find_map(|run| {
            let error = run.as_ref().err()?;
            error
                .downcast_ref::<Stopped>()?
                .ran_out_of_time()
                .then(|| format!("not started, because {error:#}"))
        });
        runs.extend(super::run_bounded(rest.to_vec(), cores, |folder| {
            if let Some(hung) = &hung {
                bail!("{hung}");
            }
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
                    linted.unlinted.extend(self.files_in(folder));
                    linted.failed.push(lost(self.name_of(folder), reason));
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
        let files = self.selected.iter();
        let limits = Limits::per_file(files.filter(|file| folder_of(file) == folder).count())
            .leaves_nothing();
        let mut output = TFLINT.run(binary, &args, &[], &dir, limits)?;
        let mentions = |output: &std::process::Output| {
            String::from_utf8_lossy(&output.stdout).contains(&NOT_INSTALLED.replace('"', "\\\""))
        };
        if may_install && !crate::variables::is_offline() && mentions(&output) {
            let mut init = args.clone();
            init.push("--init".to_owned());
            let installed = TFLINT.run(
                binary,
                &init,
                &[],
                &dir,
                Limits::per_file(self.selected.len()).leaves_nothing(),
            )?;
            if !installed.status.success() {
                bail!("tflint --init failed: {}", super::reason(&installed));
            }
            output = TFLINT.run(binary, &args, &[], &dir, limits)?;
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
            rule: format!("tflint/{}", self.rule.name).into(),
            severity: if self.rule.severity == "error" {
                Severity::Error
            } else {
                Severity::Warn
            },
            path: crate::engine::relative(root, &tflint::normal(&dir.join(&self.range.filename)))
                .into(),
            line: self.range.start.line.max(1),
            column: self.range.start.column.max(1),
            end_line: self.range.end.line.max(1),
            end_column: self.range.end.column.max(1),
            message: self.message.into(),
            has_fix: false,
            fixes: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_chain_of_locals_goes_when_an_earlier_process_wrote_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("main.tf");
        let head = "terraform {\n  required_version = \">= 1.2\"\n}\n";
        let chain = "  a = local.b\n  b = local.c\n  c = 1\n";
        std::fs::write(&file, format!("{head}locals {{\n{chain}}}\n")).unwrap();
        rasp_crash::recall(rasp_crash::Earlier {
            crashes: Vec::new(),
            kept: vec![rasp_crash::Kept {
                what: super::super::WRITTEN_FIXES.to_owned(),
                path: file.clone(),
                value: "1".to_owned(),
            }],
        });
        let options = super::TerraformLint::default();
        let mut unfixed = Vec::new();
        let files = [file.clone()];
        let (files, places) = super::fix(&root, &files, &options, |_| true, &mut unfixed);
        assert!(unfixed.is_empty(), "{unfixed:?}");
        let mut outcome = crate::engine::Outcome::default();
        super::super::add_new(&mut outcome, files, places);
        assert_eq!((outcome.files_fixed, outcome.fixes_applied), (0, 3));
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text, format!("{head}locals {{\n}}\n"));
    }
}
