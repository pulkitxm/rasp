use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use rasp_ci::actions::{Analysis, Input, Project, analyze};
use rasp_ci::shell::{Issue, PythonIssue, Script};
use regex::Regex;

use super::lint_cache::{Dependency, Linted};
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
    deps: Vec<Dependency>,
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Linted {
    let mut projects: BTreeMap<Option<&Path>, Option<Project>> = BTreeMap::new();
    let mut failed = Vec::new();
    let mut workflows = Vec::new();
    let mut seen = HashMap::new();
    for file in files {
        let path = crate::engine::relative(root, file);
        let checked = project_of(&mut projects, file).and_then(|project| {
            let source = std::fs::read(file).map_err(|error| error.to_string())?;
            let analysis = analyze(&source, file, &path, project);
            Ok(Workflow {
                deps: observe(&mut seen, &inputs(file, project, &analysis)),
                analysis,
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
    let python = check_python(&workflows, &mut failed);
    Linted {
        deps: workflows
            .iter()
            .map(|workflow| (workflow.path.clone(), workflow.deps.clone()))
            .collect(),
        uncacheable: workflows
            .iter()
            .filter(|workflow| sources_files(workflow.analysis.scripts()))
            .map(|workflow| workflow.path.clone())
            .collect(),
        found: workflows
            .into_iter()
            .zip(checked.issues)
            .zip(python)
            .flat_map(|((workflow, issues), python)| found(workflow, &issues, &python))
            .collect(),
        failed,
        unchecked: checked.unchecked,
    }
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static SOURCING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\bsource\b|(?:^|[\n;&|(){}`!"']|\b(?:then|do|else|if|while|until|elif|time|command|builtin)\b|=\S*[ \t])[ \t]*\\?["']?\.["']?(?:\\|[ \t]+[^\s;&|)#]|[ \t]+\\)"#,
    )
    .expect("the pattern compiles")
});

fn sources_files(scripts: &[Script]) -> bool {
    scripts.iter().any(|script| SOURCING.is_match(&script.text))
}

fn check_python(
    workflows: &[Workflow],
    failed: &mut Vec<FileFailure>,
) -> Vec<Vec<Vec<PythonIssue>>> {
    let scripts: Vec<_> = workflows
        .iter()
        .flat_map(|workflow| workflow.analysis.python_scripts())
        .collect();
    let mut results = super::python_steps::check(&scripts).into_iter();
    workflows
        .iter()
        .map(|workflow| {
            let lines = workflow.analysis.python_script_lines();
            lines
                .zip(results.by_ref())
                .map(|(line, result)| {
                    result.unwrap_or_else(|reason| {
                        failed.push(FileFailure {
                            tool: Linter::Actionlint.tool(),
                            path: workflow.path.clone(),
                            reason: format!(
                                "the Python script at line {line} was not checked: {reason}"
                            ),
                        });
                        Vec::new()
                    })
                })
                .collect()
        })
        .collect()
}

fn inputs(file: &Path, project: Option<&Project>, analysis: &Analysis) -> Vec<(PathBuf, bool)> {
    let top = project.map(Project::root);
    let above = top
        .and_then(Path::parent)
        .map_or(0, |dir| dir.ancestors().count());
    let dirs = file.ancestors().skip(1);
    let looked_at = dirs
        .take(file.ancestors().count().saturating_sub(above + 1))
        .flat_map(|dir| {
            [
                (dir.join(".github/workflows"), false),
                (dir.join(".git"), false),
            ]
        });
    let read = analysis.inputs().iter().map(|input| match input {
        Input::Content(path) => (path.clone(), true),
        Input::Existence(path) => (path.clone(), false),
    });
    looked_at.chain(read).collect()
}

fn observe(
    seen: &mut HashMap<(PathBuf, bool), Dependency>,
    inputs: &[(PathBuf, bool)],
) -> Vec<Dependency> {
    let look = |(path, content): &(PathBuf, bool)| Dependency::observe(path.clone(), *content);
    inputs
        .iter()
        .map(|input| seen.entry(input.clone()).or_insert_with_key(look).clone())
        .collect()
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

fn found(workflow: Workflow, issues: &[Vec<Issue>], python: &[Vec<PythonIssue>]) -> Vec<Found> {
    let Workflow {
        path,
        source,
        analysis,
        ..
    } = workflow;
    analysis
        .finish(&source, issues, python)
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
