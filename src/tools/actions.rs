use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use serde_yaml_ng::Value;

use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::workflow_uses::{Kind, Uses, quotes};
use super::{FileFailure, Found, run_bounded, run_tool, shell};
use crate::diagnostic::Severity;

pub(crate) static ACTIONLINT: Tool = Tool {
    name: "actionlint",
    version: "1.7.12",
    env: "RASP_ACTIONLINT",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_linux_amd64.tar.gz",
            sha256: "8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8",
            archive: Archive::TarGz,
            member: "actionlint",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_linux_arm64.tar.gz",
            sha256: "325e971b6ba9bfa504672e29be93c24981eeb1c07576d730e9f7c8805afff0c6",
            archive: Archive::TarGz,
            member: "actionlint",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_darwin_amd64.tar.gz",
            sha256: "5b44c3bc2255115c9b69e30efc0fecdf498fdb63c5d58e17084fd5f16324c644",
            archive: Archive::TarGz,
            member: "actionlint",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_darwin_arm64.tar.gz",
            sha256: "aba9ced2dee8d27fecca3dc7feb1a7f9a52caefa1eb46f3271ea66b6e0e6953f",
            archive: Archive::TarGz,
            member: "actionlint",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_windows_amd64.zip",
            sha256: "6e7241b51e6817ea6a047693d8e6fed13b31819c9a0dd6c5a726e1592d22f6e9",
            archive: Archive::Zip,
            member: "actionlint.exe",
        },
    ],
};

pub(crate) fn is_workflow(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml"))
        && path
            .parent()
            .is_some_and(|dir| dir.ends_with(".github/workflows"))
}

#[derive(Debug, Deserialize)]
struct Finding {
    message: String,
    filepath: String,
    line: usize,
    column: usize,
    kind: String,
    end_column: usize,
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let shellcheck = shell::SHELLCHECK.binary()?;
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let rels: Vec<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let long: Vec<bool> = files.iter().map(|file| has_long_script(file)).collect();
    let runs = run_bounded(rels.iter().zip(&long).collect(), cores, |(rel, long)| {
        lint_one(root, rel, (!long).then_some(shellcheck.as_path()))
    });
    let mut linted = Linted::from(Vec::new());
    for (rel, _) in rels.iter().zip(&long).filter(|(_, long)| **long) {
        linted.failed.push(FileFailure {
            tool: ACTIONLINT.name,
            path: rel.clone(),
            reason: "a script of about 64 KiB or more is too long for ShellCheck, so the file was linted without it"
                .to_owned(),
            stopped: false,
        });
    }
    for (rel, run) in rels.iter().zip(runs) {
        match run.map_err(|_| anyhow::anyhow!("actionlint panicked"))? {
            Ok(found) => linted.found.extend(found),
            Err(error) => {
                let stopped = error.downcast::<crate::child::Stopped>()?;
                let reason = match lint_one(root, rel, None) {
                    Ok(found) => {
                        linted.found.extend(found);
                        format!("{stopped}, so the file was linted without ShellCheck")
                    }
                    Err(_) => stopped.to_string(),
                };
                linted.failed.push(FileFailure {
                    tool: ACTIONLINT.name,
                    path: rel.clone(),
                    reason,
                    stopped: true,
                });
            }
        }
    }
    Ok(linted)
}

const LONGEST_SCRIPT: usize = 65_000;

fn has_long_script(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    if text.len() <= LONGEST_SCRIPT {
        return false;
    }
    let text = text.trim_start_matches('\u{feff}');
    let Ok(workflow) = serde_yaml_ng::from_str::<Value>(text) else {
        return true;
    };
    let shell = default_shell(&workflow);
    let jobs = workflow.get("jobs").and_then(Value::as_mapping);
    jobs.into_iter().flat_map(|jobs| jobs.values()).any(|job| {
        let shell = default_shell(job)
            .or(shell)
            .or_else(|| runs_on_windows(job).then_some("pwsh"));
        let steps = job.get("steps").and_then(Value::as_sequence);
        steps.into_iter().flatten().any(|step| {
            let own = step.get("shell").and_then(Value::as_str);
            let script = step.get("run").and_then(Value::as_str);
            script.is_some_and(|script| script.len() > LONGEST_SCRIPT)
                && own.or(shell).is_none_or(is_checked_shell)
        })
    })
}

fn runs_on_windows(job: &Value) -> bool {
    let labels = job.get("runs-on");
    let labels = labels
        .and_then(|runner| runner.get("labels"))
        .or(labels)
        .map(|labels| {
            labels
                .as_sequence()
                .map_or_else(|| std::slice::from_ref(labels), Vec::as_slice)
        });
    labels
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(|label| {
            let label = label.to_ascii_lowercase();
            label == "windows" || label.starts_with("windows-")
        })
}

fn default_shell(level: &Value) -> Option<&str> {
    level.get("defaults")?.get("run")?.get("shell")?.as_str()
}

fn is_checked_shell(shell: &str) -> bool {
    matches!(shell.split(' ').next(), Some("sh" | "bash"))
}

fn lint_one(root: &Path, rel: &str, shellcheck: Option<&Path>) -> Result<Vec<Found>> {
    let args = vec![
        "-format={{json .}}".to_owned(),
        "-no-color".to_owned(),
        shellcheck.map_or_else(
            || "-shellcheck=".to_owned(),
            |shellcheck| format!("-shellcheck={}", shellcheck.display()),
        ),
        rel.to_owned(),
    ];
    let output = run_tool(
        &ACTIONLINT,
        &args,
        None,
        Some(root),
        crate::child::Limits::per_file(1),
    )?;
    if output.status.code().is_none_or(|code| code > 1) {
        bail!("actionlint failed: {}", super::reason(&output));
    }
    let findings: Vec<Finding> =
        serde_json::from_slice(&output.stdout).context("actionlint printed invalid JSON")?;
    Ok(at_first_use(root, rel, without_repeats(findings))
        .into_iter()
        .map(|finding| Found {
            rule: format!("actionlint/{}", finding.kind),
            severity: Severity::Error,
            path: finding.filepath,
            line: finding.line,
            column: finding.column,
            end_line: finding.line,
            end_column: finding.end_column,
            message: finding.message,
            fixes: Vec::new(),
        })
        .collect())
}

fn broken_call(message: &str) -> Option<&str> {
    message
        .strip_prefix("could not read reusable workflow file for ")
        .or_else(|| message.strip_prefix("error while parsing reusable workflow "))
}

fn malformed_call(message: &str) -> Option<String> {
    let call = message.strip_prefix("reusable workflow call ")?;
    quotes(call)
        .next()
        .filter(|_| call.contains(" at \"uses\" is not following the format "))
}

fn without_repeats(findings: Vec<Finding>) -> Vec<Finding> {
    let malformed: HashSet<String> = findings
        .iter()
        .filter_map(|finding| malformed_call(&finding.message))
        .collect();
    findings
        .into_iter()
        .filter(|finding| {
            broken_call(&finding.message)
                .and_then(|broken| quotes(broken).next())
                .is_none_or(|call| !malformed.contains(&call))
        })
        .collect()
}

fn is_about_one_use(message: &str) -> bool {
    message.contains(" defined at \"./")
}

fn last_shown(line: &str, column: usize) -> usize {
    let shown = line
        .chars()
        .skip(column.saturating_sub(1))
        .take_while(|c| !matches!(c, ' ' | '\t'))
        .count();
    column + shown.saturating_sub(1)
}

fn at_first_use(root: &Path, rel: &str, findings: Vec<Finding>) -> Vec<Finding> {
    let text = crate::engine::read_text(root.join(rel)).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let mut uses = None;
    findings
        .into_iter()
        .map(|mut finding| {
            let kind = if broken_call(&finding.message).is_some() {
                "workflow-call".clone_into(&mut finding.kind);
                Kind::Workflow
            } else if finding.kind == "action" && !is_about_one_use(&finding.message) {
                Kind::Action
            } else {
                return finding;
            };
            if let Some((line, column)) = uses
                .get_or_insert_with(|| Uses::read(root, rel, &text))
                .first(kind, &finding.message)
            {
                finding.line = line;
                finding.column = column;
                let shown = lines.get(line.saturating_sub(1)).copied();
                finding.end_column = last_shown(shown.unwrap_or(""), column);
            }
            finding
        })
        .collect()
}
