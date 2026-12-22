use super::{Context, Rule};
use crate::actions::ast::{Job, Permissions};
use crate::actions::go::{quote, quotes};
use crate::actions::report::Reports;

const ANY: &[&str] = &["read", "write", "none"];
const SCOPES: [(&str, &[&str]); 16] = [
    ("actions", ANY),
    ("artifact-metadata", ANY),
    ("attestations", ANY),
    ("checks", ANY),
    ("contents", ANY),
    ("deployments", ANY),
    ("discussions", ANY),
    ("id-token", &["write", "none"]),
    ("issues", ANY),
    ("models", &["read", "none"]),
    ("packages", ANY),
    ("pages", ANY),
    ("pull-requests", ANY),
    ("repository-projects", ANY),
    ("security-events", ANY),
    ("statuses", ANY),
];

pub(super) struct PermissionScopes;

fn check(permissions: Option<&Permissions>, out: &mut Reports) {
    let scopes = match permissions {
        None => return,
        Some(Permissions::All(all)) => {
            if !matches!(all.value.as_str(), "write-all" | "read-all") {
                out.add(
                    all.pos,
                    format!(
                        "{} is invalid for permission for all the scopes. available values are \"read-all\", \"write-all\" or {{}}",
                        quote(&all.value)
                    ),
                );
            }
            return;
        }
        Some(Permissions::Scopes(scopes)) => scopes,
    };
    for scope in scopes.values() {
        let (name, value) = (&scope.name, &scope.value);
        let Some((_, available)) = SCOPES.iter().find(|(known, _)| *known == name.value) else {
            out.add(
                name.pos,
                format!(
                    "unknown permission scope {}. all available permission scopes are {}",
                    quote(&name.value),
                    quotes(SCOPES.iter().map(|(known, _)| known))
                ),
            );
            continue;
        };
        if !available.contains(&value.value.as_str()) {
            out.add(
                value.pos,
                format!(
                    "{} is invalid as permission of scope {}. available values are {}",
                    quote(&value.value),
                    quote(&name.value),
                    quotes(*available)
                ),
            );
        }
    }
}

impl<'a> Rule<'a> for PermissionScopes {
    fn workflow_pre(&mut self, cx: &mut Context<'a>, out: &mut Reports) {
        check(cx.workflow.permissions.as_ref(), out);
    }

    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        check(job.permissions.as_ref(), out);
    }
}
