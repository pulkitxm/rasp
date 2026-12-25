use std::collections::HashMap;

use super::{Context, Rule};
use crate::actions::ast::{Job, Pos, Step, Text};
use crate::actions::go::quote;
use crate::actions::report::Reports;

#[derive(Default)]
pub(super) struct Id {
    seen: HashMap<String, Pos>,
}

fn is_valid(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn check(id: &Text, what: &str, out: &mut Reports) {
    if id.value.is_empty() || id.contains_expression() || is_valid(&id.value) {
        return;
    }
    out.add(
        id.pos,
        format!(
            "invalid {what} ID {}. {what} ID must start with a letter or _ and contain only alphanumeric characters, -, or _",
            quote(&id.value)
        ),
    );
}

impl<'a> Rule<'a> for Id {
    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        self.seen.clear();
        check(&job.id, "job", out);
        for need in &job.needs {
            check(need, "job", out);
        }
    }

    fn step(&mut self, _cx: &mut Context<'a>, step: &'a Step, out: &mut Reports) {
        let Some(id) = &step.id else {
            return;
        };
        check(id, "step", out);
        let key = id.value.to_lowercase();
        if let Some(previous) = self.seen.get(&key) {
            out.add(
                id.pos,
                format!(
                    "step ID {} duplicates. previously defined at {previous}. step ID must be unique within a job. note that step ID is case insensitive",
                    quote(&id.value)
                ),
            );
            return;
        }
        _ = self.seen.insert(key, id.pos);
    }
}
