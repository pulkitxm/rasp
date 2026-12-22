use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::path::{Path, PathBuf};

use rasp_ci::actions::{Analysis, Project, analyze};
use rasp_ci::shell::Issue;

use super::lint_cache::Linted;
use super::shell_scripts::{Embedded, Shellcheck};
use super::{FileFailure, Found, Linter};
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

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Linted {
    let mut projects: BTreeMap<Option<&Path>, Option<Project>> = BTreeMap::new();
    let mut failed = Vec::new();
    let mut workflows = Vec::new();
    for file in files {
        let path = crate::engine::relative(root, file);
        let checked = project_of(&mut projects, file).and_then(|project| {
            let source = std::fs::read(file).map_err(|error| error.to_string())?;
            Ok(Workflow {
                analysis: analyze(&source, file, &path, project),
                path: path.clone(),
                source,
            })
        });
        match checked {
            Ok(workflow) => workflows.push(workflow),
            Err(reason) => failed.push(FileFailure {
                tool: Linter::Actionlint.tool(),
                path,
                reason,
            }),
        }
    }
    let shellcheck = Shellcheck {
        linter: Linter::Actionlint.tool(),
        root,
        follow_sources: true,
    };
    let scripts: Vec<Embedded<'_>> = workflows
        .iter()
        .map(|workflow| Embedded {
            path: &workflow.path,
            scripts: workflow.analysis.scripts(),
            lines: workflow.analysis.script_lines().collect(),
        })
        .collect();
    let checked = shellcheck.check_files(&scripts);
    failed.extend(checked.failed);
    Linted {
        found: workflows
            .into_iter()
            .zip(checked.issues)
            .flat_map(|(workflow, issues)| found(workflow, &issues))
            .collect(),
        failed,
        unchecked: checked.unchecked,
        ..Linted::default()
    }
}

fn project_of<'a, 'f>(
    projects: &'a mut BTreeMap<Option<&'f Path>, Option<Project>>,
    file: &'f Path,
) -> Result<Option<&'a Project>, String> {
    match projects.entry(file.parent()) {
        Entry::Occupied(slot) => Ok(slot.into_mut().as_ref()),
        Entry::Vacant(slot) => Ok(slot.insert(Project::find(file)?).as_ref()),
    }
}

fn found(workflow: Workflow, issues: &[Vec<Issue>]) -> Vec<Found> {
    let Workflow {
        path,
        source,
        analysis,
    } = workflow;
    let python = super::python_steps::check(analysis.python_scripts());
    analysis
        .finish(&source, issues, &python)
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
