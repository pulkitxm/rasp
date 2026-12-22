use std::collections::HashSet;

use super::{Context, Rule};
use crate::actions::ast::{
    CallEvent, DispatchEvent, DispatchInput, Event, Filter, InputType, Text, WebhookEvent,
};
use crate::actions::cron::Schedule;
use crate::actions::go::{parse_float, quote, quotes, sorted_quotes};
use crate::actions::report::Reports;

const MAX_DISPATCH_INPUTS: usize = 25;

pub(super) struct Events;

fn is_timezone(name: &str) -> bool {
    include_str!("../data/timezones.txt")
        .lines()
        .any(|known| known == name)
}

fn activity_types(hook: &str) -> Option<Vec<&'static str>> {
    include_str!("../data/webhooks.tsv")
        .lines()
        .map(|line| line.split_once('\t').unwrap_or((line, "")))
        .find(|(name, _)| *name == hook)
        .map(|(_, types)| types.split('|').filter(|ty| !ty.is_empty()).collect())
}

fn check_cron(cron: &Text, out: &mut Reports) {
    match Schedule::parse(&cron.value, is_timezone) {
        Err(reason) => out.add(
            cron.pos,
            format!(
                "invalid CRON format {} in schedule event: {reason}",
                quote(&cron.value)
            ),
        ),
        Ok(schedule) => {
            let seconds = schedule.first_interval_seconds();
            if seconds < 5 * 60 {
                out.add(
                    cron.pos,
                    format!(
                        "scheduled job runs too frequently. it runs once per {seconds} seconds. the shortest interval is once every 5 minutes"
                    ),
                );
            }
        }
    }
}

fn check_timezone(zone: &Text, out: &mut Reports) {
    let name = zone.value.as_str();
    let generic = name.eq_ignore_ascii_case("utc") || name.eq_ignore_ascii_case("local");
    if generic || !is_timezone(name) {
        out.add(
            zone.pos,
            format!(
                "invalid timezone {} in schedule event. it must be a valid IANA timezone name",
                quote(name)
            ),
        );
    }
}

fn check_filters(
    hook: &str,
    filter: Option<&Filter>,
    ignore: Option<&Filter>,
    available: &[&str],
    out: &mut Reports,
) {
    let [filter, ignore] = [filter, ignore].map(|f| f.filter(|f| !f.values.is_empty()));
    if available.contains(&hook) {
        if let (Some(filter), Some(ignore)) = (filter, ignore) {
            out.add(
                filter.name.pos.max(ignore.name.pos),
                format!(
                    "both {} and {} filters cannot be used for the same event {}. note: use '!' to negate patterns",
                    quote(&filter.name.value),
                    quote(&ignore.name.value),
                    quote(hook)
                ),
            );
        }
        return;
    }
    let noun = if available.len() < 2 {
        "event"
    } else {
        "events"
    };
    for filter in [filter, ignore].into_iter().flatten() {
        out.add(
            filter.name.pos,
            format!(
                "{} filter is not available for {hook} event. it is only for {} {noun}",
                quote(&filter.name.value),
                available.join(", ")
            ),
        );
    }
}

fn check_types(event: &WebhookEvent, expected: &[&'static str], out: &mut Reports) {
    let hook = quote(&event.hook.value);
    if expected.is_empty() {
        if !event.types.is_empty() {
            out.add(
                event.hook.pos,
                format!("\"types\" cannot be specified for {hook} Webhook event"),
            );
        }
        return;
    }
    for ty in &event.types {
        if !expected.contains(&ty.value.as_str()) {
            out.add(
                ty.pos,
                format!(
                    "invalid activity type {} for {hook} Webhook event. available types are {}",
                    quote(&ty.value),
                    sorted_quotes(expected)
                ),
            );
        }
    }
}

fn check_webhook(event: &WebhookEvent, out: &mut Reports) {
    let (hook, pos) = (event.hook.value.as_str(), event.hook.pos);
    let Some(types) = activity_types(hook) else {
        out.add(
            pos,
            format!(
                "unknown Webhook event {}. see https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#webhook-events for list of all Webhook event names",
                quote(hook)
            ),
        );
        return;
    };
    check_types(event, &types, out);
    if hook == "workflow_run" {
        if event.workflows.is_empty() {
            out.add(pos, "no workflow is configured for \"workflow_run\" event");
        }
    } else if !event.workflows.is_empty() {
        out.add(
            pos,
            format!(
                "\"workflows\" cannot be configured for {} event. it is only for workflow_run event",
                quote(hook)
            ),
        );
    }
    check_filters(
        hook,
        event.paths.as_ref(),
        event.paths_ignore.as_ref(),
        &["push", "pull_request", "pull_request_target"],
        out,
    );
    check_filters(
        hook,
        event.branches.as_ref(),
        event.branches_ignore.as_ref(),
        &[
            "merge_group",
            "push",
            "pull_request",
            "pull_request_target",
            "workflow_run",
        ],
        out,
    );
    check_filters(
        hook,
        event.tags.as_ref(),
        event.tags_ignore.as_ref(),
        &["push"],
        out,
    );
}

fn is_boolean(text: &str) -> bool {
    matches!(text.to_lowercase().as_str(), "true" | "false")
}

fn check_call(event: &CallEvent, out: &mut Reports) {
    for input in event.inputs.values() {
        let Some(default) = &input.default else {
            continue;
        };
        let (name, value) = (quote(&input.name.value), quote(&default.value));
        if !default.contains_expression() {
            match input.kind {
                InputType::Number => {
                    if let Err(fault) = parse_float(&default.value) {
                        out.add(
                            default.pos,
                            format!(
                                "input of workflow_call event {name} is typed as number but its default value {value} cannot be parsed as a float number: {}",
                                fault.describe("ParseFloat", &default.value)
                            ),
                        );
                    }
                }
                InputType::Boolean if !is_boolean(&default.value) => out.add(
                    default.pos,
                    format!(
                        "input of workflow_call event {name} is typed as boolean. its default value must be true or false but got {value}"
                    ),
                ),
                _ => {}
            }
        }
        if input.required {
            out.add(
                default.pos,
                format!(
                    "input {name} of workflow_call event has the default value {value}, but it is also required. if an input is marked as required, its default value will never be used"
                ),
            );
        }
    }
}

fn check_choice(id: &str, input: &DispatchInput, out: &mut Reports) {
    let name = quote(id);
    if input.options.is_empty() {
        out.add(
            input.name.pos,
            format!("input type of {name} is \"choice\" but \"options\" is not set"),
        );
        return;
    }
    let mut seen = HashSet::new();
    for option in &input.options {
        if !seen.insert(option.value.as_str()) {
            out.add(
                option.pos,
                format!(
                    "option {} is duplicated in options of {name} input",
                    quote(&option.value)
                ),
            );
        }
    }
    if let Some(default) = &input.default
        && !seen.contains(default.value.as_str())
    {
        let options = quotes(input.options.iter().map(|option| &option.value));
        out.add(
            default.pos,
            format!(
                "default value {} of {name} input is not included in its options {}",
                quote(&default.value),
                quote(&options)
            ),
        );
    }
}

fn check_dispatch(event: &DispatchEvent, out: &mut Reports) {
    for (id, input) in &event.inputs {
        if input.kind == InputType::Choice {
            check_choice(id, input, out);
            continue;
        }
        let name = quote(id);
        if !input.options.is_empty() {
            out.add(
                input.name.pos,
                format!(
                    "\"options\" can not be set to {name} input because its input type is not \"choice\""
                ),
            );
        }
        let Some(default) = &input.default else {
            continue;
        };
        let value = quote(&default.value);
        match input.kind {
            InputType::Number => {
                if let Err(fault) = parse_float(&default.value) {
                    out.add(
                        default.pos,
                        format!(
                            "type of {} input is \"number\" but its default value {value} cannot be parsed as a float number: {}",
                            quote(&input.name.value),
                            fault.describe("ParseFloat", &default.value)
                        ),
                    );
                }
            }
            InputType::Boolean if !is_boolean(&default.value) => out.add(
                default.pos,
                format!(
                    "type of {name} input is \"boolean\". its default value {value} must be \"true\" or \"false\""
                ),
            ),
            _ => {}
        }
    }
    let count = event.inputs.len();
    if count > MAX_DISPATCH_INPUTS {
        out.add(
            event.pos,
            format!(
                "maximum number of inputs for \"workflow_dispatch\" event is {MAX_DISPATCH_INPUTS} but {count} inputs are provided. see https://docs.github.com/en/actions/using-workflows/events-that-trigger-workflows#providing-inputs"
            ),
        );
    }
}

impl<'a> Rule<'a> for Events {
    fn workflow_pre(&mut self, cx: &mut Context<'a>, out: &mut Reports) {
        for event in cx.workflow.events() {
            match event {
                Event::Schedule(entries) => {
                    for entry in entries {
                        check_cron(&entry.cron, out);
                        if let Some(zone) = &entry.timezone {
                            check_timezone(zone, out);
                        }
                    }
                }
                Event::Dispatch(event) => check_dispatch(event, out),
                Event::Call(event) => check_call(event, out),
                Event::Webhook(event) => check_webhook(event, out),
                Event::RepositoryDispatch(_) | Event::ImageVersion(_) => {}
            }
        }
    }
}
