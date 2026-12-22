use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use rasp_ci::actions::{Analysis, Project, analyze};
use rasp_ci::shell::{Issue, Script};

use super::Found;
use super::lint_cache::Linted;
use super::shell_scripts::Shellcheck;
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

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let mut projects: BTreeMap<Option<&Path>, Option<Project>> = BTreeMap::new();
    for file in files {
        if let Entry::Vacant(slot) = projects.entry(file.parent()) {
            _ = slot.insert(Project::find(file).map_err(failed)?);
        }
    }
    let workflows = files
        .iter()
        .map(|file| {
            let project = projects.get(&file.parent()).and_then(Option::as_ref);
            read(root, file, project)
        })
        .collect::<Result<Vec<Workflow>>>()?;
    let scripts: Vec<&[Script]> = workflows
        .iter()
        .map(|workflow| workflow.analysis.scripts())
        .collect();
    let shellcheck = Shellcheck {
        linter: "actionlint",
        root,
        follow_sources: true,
    };
    let paths: Vec<String> = workflows
        .iter()
        .map(|workflow| workflow.path.clone())
        .collect();
    let checked = shellcheck.check_files(&paths, &scripts);
    Ok(Linted {
        found: workflows
            .into_iter()
            .zip(checked.issues)
            .flat_map(|(workflow, issues)| found(workflow, &issues))
            .collect(),
        failed: checked.failed,
        unchecked: checked.unchecked,
        ..Linted::default()
    })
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
