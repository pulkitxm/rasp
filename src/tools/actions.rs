use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use rasp_ci::actions::{Analysis, Project, analyze};
use rasp_ci::shell::{Dialect, Issue, Script, ShellLinter};
use serde::Deserialize;

use super::{Found, run_bounded, run_tool, shell};
use crate::diagnostic::Severity;

const SCRIPTS_PER_RUN: usize = 64;

pub(crate) fn is_workflow(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml"))
        && path
            .parent()
            .is_some_and(|dir| dir.ends_with(".github/workflows"))
}

struct Workflow {
    path: String,
    source: Vec<u8>,
    analysis: Analysis,
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Vec<Found>> {
    let mut projects: BTreeMap<Option<&Path>, Option<Project>> = BTreeMap::new();
    for file in files {
        if let std::collections::btree_map::Entry::Vacant(slot) = projects.entry(file.parent()) {
            _ = slot.insert(Project::find(file).map_err(failed)?);
        }
    }
    let workflows = run_bounded(files.iter().collect(), cores(), |file| {
        let project = projects.get(&file.parent()).and_then(Option::as_ref);
        read(root, file, project)
    })
    .into_iter()
    .map(|result| result.map_err(|_| failed("it panicked".to_owned()))?)
    .collect::<Result<Vec<Workflow>>>()?;
    let scripts: Vec<Script> = workflows
        .iter()
        .flat_map(|workflow| workflow.analysis.scripts().iter().cloned())
        .collect();
    let mut issues = Shellcheck { root }
        .lint(&scripts)
        .map_err(failed)?
        .into_iter();
    Ok(workflows
        .into_iter()
        .flat_map(|workflow| {
            let count = workflow.analysis.scripts().len();
            let own: Vec<Vec<Issue>> = issues.by_ref().take(count).collect();
            found(workflow, &own)
        })
        .collect())
}

fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

fn failed(reason: String) -> anyhow::Error {
    anyhow::anyhow!("actionlint failed: {reason}")
}

fn read(root: &Path, file: &Path, project: Option<&Project>) -> Result<Workflow> {
    let source = std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
    let path = crate::engine::relative(root, file);
    let analysis = analyze(&source, file, &path, project).map_err(failed)?;
    Ok(Workflow {
        path,
        source,
        analysis,
    })
}

fn found(workflow: Workflow, issues: &[Vec<Issue>]) -> Vec<Found> {
    let Workflow {
        path,
        source,
        analysis,
    } = workflow;
    analysis
        .finish(&source, issues)
        .into_iter()
        .map(|finding| Found {
            rule: format!("actionlint/{}", finding.rule),
            severity: Severity::Error,
            path: path.clone(),
            line: finding.line,
            column: finding.column,
            end_line: finding.line,
            end_column: finding.end_column,
            message: finding.message,
            fixes: Vec::new(),
        })
        .collect()
}

struct Shellcheck<'a> {
    root: &'a Path,
}

#[derive(Deserialize)]
struct Comment {
    file: PathBuf,
    line: usize,
    column: usize,
    level: String,
    code: u32,
    message: String,
}

impl ShellLinter for Shellcheck<'_> {
    fn lint(&self, scripts: &[Script]) -> Result<Vec<Vec<Issue>>, String> {
        self.check(scripts).map_err(|error| format!("{error:#}"))
    }
}

impl Shellcheck<'_> {
    fn check(&self, scripts: &[Script]) -> Result<Vec<Vec<Issue>>> {
        let mut issues = vec![Vec::new(); scripts.len()];
        if scripts.is_empty() {
            return Ok(issues);
        }
        let dir = tempfile::tempdir().context("cannot create a directory for the scripts")?;
        let mut groups: BTreeMap<(&str, &[u32]), BTreeMap<&str, Vec<usize>>> = BTreeMap::new();
        for (index, script) in scripts.iter().enumerate() {
            groups
                .entry((dialect(script.dialect), &script.excluded))
                .or_default()
                .entry(&script.text)
                .or_default()
                .push(index);
        }
        let mut runs = Vec::new();
        for ((dialect, excluded), texts) in &groups {
            let texts: Vec<(&&str, &Vec<usize>)> = texts.iter().collect();
            for chunk in texts.chunks(SCRIPTS_PER_RUN) {
                let mut paths = Vec::new();
                for (text, uses) in chunk {
                    let name = uses.first().map_or_else(String::new, usize::to_string);
                    let path = dir.path().join(name);
                    std::fs::write(&path, text)
                        .with_context(|| format!("cannot write {}", path.display()))?;
                    paths.push(path);
                }
                runs.push((*dialect, *excluded, paths, chunk.to_vec()));
            }
        }
        let results = run_bounded(runs, cores(), |(dialect, excluded, paths, chunk)| {
            self.run(dialect, excluded, &paths)
                .map(|found| (chunk, found))
        });
        for result in results {
            let (chunk, found) = result.map_err(|_| anyhow::anyhow!("shellcheck panicked"))??;
            for ((_, uses), own) in chunk.into_iter().zip(found) {
                for index in uses {
                    if let Some(slot) = issues.get_mut(*index) {
                        slot.clone_from(&own);
                    }
                }
            }
        }
        Ok(issues)
    }

    fn run(&self, dialect: &str, excluded: &[u32], paths: &[PathBuf]) -> Result<Vec<Vec<Issue>>> {
        let excluded: Vec<String> = excluded.iter().map(u32::to_string).collect();
        let mut args: Vec<String> = ["--norc", "-f", "json", "-x", "--shell", dialect, "-e"]
            .map(str::to_owned)
            .to_vec();
        args.push(excluded.join(","));
        args.extend(paths.iter().map(|path| path.display().to_string()));
        let output = run_tool(
            &shell::SHELLCHECK,
            &args,
            None,
            Some(self.root),
            crate::child::Limits::per_file(paths.len()),
        )?;
        if output.status.code().is_none_or(|code| code > 1) {
            bail!("shellcheck failed: {}", super::reason(&output));
        }
        let comments: Vec<Comment> =
            serde_json::from_slice(&output.stdout).context("shellcheck printed invalid JSON")?;
        let mut issues = vec![Vec::new(); paths.len()];
        for comment in comments {
            let own = paths.iter().position(|path| *path == comment.file);
            if let Some(slot) = own.and_then(|index| issues.get_mut(index)) {
                slot.push(Issue {
                    code: comment.code,
                    severity: severity(&comment.level),
                    line: comment.line,
                    column: comment.column,
                    message: comment.message,
                });
            }
        }
        Ok(issues)
    }
}

const fn dialect(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Sh => "sh",
        Dialect::Bash => "bash",
        Dialect::Dash => "dash",
        Dialect::Ksh => "ksh",
    }
}

fn severity(level: &str) -> rasp_ci::Severity {
    match level {
        "error" => rasp_ci::Severity::Error,
        "warning" => rasp_ci::Severity::Warning,
        "info" => rasp_ci::Severity::Info,
        _ => rasp_ci::Severity::Style,
    }
}
