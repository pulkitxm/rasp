use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use rasp_ci::actions::{Analysis, Project, analyze};
use rasp_ci::shell::{Issue, Script, ShellLinter as _};

use super::shell_scripts::Shellcheck;
use super::{Found, cores, run_bounded};
use crate::diagnostic::Severity;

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
    .map(|result| result.map_err(|_| failed("it panicked"))?)
    .collect::<Result<Vec<Workflow>>>()?;
    let scripts: Vec<Script> = workflows
        .iter()
        .flat_map(|workflow| workflow.analysis.scripts().iter().cloned())
        .collect();
    let shellcheck = Shellcheck {
        root,
        follow_sources: true,
    };
    let mut issues = shellcheck.lint(&scripts).map_err(failed)?.into_iter();
    Ok(workflows
        .into_iter()
        .flat_map(|workflow| {
            let count = workflow.analysis.scripts().len();
            let own: Vec<Vec<Issue>> = issues.by_ref().take(count).collect();
            found(workflow, &own)
        })
        .collect())
}

fn failed(reason: impl std::fmt::Display) -> anyhow::Error {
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
