use super::{Context, Rule};
use crate::actions::ast::{Exec, Job, Runner, Step, Text};
use crate::actions::go::{quote, sorted_quotes};
use crate::actions::report::Reports;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Platform {
    #[default]
    Any,
    Unix,
    Windows,
}

impl Platform {
    const fn shells(self) -> &'static [&'static str] {
        match self {
            Self::Any => &["bash", "pwsh", "python", "sh", "cmd", "powershell"],
            Self::Windows => &["bash", "pwsh", "python", "cmd", "powershell"],
            Self::Unix => &["bash", "pwsh", "python", "sh"],
        }
    }

    const fn suffix(self) -> &'static str {
        match self {
            Self::Any => "",
            Self::Windows => " on Windows",
            Self::Unix => " on macOS or Linux",
        }
    }

    fn of(runner: &Runner) -> Self {
        let mut platform = Self::Any;
        for label in &runner.labels {
            let label = label.value.to_lowercase();
            let found = if label.starts_with("windows-") || label == "windows" {
                Self::Windows
            } else if label.starts_with("macos-")
                || label.starts_with("ubuntu-")
                || label == "macos"
                || label == "linux"
            {
                Self::Unix
            } else {
                continue;
            };
            if platform != Self::Any && platform != found {
                return Self::Any;
            }
            platform = found;
        }
        platform
    }
}

#[derive(Default)]
pub(super) struct ShellName {
    platform: Platform,
}

impl ShellName {
    fn check(&self, shell: Option<&Text>, out: &mut Reports) {
        let Some(shell) = shell else {
            return;
        };
        if shell.value.contains("{0}") || shell.contains_expression() {
            return;
        }
        let name = shell.value.to_lowercase();
        let available = self.platform.shells();
        if available.contains(&name.as_str()) {
            return;
        }
        let place = if Platform::Any.shells().contains(&name.as_str()) {
            self.platform.suffix()
        } else {
            ""
        };
        out.add(
            shell.pos,
            format!(
                "shell name {} is invalid{place}. available names are {}",
                quote(&shell.value),
                sorted_quotes(available)
            ),
        );
    }
}

impl<'a> Rule<'a> for ShellName {
    fn workflow_pre(&mut self, cx: &mut Context<'a>, out: &mut Reports) {
        let defaults = cx.workflow.defaults.as_ref();
        self.check(defaults.and_then(|d| d.shell.as_ref()), out);
    }

    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        let Some(runner) = &job.runs_on else {
            return;
        };
        self.platform = Platform::of(runner);
        let defaults = job.defaults.as_ref();
        self.check(defaults.and_then(|d| d.shell.as_ref()), out);
    }

    fn step(&mut self, _cx: &mut Context<'a>, step: &'a Step, out: &mut Reports) {
        if let Some(Exec::Run(run)) = &step.exec {
            self.check(run.shell.as_ref(), out);
        }
    }

    fn job_post(&mut self, _cx: &mut Context<'a>, _job: &'a Job, _out: &mut Reports) {
        self.platform = Platform::Any;
    }
}
