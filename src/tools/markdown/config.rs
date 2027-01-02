use schemars::JsonSchema;
use serde::Deserialize;

use super::check::Choice;
use super::rules::{IDS, REPORT_WHAT_FMT_WRITES, RULES, Rules, Set};
use crate::config::{Config, globs};
use crate::diagnostic::Severity;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct MarkdownLint {
    #[serde(default, deserialize_with = "globs")]
    pub(crate) exclude: Vec<String>,
    #[serde(default)]
    default: Option<Severity>,
    #[serde(default)]
    rules: Rules,
}

pub(crate) fn has_option(rule: &str, option: &str, value: &toml::Value) -> bool {
    let options = toml::Table::from_iter([(option.to_owned(), value.clone())]);
    let rules = toml::Table::from_iter([(rule.to_owned(), toml::Value::Table(options))]);
    rules.try_into::<Rules>().is_ok()
}

pub(crate) struct Chosen {
    pub(super) choice: Choice,
    levels: Vec<Severity>,
}

impl Chosen {
    pub(crate) fn new(config: &Config) -> Self {
        let settings = &config.lint.markdown;
        let default = settings.default.unwrap_or(Severity::Off);
        let mut choice = Choice {
            on: Set::default(),
            named: Set::default(),
            rules: settings.rules.clone(),
        };
        let mut levels = Vec::with_capacity(IDS.len());
        let rules = IDS.iter().zip(RULES).zip(settings.rules.levels());
        for (at, ((id, rule), set)) in rules.enumerate() {
            let switched = super::super::switched(config, id);
            let unnamed = if REPORT_WHAT_FMT_WRITES.contains(&rule.id) {
                Severity::Off
            } else {
                default
            };
            let level = set.unwrap_or(unnamed);
            let is_on = switched.unwrap_or(level != Severity::Off);
            choice.named.set(at, switched.is_some() || set.is_some());
            choice.on.set(at, is_on);
            levels.push(level);
        }
        Self { choice, levels }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.choice.on == Set::default()
    }

    pub(super) fn level(&self, rule: usize) -> Severity {
        let level = self.levels.get(rule).copied();
        let is_on = || self.choice.on.has(rule);
        level
            .filter(|level| *level != Severity::Off || is_on())
            .unwrap_or(Severity::Error)
    }

    pub(crate) fn identity(&self) -> String {
        format!("{:?} {:?}", self.choice, self.levels)
    }
}

#[cfg(test)]
mod tests {
    use super::Chosen;

    #[test]
    fn a_rule_that_is_switched_off_reads_no_file() {
        for (config, is_empty) in [
            ("", true),
            ("[rules]\n\"markdown/MD018\" = \"off\"\n", true),
            ("[rules]\n\"markdown/MD018\" = \"warn\"\n", false),
            (
                "[[overrides]]\nfiles = [\"a.md\"]\nrules = { \"markdown/MD018\" = \"off\" }\n",
                true,
            ),
            (
                "[rules]\n\"markdown/MD018\" = \"off\"\n\n[[overrides]]\nfiles = [\"a.md\"]\nrules = { \"markdown/MD018\" = \"error\" }\n",
                false,
            ),
        ] {
            let chosen = Chosen::new(&toml::from_str(config).unwrap());
            assert_eq!(chosen.is_empty(), is_empty, "{config}");
        }
    }
}
