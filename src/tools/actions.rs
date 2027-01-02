use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use rasp_ci::actions::{Analysis, Input, Project, Settings, analyze};
use rasp_ci::shell::{Issue, PythonIssue, Script};
use regex::Regex;

use super::lint_cache::{Dependency, Linted};
use super::shell_scripts::{Embedded, Shellcheck};
use super::{FileFailure, Found, Linter, begin};
use crate::diagnostic::Severity;
use crate::text::Text;

pub(crate) fn is_workflow(path: &Path) -> bool {
    super::by_name::WORKFLOWS.is_in(path)
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml"))
        && path
            .parent()
            .is_some_and(|dir| dir.ends_with(".github/workflows"))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ActionsLint {
    #[serde(default)]
    runner_labels: Vec<String>,
    config_variables: Option<Vec<String>>,
    #[serde(default)]
    ignore: BTreeMap<String, Vec<String>>,
}

impl ActionsLint {
    fn settings(&self) -> Settings {
        Settings {
            labels: self.runner_labels.clone(),
            variables: self.config_variables.clone(),
            ignore: self.ignore.clone().into_iter().collect(),
        }
    }

    pub(crate) fn validate(&self) -> anyhow::Result<()> {
        self.settings()
            .check()
            .map_err(|error| anyhow::anyhow!("{error} in [lint.actions]"))
    }
}

const CONFIGS: [&str; 2] = [".github/actionlint.yaml", ".github/actionlint.yml"];

pub(super) fn no_longer_read(root: &Path, files: &[PathBuf]) -> Option<String> {
    let file = files.iter().find(|file| is_workflow(file))?;
    let project = file.parent()?.parent()?.parent()?;
    let found = CONFIGS
        .iter()
        .map(|name| project.join(name))
        .find(|path| rasp_write::is_file(path))?;
    Some(format!(
        "{} is no longer read, because rasp.toml has a [lint.actions] table",
        crate::engine::relative(root, &found)
    ))
}

struct Workflow<'a> {
    file: &'a Path,
    path: String,
    source: Vec<u8>,
    is_without_shellcheck: bool,
    analysis: Analysis,
    deps: Vec<Dependency>,
}

pub(super) const SHELLCHECK_RULE: &str = "actionlint/shellcheck";

pub(crate) fn lint(
    root: &Path,
    files: &[PathBuf],
    own: Option<&ActionsLint>,
    without_shellcheck: &BTreeSet<PathBuf>,
) -> Linted {
    let settings = own.map(ActionsLint::settings);
    let mut projects: BTreeMap<Option<&Path>, Option<Project>> = BTreeMap::new();
    let mut failed = Vec::new();
    let mut workflows = Vec::new();
    let mut seen = HashMap::new();
    for file in files {
        let _working = match begin(Linter::Actionlint.tool(), root, file) {
            Ok(working) => working,
            Err(failure) => {
                failed.push(failure);
                continue;
            }
        };
        let path = crate::engine::relative(root, file);
        let checked = project_of(&mut projects, file, settings.as_ref()).and_then(|project| {
            let source = rasp_write::read(file).map_err(|error| error.to_string())?;
            let analysis = analyze(&source, file, &path, project);
            Ok(Workflow {
                file,
                deps: dependencies(&mut seen, file, project, &analysis),
                analysis,
                path: path.clone(),
                source,
                is_without_shellcheck: without_shellcheck.contains(file),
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
        root,
        follow_sources: true,
        reads_settings: false,
    };
    let scripts: Vec<Embedded<'_>> = workflows
        .iter()
        .map(|workflow| {
            let (scripts, lines) = if workflow.is_without_shellcheck {
                (&[][..], Vec::new())
            } else {
                let analysis = &workflow.analysis;
                (analysis.scripts(), analysis.script_lines().collect())
            };
            Embedded {
                path: &workflow.path,
                scripts,
                lines,
                settings: None,
            }
        })
        .collect();
    let checked = shellcheck.check_files(&scripts);
    failed.extend(checked.failed);
    let python = check_python(&workflows, &mut failed);
    let deps = workflows
        .iter()
        .map(|workflow| (workflow.path.clone(), workflow.deps.clone()))
        .collect();
    let uncacheable = workflows
        .iter()
        .filter(|workflow| sources_files(workflow.analysis.scripts()))
        .map(|workflow| workflow.path.clone())
        .collect();
    let mut all = Vec::new();
    for ((workflow, issues), python) in workflows.into_iter().zip(checked.issues).zip(python) {
        let mut found = found(workflow, &issues, &python, &mut failed);
        if own.is_some() {
            for found in &mut found {
                name_rasp_toml(found);
            }
        }
        all.extend(found);
    }
    Linted {
        deps,
        uncacheable,
        found: all,
        failed,
        unchecked: checked.unchecked,
        ..Linted::default()
    }
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static SOURCING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\bsource\b|(?:^|[\s;&|(){}`!])\.(?:&?[<>]|[\s&&[^\n]]+(?:&>|[^\s;&|)#-]|-[^a-oq-zA-Z]))",
    )
    .expect("the pattern compiles")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static SOURCING_QUOTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:^|[\s;&|(){}`!"'\\])\.["'\\]*[\s&&[^\n]]+(?:["']|\\[;&|)#-][^\s;])"#)
        .expect("the pattern compiles")
});

fn sources_files(scripts: &[Script]) -> bool {
    scripts.iter().any(|script| {
        let plain = script.text.replace("\\\r\n", "").replace("\\\n", "");
        sources_a_file(&plain)
    })
}

fn sources_a_file(plain: &str) -> bool {
    let bare = plain.replace(['\\', '"', '\''], "");
    may_source(plain) && SOURCING_QUOTED.is_match(plain)
        || (bare.contains("source") || may_source(&bare)) && SOURCING.is_match(&bare)
}

fn may_source(text: &str) -> bool {
    let bytes = text.as_bytes();
    let is_start = |byte: &u8| {
        byte.is_ascii_whitespace()
            || !byte.is_ascii()
            || matches!(
                byte,
                0x0B | b';' | b'&' | b'|' | b'(' | b')' | b'{' | b'}' | b'`' | b'!'
            )
            || matches!(byte, b'"' | b'\'' | b'\\')
    };
    let is_end = |byte: &u8| {
        byte.is_ascii_whitespace()
            || !byte.is_ascii()
            || matches!(byte, 0x0B | b'&' | b'<' | b'>' | b'"' | b'\'' | b'\\')
    };
    memchr::memchr_iter(b'.', bytes).any(|at| {
        let before = at.checked_sub(1).and_then(|at| bytes.get(at));
        before.is_none_or(is_start) && bytes.get(at + 1).is_some_and(is_end)
    })
}

fn check_python(
    workflows: &[Workflow<'_>],
    failed: &mut Vec<FileFailure>,
) -> Vec<Vec<Vec<PythonIssue>>> {
    workflows
        .iter()
        .map(|workflow| {
            let _working = rasp_crash::working(Linter::Actionlint.tool(), workflow.file);
            let scripts: Vec<_> = workflow.analysis.python_scripts().iter().collect();
            let lines = workflow.analysis.python_script_lines();
            lines
                .zip(super::python_steps::check(&scripts))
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

fn dependencies(
    seen: &mut HashMap<PathBuf, Dependency>,
    file: &Path,
    project: Option<&Project>,
    analysis: &Analysis,
) -> Vec<Dependency> {
    let top = project.map(Project::root);
    let above = top
        .and_then(Path::parent)
        .map_or(0, |dir| dir.ancestors().count());
    let dirs = file.ancestors().skip(1);
    let looked_at = dirs
        .take(file.ancestors().count().saturating_sub(above + 1))
        .flat_map(|dir| [dir.join(".github/workflows"), dir.join(".git")]);
    let mut exists = |path: PathBuf| {
        let look = |path: &PathBuf| Dependency::observe(path.clone(), false);
        seen.entry(path).or_insert_with_key(look).clone()
    };
    let mut deps: Vec<Dependency> = looked_at.map(&mut exists).collect();
    deps.extend(analysis.inputs().iter().map(|input| match input {
        Input::Content(path, Some(bytes)) => Dependency::read(path.clone(), bytes),
        Input::Content(path, None) => Dependency::unread(path.clone()),
        Input::Existence(path) => exists(path.clone()),
    }));
    deps
}

fn project_of<'a, 'f>(
    projects: &'a mut BTreeMap<Option<&'f Path>, Option<Project>>,
    file: &'f Path,
    settings: Option<&Settings>,
) -> Result<Option<&'a Project>, String> {
    match projects.entry(file.parent()) {
        Entry::Occupied(slot) => Ok(slot.into_mut().as_ref()),
        Entry::Vacant(slot) => {
            let project = settings.map_or_else(
                || Project::find(file),
                |settings| Project::find_with(file, settings),
            )?;
            Ok(slot.insert(project).as_ref())
        }
    }
}

fn name_rasp_toml(found: &mut Found) {
    let rules = ["actionlint/runner-label", "actionlint/expression"];
    let message = found.message.to_string();
    if rules.contains(&found.rule.as_str()) && message.contains("in actionlint.yaml") {
        found.message = message
            .replace(
                "in actionlint.yaml config file",
                "under [lint.actions] in rasp.toml",
            )
            .replace("in actionlint.yaml", "under [lint.actions] in rasp.toml")
            .into();
    }
}

fn end_of_local_use(line: &str, column: usize) -> Option<usize> {
    let shown: String = line
        .chars()
        .skip(column.checked_sub(1)?)
        .take_while(|c| !matches!(c, ' ' | '\t'))
        .collect();
    shown
        .trim_start_matches(['"', '\''])
        .starts_with("./")
        .then(|| column + shown.chars().count() - 1)
}

fn found(
    workflow: Workflow<'_>,
    issues: &[Vec<Issue>],
    python: &[Vec<PythonIssue>],
    failed: &mut Vec<FileFailure>,
) -> Vec<Found> {
    let _working = rasp_crash::working(Linter::Actionlint.tool(), workflow.file);
    let Workflow {
        path,
        source,
        analysis,
        ..
    } = workflow;
    let checked = analysis.finish(&source, issues, python);
    failed.extend(checked.unchecked.iter().map(|unchecked| FileFailure {
        tool: Linter::Actionlint.tool(),
        path: path.clone(),
        reason: unchecked.to_string(),
    }));
    let source = String::from_utf8_lossy(&source);
    let lines: Vec<&str> = source.lines().collect();
    let last_shown =
        |line: usize, column: usize| end_of_local_use(lines.get(line.checked_sub(1)?)?, column);
    checked
        .findings
        .into_iter()
        .map(|finding| Found {
            rule: format!("actionlint/{}", finding.rule).into(),
            severity: Severity::Error,
            path: Text::from(&path),
            line: finding.line,
            column: finding.column,
            end_line: finding.line,
            end_column: last_shown(finding.line, finding.column).unwrap_or(finding.end_column),
            message: finding.message.into(),
            has_fix: false,
            fixes: Vec::new(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{SOURCING, SOURCING_QUOTED, sources_a_file};
    use crate::generate::Random;

    #[test]
    fn a_sourced_file_is_found_as_the_patterns_find_it() {
        const PARTS: [&str; 30] = [
            ".", ".", ".", " ", " ", "\n", "\t", "\u{b}", "\u{85}", "\u{a0}", ";", "&", "|", "(",
            "{", "!", "`", "\"", "'", "\\", "<", ">", "-", "#", "a", "p", "ä", "source", "sou",
            "rce",
        ];
        let mut random = Random::new(11);
        let mut found = 0;
        for _ in 0..40_000 {
            let text: String = std::iter::repeat_with(|| PARTS[random.below(PARTS.len())])
                .take(5)
                .collect();
            let bare = text.replace(['\\', '"', '\''], "");
            let expected = SOURCING_QUOTED.is_match(&text) || SOURCING.is_match(&bare);
            assert_eq!(sources_a_file(&text), expected, "{text:?}");
            found += usize::from(expected);
        }
        assert!((2000..38_000).contains(&found), "{found}");
    }
}
