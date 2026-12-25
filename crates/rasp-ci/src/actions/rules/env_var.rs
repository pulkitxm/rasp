use super::{Context, Rule};
use crate::actions::ast::{Env, Job, Services, Step};
use crate::actions::go::quote;
use crate::actions::report::Reports;

pub(super) struct EnvVar;

fn check(env: Option<&Env>, out: &mut Reports) {
    let Some(Env::Vars(variables)) = env else {
        return;
    };
    for variable in variables.values() {
        let name = &variable.name;
        if !name.contains_expression() && name.value.contains(['&', '=', ' ', '\t']) {
            out.add(
                name.pos,
                format!(
                    "environment variable name {} is invalid. '&', '=' and spaces should not be contained",
                    quote(&name.value)
                ),
            );
        }
    }
}

impl<'a> Rule<'a> for EnvVar {
    fn workflow_pre(&mut self, cx: &mut Context<'a>, out: &mut Reports) {
        check(cx.workflow.env.as_ref(), out);
    }

    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        check(job.env.as_ref(), out);
        check(job.container.as_ref().and_then(|c| c.env.as_ref()), out);
        if let Some(Services::Items(services)) = &job.services {
            for service in services.values() {
                check(service.container.env.as_ref(), out);
            }
        }
    }

    fn step(&mut self, _cx: &mut Context<'a>, step: &'a Step, out: &mut Reports) {
        check(step.env.as_ref(), out);
    }
}
