use super::{Context, Rule};
use crate::Severity;
use crate::actions::ast::{Exec, ExecRun, Job, Pos, Step};
use crate::actions::go::{from, sub};
use crate::actions::report::{Report, Reports};
use crate::shell::{Dialect, Issue, Script};

const EXCLUDED: [u32; 7] = [1091, 2194, 2050, 2153, 2154, 2157, 2043];

#[derive(Debug, Default)]
pub(crate) struct Shellcheck {
    workflow_shell: String,
    job_shell: String,
    on_windows: bool,
    pub(crate) positions: Vec<Pos>,
    pub(crate) scripts: Vec<Script>,
}

fn mask_expressions(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("${{") {
        let Some(length) = from(rest, start).find("}}").map(|end| end + 2) else {
            break;
        };
        out.push_str(sub(rest, 0, start));
        out.extend(std::iter::repeat_n('_', length));
        rest = from(rest, start + length);
    }
    out.push_str(rest);
    out
}

impl Shellcheck {
    fn dialect(&self, run: &ExecRun) -> Option<Dialect> {
        let shell = match &run.shell {
            Some(shell) => shell.value.as_str(),
            None if !self.job_shell.is_empty() => &self.job_shell,
            None if !self.workflow_shell.is_empty() => &self.workflow_shell,
            None if self.on_windows => "pwsh",
            None => "bash",
        };
        if shell == "bash" || shell.starts_with("bash ") {
            Some(Dialect::Bash)
        } else if shell == "sh" || shell.starts_with("sh ") {
            Some(Dialect::Sh)
        } else {
            None
        }
    }

    pub(crate) fn reports(&self, issues: &[Vec<Issue>]) -> Vec<Report> {
        let mut out = Reports::new("shellcheck");
        for (pos, issues) in self.positions.iter().zip(issues) {
            for issue in issues {
                let level = match issue.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                    Severity::Info => "info",
                    Severity::Style => "style",
                };
                let message = issue.message.strip_suffix('.').unwrap_or(&issue.message);
                out.add(
                    *pos,
                    format!(
                        "shellcheck reported issue in this script: SC{}:{level}:{}:{}: {message}",
                        issue.code,
                        i64::try_from(issue.line).unwrap_or(i64::MAX) - 1,
                        issue.column
                    ),
                );
            }
        }
        out.items
    }
}

impl<'a> Rule<'a> for Shellcheck {
    fn workflow_pre(&mut self, cx: &mut Context<'a>, _out: &mut Reports) {
        let shell = cx.workflow.defaults.as_ref().and_then(|d| d.shell.as_ref());
        self.workflow_shell = shell.map_or_default(|s| s.value.clone());
    }

    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, _out: &mut Reports) {
        let shell = job.defaults.as_ref().and_then(|d| d.shell.as_ref());
        self.job_shell = shell.map_or_default(|s| s.value.clone());
        self.on_windows = job.runs_on.iter().flat_map(|r| &r.labels).any(|label| {
            let label = label.value.to_lowercase();
            label == "windows" || label.starts_with("windows-")
        });
    }

    fn step(&mut self, _cx: &mut Context<'a>, step: &'a Step, _out: &mut Reports) {
        let Some(Exec::Run(run)) = &step.exec else {
            return;
        };
        let (Some(source), Some(dialect)) = (&run.run, self.dialect(run)) else {
            return;
        };
        let setup = if dialect == Dialect::Bash {
            "set -eo pipefail"
        } else {
            "set -e"
        };
        self.positions.push(run.run_pos);
        self.scripts.push(Script {
            text: format!("{setup}\n{}\n", mask_expressions(&source.value)),
            dialect: Some(dialect),
            excluded: EXCLUDED.to_vec(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expressions_are_masked() {
        assert_eq!(mask_expressions("a ${{ x }} ${{ y"), "a ________ ${{ y");
        assert_eq!(mask_expressions("plain"), "plain");
    }
}
