use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::{Context, Rule};
use crate::actions::ast::{Exec, Job, Pos, Step, Text};
use crate::actions::budget::{Budget, REPORT};
use crate::actions::report::{Report, Reports};
use crate::actions::rules::shellcheck::replace_expressions;
use crate::shell::{PythonIssue, PythonScript};

#[derive(Debug, Default)]
pub(crate) struct PythonSteps {
    workflow: Option<bool>,
    job: Option<bool>,
    pub(crate) positions: Vec<Pos>,
    pub(crate) scripts: Vec<PythonScript>,
    seen: HashSet<Pos>,
    texts: HashMap<*const u8, PythonScript>,
}

fn is_python(shell: Option<&Text>) -> Option<bool> {
    let shell = &shell?.value;
    Some(**shell == *"python" || shell.starts_with("python "))
}

fn masked(source: &str) -> PythonScript {
    let mut masks: Vec<(&str, String)> = Vec::new();
    let text = replace_expressions(source, |expression| {
        if let Some((_, mask)) = masks.iter().find(|(known, _)| *known == expression) {
            return mask.clone();
        }
        let width = expression.len().saturating_sub(2);
        let mask = format!("_{:_>width$}_", masks.len());
        masks.push((expression, mask.clone()));
        mask
    });
    PythonScript {
        text: Arc::from(text),
        masks: masks.into_iter().map(|(_, mask)| mask).collect(),
    }
}

impl PythonSteps {
    pub(crate) fn reports(&self, issues: &[Vec<PythonIssue>], budget: &Budget) -> Vec<Report> {
        let steps = self.positions.iter().zip(issues);
        steps
            .flat_map(|(pos, issues)| issues.iter().map(move |issue| (pos, issue)))
            .take_while(|(_, issue)| budget.spend(REPORT + issue.message.len()))
            .map(|(pos, issue)| Report {
                line: pos.line,
                column: pos.col,
                message: format!(
                    "this Python script has a problem: {}:{}:{}: {}",
                    issue.code, issue.line, issue.column, issue.message
                ),
                rule: "pyflakes",
            })
            .collect()
    }
}

impl<'a> Rule<'a> for PythonSteps {
    fn workflow_pre(&mut self, cx: &mut Context<'a>, _out: &mut Reports) {
        let defaults = cx.workflow.defaults.as_ref();
        self.workflow = is_python(defaults.and_then(|d| d.shell.as_ref()));
    }

    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, _out: &mut Reports) {
        self.job = is_python(job.defaults.as_ref().and_then(|d| d.shell.as_ref()));
    }

    fn step(&mut self, _cx: &mut Context<'a>, step: &'a Step, _out: &mut Reports) {
        let Some(Exec::Run(run)) = &step.exec else {
            return;
        };
        let shell = is_python(run.shell.as_ref()).or(self.job).or(self.workflow);
        let Some(source) = run.run.as_ref().filter(|_| shell == Some(true)) else {
            return;
        };
        if !self.seen.insert(run.run_pos) {
            return;
        }
        let script = self
            .texts
            .entry(source.value.as_ptr())
            .or_insert_with(|| masked(&source.value));
        self.positions.push(run.run_pos);
        self.scripts.push(script.clone());
    }
}
