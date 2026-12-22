use super::{Context, Rule};
use crate::actions::ast::{Event, Job, Pos, WorkflowCall};
use crate::actions::go::{quote, sorted_quotes};
use crate::actions::report::Reports;

pub(super) struct WorkflowCalls;

fn is_local(uses: &str) -> bool {
    uses.strip_prefix("./")
        .is_some_and(|path| !path.is_empty() && path.find('@').is_none_or(|at| at == 0))
}

fn is_remote(uses: &str) -> bool {
    let mut parts = uses.splitn(3, '/');
    let (Some(owner), Some(repository), Some(path)) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    !uses.starts_with('.')
        && !owner.is_empty()
        && !repository.is_empty()
        && path
            .split_once('@')
            .is_some_and(|(path, reference)| !path.is_empty() && !reference.is_empty())
}

fn defined(what: &str, names: &[&String]) -> String {
    match names {
        [] => format!("no {what} is defined"),
        [name] => format!("defined {what} is {}", quote(name)),
        _ => format!("defined {what}s are {}", sorted_quotes(names)),
    }
}

fn check_local(cx: &mut Context<'_>, call: &WorkflowCall, uses: &str, pos: Pos, out: &mut Reports) {
    let workflow = match cx.workflows.find(uses) {
        Ok(Some(workflow)) => workflow,
        Ok(None) => return,
        Err(message) => return out.add(pos, message),
    };
    let uses = quote(uses);
    for (id, input) in &workflow.inputs {
        if input.required && !call.inputs.contains_key(id) {
            out.add(
                pos,
                format!(
                    "input {} is required by {uses} reusable workflow",
                    quote(&input.name)
                ),
            );
        }
    }
    let names: Vec<&String> = workflow.inputs.values().map(|input| &input.name).collect();
    for (id, input) in &call.inputs {
        if !workflow.inputs.contains_key(id) {
            out.add(
                input.name.pos,
                format!(
                    "input {} is not defined in {uses} reusable workflow. {}",
                    quote(&input.name.value),
                    defined("input", &names)
                ),
            );
        }
    }
    if call.inherit_secrets {
        return;
    }
    for (id, secret) in &workflow.secrets {
        if secret.required && !call.secrets.contains_key(id) {
            out.add(
                pos,
                format!(
                    "secret {} is required by {uses} reusable workflow",
                    quote(&secret.name)
                ),
            );
        }
    }
    let names: Vec<&String> = workflow
        .secrets
        .values()
        .map(|secret| &secret.name)
        .collect();
    for (id, secret) in &call.secrets {
        if !workflow.secrets.contains_key(id) {
            out.add(
                secret.name.pos,
                format!(
                    "secret {} is not defined in {uses} reusable workflow. {}",
                    quote(&secret.name.value),
                    defined("secret", &names)
                ),
            );
        }
    }
}

impl<'a> Rule<'a> for WorkflowCalls {
    fn workflow_pre(&mut self, cx: &mut Context<'a>, _out: &mut Reports) {
        let event = cx.workflow.events().iter().find_map(|event| match event {
            Event::Call(event) => Some(event),
            _ => None,
        });
        if let Some(event) = event {
            cx.workflows.define(cx.path, event);
        }
    }

    fn job_pre(&mut self, cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        let Some(call) = &job.call else {
            return;
        };
        let Some(uses) = call
            .uses
            .as_ref()
            .filter(|uses| !uses.value.is_empty() && !uses.contains_expression())
        else {
            return;
        };
        if is_local(&uses.value) {
            return check_local(cx, call, &uses.value, uses.pos, out);
        }
        if is_remote(&uses.value) {
            return;
        }
        if uses.value.starts_with("./") {
            cx.workflows.forget(&uses.value);
        }
        out.add(
            uses.pos,
            format!(
                "reusable workflow call {} at \"uses\" is not following the format \"owner/repo/path/to/workflow.yml@ref\" nor \"./path/to/workflow.yml\". see https://docs.github.com/en/actions/learn-github-actions/reusing-workflows for more details",
                quote(&uses.value)
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert!(is_local("./.github/workflows/a.yml"));
        assert!(!is_local("./.github/workflows/a.yml@main"));
        assert!(is_remote("owner/repo/.github/workflows/a.yml@v1"));
        assert!(!is_remote("owner/repo@v1"));
        assert!(!is_remote("owner/repo/a.yml@"));
    }
}
