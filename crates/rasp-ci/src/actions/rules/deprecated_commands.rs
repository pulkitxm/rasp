use std::sync::LazyLock;

use regex::Regex;

use super::{Context, Rule};
use crate::actions::ast::{Exec, Step};
use crate::actions::go::quote;
use crate::actions::report::Reports;

static COMMAND: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"::(save-state|set-output|set-env)[\t\n\x0c\r ]+name=[a-zA-Z][a-zA-Z_-]*::[^\t\n\x0c\r ]+|::(add-path)::[^\t\n\x0c\r ]+",
    )
    .ok()
});

const NAMES: [&str; 4] = ["::save-state", "::set-output", "::set-env", "::add-path"];

pub(super) struct DeprecatedCommands;

impl<'a> Rule<'a> for DeprecatedCommands {
    fn step(&mut self, _cx: &mut Context<'a>, step: &'a Step, out: &mut Reports) {
        let Some(Exec::Run(run)) = &step.exec else {
            return;
        };
        let holds_one = |text: &str| NAMES.iter().any(|name| text.contains(name));
        let Some(script) = run.run.as_ref().filter(|run| holds_one(&run.value)) else {
            return;
        };
        let Some(pattern) = COMMAND.as_ref() else {
            return;
        };
        let commands = pattern
            .captures_iter(&script.value)
            .filter_map(|found| found.get(1).or_else(|| found.get(2)))
            .map(|command| command.as_str());
        for command in commands {
            let replacement = match command {
                "set-output" => "echo \"{name}={value}\" >> $GITHUB_OUTPUT",
                "save-state" => "echo \"{name}={value}\" >> $GITHUB_STATE",
                "set-env" => "echo \"{name}={value}\" >> $GITHUB_ENV",
                _ => "echo \"{path}\" >> $GITHUB_PATH",
            };
            out.add(
                script.pos,
                format!(
                    "workflow command {} was deprecated. use `{replacement}` instead: https://docs.github.com/en/actions/using-workflows/workflow-commands-for-github-actions",
                    quote(command)
                ),
            );
        }
    }
}
