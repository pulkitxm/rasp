use std::borrow::Cow;

use serde_json::{Map, Value};

use super::page::{Page, split_front, with_plain_lines, without_comment_text};
use super::remarks::{Switches, configured};
use super::rules::{Out, Problem, REPORT_WHAT_FMT_WRITES, RULES, Rules, Set};

#[derive(Debug, Clone, Default)]
pub(super) struct Choice {
    pub(super) on: Set,
    pub(super) named: Set,
    pub(super) rules: Rules,
}

impl Choice {
    pub(super) fn change(&mut self, settings: Map<String, Value>) {
        for (key, value) in &settings {
            if key.eq_ignore_ascii_case("default") {
                for rule in (0..RULES.len()).filter(|rule| !self.named.has(*rule)) {
                    self.on.set(rule, is_truthy(value));
                }
            }
        }
        for (key, value) in settings {
            for (at, rule) in RULES.iter().enumerate() {
                if rule.is_meant_by(&key) {
                    self.on.set(at, is_on(&value));
                    self.named.set(at, true);
                    self.rules.read(rule.id, options(&value));
                }
            }
        }
    }
}

const fn is_truthy(value: &Value) -> bool {
    !matches!(value, Value::Null | Value::Bool(false))
}

fn is_on(value: &Value) -> bool {
    is_truthy(value) && value.get("enabled").is_none_or(is_truthy)
}

fn options(value: &Value) -> Value {
    let mut options = value.as_object().cloned().unwrap_or_default();
    options.retain(|key, _| key != "enabled" && key != "severity");
    Value::Object(options)
}

fn left_unnamed(of_project: &Choice, choice: &Choice) -> Set {
    let mut unnamed = Set::default();
    for (at, rule) in RULES.iter().enumerate() {
        let is_chosen = of_project.on.has(at) || choice.named.has(at);
        let can_report_fmt = REPORT_WHAT_FMT_WRITES.contains(&rule.id);
        unnamed.set(at, can_report_fmt && !is_chosen);
    }
    unnamed
}

pub(super) fn check(source: &str, choice: &Choice) -> Vec<Problem> {
    let source = with_plain_lines(source.strip_prefix('\u{feff}').unwrap_or(source));
    let settings = configured(&source);
    let of_project = choice;
    let mut choice = Cow::Borrowed(of_project);
    if !settings.is_empty() {
        choice.to_mut().change(settings);
    }
    let unnamed = left_unnamed(of_project, &choice);
    let switches = Switches::new(&source, choice.on.without(unnamed), unnamed);
    let on = switches.ever_on();
    if on == Set::default() {
        return Vec::new();
    }
    let (front, text) = split_front(&source);
    let readable = without_comment_text(text);
    let page = Page::new(front, text, &readable);
    let mut out = Out::new(&page, &switches);
    choice.rules.run(&page, on, &mut out);
    out.into_problems()
}
