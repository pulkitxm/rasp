use super::{Context, Rule};
use crate::actions::ast::{Container, Job, Services};
use crate::actions::go::quote;
use crate::actions::report::Reports;

pub(super) struct Credentials;

fn check(place: &str, container: &Container, out: &mut Reports) {
    let password = container
        .credentials
        .as_ref()
        .and_then(|credentials| credentials.password.as_ref());
    if let Some(password) = password.filter(|p| !p.is_expression_assigned()) {
        out.add(
            password.pos,
            format!(
                "\"password\" section in {place} should be specified via secrets. do not put password value directly"
            ),
        );
    }
}

impl<'a> Rule<'a> for Credentials {
    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        if let Some(container) = &job.container {
            check("\"container\" section", container, out);
        }
        if let Some(Services::Items(services)) = &job.services {
            for service in services.values() {
                let place = format!("{} service", quote(&service.name.value));
                check(&place, &service.container, out);
            }
        }
    }
}
