use super::{Context, Rule};
use crate::actions::ast::{Event, Filter, Job, Text};
use crate::actions::glob::{Fault, validate_path, validate_ref};
use crate::actions::report::Reports;

pub(super) struct Globs;

fn report(faults: Vec<Fault>, text: &Text, out: &mut Reports) {
    for fault in faults {
        let mut pos = text.pos;
        pos.col += usize::from(text.quoted) + fault.column.saturating_sub(1);
        out.add(
            pos,
            format!(
                "{}. note: filter pattern syntax is explained at https://docs.github.com/en/actions/using-workflows/workflow-syntax-for-github-actions#filter-pattern-cheat-sheet",
                fault.message
            ),
        );
    }
}

fn check(texts: &[Text], validate: fn(&str) -> Vec<Fault>, out: &mut Reports) {
    for text in texts.iter().filter(|text| !text.value.is_empty()) {
        report(validate(&text.value), text, out);
    }
}

fn values(filter: Option<&Filter>) -> &[Text] {
    filter.map_or(&[], |filter| &filter.values)
}

impl<'a> Rule<'a> for Globs {
    fn workflow_pre(&mut self, cx: &mut Context<'a>, out: &mut Reports) {
        for event in cx.workflow.events() {
            match event {
                Event::Webhook(event) => {
                    for filter in [
                        &event.branches,
                        &event.branches_ignore,
                        &event.tags,
                        &event.tags_ignore,
                    ] {
                        check(values(filter.as_ref()), validate_ref, out);
                    }
                    for filter in [&event.paths, &event.paths_ignore] {
                        check(values(filter.as_ref()), validate_path, out);
                    }
                }
                Event::ImageVersion(event) => check(&event.versions, validate_ref, out),
                _ => {}
            }
        }
    }

    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        let version = job.snapshot.as_ref().and_then(|s| s.version.as_ref());
        check(version.map_or(&[], std::slice::from_ref), validate_ref, out);
    }
}
