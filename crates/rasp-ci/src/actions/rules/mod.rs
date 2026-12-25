use std::path::Path;

use super::ast::{Job, Step, Workflow};
use super::budget::Budget;
use super::metadata::{Actions, Input, Workflows};
use super::project::{Config, Project};
use super::report::{Report, Reports};

mod action;
mod branding;
mod credentials;
mod deprecated_commands;
mod env_var;
mod events;
mod expression;
mod glob;
mod id;
mod if_cond;
mod job_needs;
mod matrix;
mod permissions;
pub(crate) mod python_steps;
mod runner_label;
mod shell_name;
pub(crate) mod shellcheck;
mod workflow_call;

pub(crate) struct Context<'a> {
    pub(crate) workflow: &'a Workflow,
    pub(crate) path: &'a Path,
    pub(crate) config: Option<&'a Config>,
    pub(crate) budget: &'a Budget,
    pub(crate) actions: Actions<'a>,
    pub(crate) workflows: Workflows<'a>,
}

#[derive(Debug, Default)]
pub(crate) struct Scripts {
    pub(crate) shell: shellcheck::Shellcheck,
    pub(crate) python: python_steps::PythonSteps,
}

pub(crate) struct Outcome {
    pub(crate) reports: Vec<Report>,
    pub(crate) inputs: Vec<Input>,
}

pub(crate) trait Rule<'a> {
    fn workflow_pre(&mut self, _cx: &mut Context<'a>, _out: &mut Reports) {}
    fn job_pre(&mut self, _cx: &mut Context<'a>, _job: &'a Job, _out: &mut Reports) {}
    fn step(&mut self, _cx: &mut Context<'a>, _step: &'a Step, _out: &mut Reports) {}
    fn job_post(&mut self, _cx: &mut Context<'a>, _job: &'a Job, _out: &mut Reports) {}
    fn workflow_post(&mut self, _cx: &mut Context<'a>, _out: &mut Reports) {}
}

pub(crate) fn run<'a>(
    workflow: &'a Workflow,
    path: &'a Path,
    project: Option<&'a Project>,
    scripts: &mut Scripts,
    budget: &'a Budget,
) -> Outcome {
    let root = project.map(Project::root);
    let mut cx = Context {
        workflow,
        path,
        config: project.and_then(|project| project.config.as_ref()),
        budget,
        actions: Actions::new(root),
        workflows: Workflows::new(root),
    };
    let cx = &mut cx;
    let mut matrix = matrix::Matrices::default();
    let mut credentials = credentials::Credentials;
    let mut shell_name = shell_name::ShellName::default();
    let mut runner_label = runner_label::RunnerLabel::default();
    let mut events = events::Events;
    let mut job_needs = job_needs::JobNeeds::default();
    let mut action = action::Action;
    let mut env_var = env_var::EnvVar;
    let mut id = id::Id::default();
    let mut glob = glob::Globs;
    let mut permissions = permissions::PermissionScopes;
    let mut workflow_call = workflow_call::WorkflowCalls;
    let mut expression = expression::Expressions::default();
    let mut deprecated_commands = deprecated_commands::DeprecatedCommands;
    let mut if_cond = if_cond::IfCond;
    let mut rules: Vec<(&mut dyn Rule<'a>, Reports)> = vec![
        (&mut matrix, Reports::new("matrix", budget)),
        (&mut credentials, Reports::new("credentials", budget)),
        (&mut shell_name, Reports::new("shell-name", budget)),
        (&mut runner_label, Reports::new("runner-label", budget)),
        (&mut events, Reports::new("events", budget)),
        (&mut job_needs, Reports::new("job-needs", budget)),
        (&mut action, Reports::new("action", budget)),
        (&mut env_var, Reports::new("env-var", budget)),
        (&mut id, Reports::new("id", budget)),
        (&mut glob, Reports::new("glob", budget)),
        (&mut permissions, Reports::new("permissions", budget)),
        (&mut workflow_call, Reports::new("workflow-call", budget)),
        (&mut expression, Reports::new("expression", budget)),
        (
            &mut deprecated_commands,
            Reports::new("deprecated-commands", budget),
        ),
        (&mut if_cond, Reports::new("if-cond", budget)),
        (&mut scripts.shell, Reports::new("shellcheck", budget)),
        (&mut scripts.python, Reports::new("pyflakes", budget)),
    ];
    for (rule, out) in &mut rules {
        rule.workflow_pre(cx, out);
    }
    let jobs = workflow.jobs.iter().flat_map(|jobs| jobs.values());
    for job in jobs.take_while(|_| !budget.is_spent()) {
        for (rule, out) in &mut rules {
            rule.job_pre(cx, job, out);
        }
        let steps = job.steps.iter().flatten();
        for step in steps.take_while(|_| !budget.is_spent()) {
            for (rule, out) in &mut rules {
                rule.step(cx, step, out);
            }
        }
        for (rule, out) in &mut rules {
            rule.job_post(cx, job, out);
        }
    }
    for (rule, out) in &mut rules {
        rule.workflow_post(cx, out);
    }
    let reports = rules.into_iter().flat_map(|(_, out)| out.items).collect();
    let mut inputs = std::mem::take(&mut cx.actions.inputs);
    inputs.append(&mut cx.workflows.inputs);
    Outcome { reports, inputs }
}
