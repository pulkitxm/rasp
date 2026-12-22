use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use rasp_ci::Severity;
use rasp_ci::shell::{Dialect, Issue, Script};
use serde::Deserialize;

use super::managed::NotInstalled;
use super::shell::SHELLCHECK;
use super::{ScriptsUnchecked, cores, run_bounded, run_tool};
use crate::child::Stopped;

const SCRIPTS_PER_RUN: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Task<'a> {
    dialect: Option<&'static str>,
    excluded: &'a [u32],
    text: &'a str,
}

impl<'a> From<&'a Script> for Task<'a> {
    fn from(script: &'a Script) -> Self {
        Self {
            dialect: script.dialect.map(dialect),
            excluded: &script.excluded,
            text: &script.text,
        }
    }
}

pub(super) struct Shellcheck<'a> {
    pub(super) linter: &'static str,
    pub(super) root: &'a Path,
    pub(super) follow_sources: bool,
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

impl Shellcheck<'_> {
    pub(super) fn check_files(
        &self,
        files: &[&[Script]],
    ) -> (Vec<Vec<Vec<Issue>>>, Option<anyhow::Error>) {
        let scripts = files.concat();
        let mut issues = vec![Vec::new(); scripts.len()];
        let unchecked = self.check(&scripts, &mut issues).err().map(|error| {
            if error.is::<NotInstalled>() {
                return error;
            }
            let error = error
                .downcast::<Stopped>()
                .map_or_else(|error| error, anyhow::Error::from);
            error.context(ScriptsUnchecked {
                tool: SHELLCHECK.name,
                linter: self.linter,
            })
        });
        let mut issues = issues.into_iter();
        let by_file = files
            .iter()
            .map(|scripts| issues.by_ref().take(scripts.len()).collect())
            .collect();
        (by_file, unchecked)
    }

    fn check(&self, scripts: &[Script], issues: &mut [Vec<Issue>]) -> Result<()> {
        if scripts.is_empty() {
            return Ok(());
        }
        let mut uses: BTreeMap<Task<'_>, Vec<usize>> = BTreeMap::new();
        for (index, script) in scripts.iter().enumerate() {
            uses.entry(Task::from(script)).or_default().push(index);
        }
        let dir = tempfile::tempdir().context("cannot create a directory for the scripts")?;
        let mut tasks = Vec::new();
        for (index, task) in uses.keys().enumerate() {
            let path = dir.path().join(index.to_string());
            std::fs::write(&path, task.text)
                .with_context(|| format!("cannot write {}", path.display()))?;
            tasks.push((*task, path));
        }
        let runs = tasks
            .chunk_by(|(a, _), (b, _)| (a.dialect, a.excluded) == (b.dialect, b.excluded))
            .flat_map(|same| same.chunks(SCRIPTS_PER_RUN))
            .collect();
        let mut results = Vec::new();
        for result in run_bounded(runs, cores(), |run| self.run_apart(run)) {
            results.extend(result.map_err(|_| anyhow::anyhow!("shellcheck panicked"))?);
        }
        let mut outcome = Ok(());
        for (indexes, result) in uses.values().zip(results) {
            match result {
                Ok(found) => {
                    for index in indexes {
                        if let Some(slot) = issues.get_mut(*index) {
                            slot.clone_from(&found);
                        }
                    }
                }
                Err(error) => outcome = outcome.and(Err(error)),
            }
        }
        outcome
    }

    fn run_apart(&self, tasks: &[(Task<'_>, PathBuf)]) -> Vec<Result<Vec<Issue>>> {
        match self.run(tasks) {
            Ok(issues) => issues.into_iter().map(Ok).collect(),
            Err(error) if error.is::<Stopped>() && tasks.len() > 1 => {
                let (first, second) = tasks.split_at(tasks.len().div_euclid(2));
                let mut results = self.run_apart(first);
                results.extend(self.run_apart(second));
                results
            }
            Err(error) => std::iter::once(Err(error))
                .chain(tasks.iter().skip(1).map(|_| Ok(Vec::new())))
                .collect(),
        }
    }

    fn run(&self, tasks: &[(Task<'_>, PathBuf)]) -> Result<Vec<Vec<Issue>>> {
        let Some((first, _)) = tasks.first() else {
            return Ok(Vec::new());
        };
        let excluded: Vec<String> = first.excluded.iter().map(u32::to_string).collect();
        let mut args = ["--norc", "-f", "json"].map(str::to_owned).to_vec();
        args.push(format!("--exclude={}", excluded.join(",")));
        args.extend(first.dialect.map(|dialect| format!("--shell={dialect}")));
        if self.follow_sources {
            args.push("-x".to_owned());
        }
        args.extend(tasks.iter().map(|(_, path)| path.display().to_string()));
        let output = run_tool(
            &SHELLCHECK,
            &args,
            None,
            Some(self.root),
            crate::child::Limits::per_file(tasks.len()),
        )?;
        if output.status.code().is_none_or(|code| code > 1) {
            bail!("shellcheck failed: {}", super::reason(&output));
        }
        let comments: Vec<Comment> =
            serde_json::from_slice(&output.stdout).context("shellcheck printed invalid JSON")?;
        let mut issues = vec![Vec::new(); tasks.len()];
        for comment in comments {
            let own = tasks.iter().position(|(_, path)| *path == comment.file);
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

fn severity(level: &str) -> Severity {
    match level {
        "error" => Severity::Error,
        "warning" => Severity::Warning,
        "info" => Severity::Info,
        _ => Severity::Style,
    }
}
