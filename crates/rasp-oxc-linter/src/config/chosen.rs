use std::{
    path::Path,
    sync::{Arc, OnceLock},
};

use rustc_hash::FxHashMap;

use super::{Config, LintConfig, LintPlugins, ResolvedLinterState, RuleConfig};
use crate::{AllowWarnDeny, rules::RuleEnum};

pub type Chosen = Arc<[(RuleEnum, AllowWarnDeny)]>;

#[derive(Debug, Clone, Copy)]
pub struct ChosenRules {
    pub of_file: fn(&Path) -> Option<Chosen>,
    pub everywhere: fn() -> Option<Chosen>,
    pub turned_on: fn(&mut dyn Iterator<Item = &Path>) -> Option<Chosen>,
}

#[derive(Debug, Default)]
pub struct TurnedOn(Vec<RuleEnum>);

impl TurnedOn {
    pub fn typed(&self) -> Vec<String> {
        let typed = self.0.iter().filter(|rule| rule.is_tsgolint_rule());
        typed.map(|rule| format!("{}/{}", rule.plugin_name(), rule.name())).collect()
    }

    pub fn needs_modules(&self) -> bool {
        self.0.iter().any(|rule| rule.plugin_name() == "import")
    }
}

static CHOSEN: OnceLock<ChosenRules> = OnceLock::new();

pub fn choose_rules_with(chosen: ChosenRules) {
    _ = CHOSEN.set(chosen);
}

pub(super) fn everywhere() -> Option<Chosen> {
    (CHOSEN.get()?.everywhere)()
}

pub fn chosen_rules_in<'f>(files: impl Iterator<Item = &'f Path>) -> TurnedOn {
    let mut files = files;
    let chosen = CHOSEN.get().and_then(|chosen| (chosen.turned_on)(&mut files));
    let on = chosen.iter().flat_map(|rules| rules.iter());
    TurnedOn(on.filter(|(_, level)| level.is_warn_deny()).map(|(rule, _)| rule.clone()).collect())
}

pub(super) fn with_levels(
    rules: &[(RuleEnum, RuleConfig)],
    known: &[(RuleEnum, RuleConfig)],
    chosen: &Chosen,
) -> Vec<(RuleEnum, RuleConfig)> {
    let levels: FxHashMap<&RuleEnum, AllowWarnDeny> =
        chosen.iter().map(|(rule, level)| (rule, *level)).collect();
    let mut all: Vec<_> =
        rules.iter().filter(|(rule, _)| !levels.contains_key(rule)).cloned().collect();
    for (rule, level) in chosen.iter().filter(|(_, level)| level.is_warn_deny()) {
        let set = [rules, known]
            .iter()
            .find_map(|rules| rules.iter().find(|(other, _)| other == rule).cloned());
        let (rule, config) = set.unwrap_or_else(|| (rule.clone(), RuleConfig::new(*level)));
        all.push((rule, RuleConfig { severity: *level, ..config }));
    }
    all
}

pub(super) fn as_written(
    rules: &[(RuleEnum, RuleConfig)],
    chosen: &Chosen,
) -> Vec<(RuleEnum, RuleConfig)> {
    let mut all = rules.to_vec();
    for (rule, level) in chosen.iter() {
        match all.iter_mut().find(|(other, _)| other == rule) {
            Some((_, config)) => config.severity = *level,
            None => all.push((rule.clone(), RuleConfig::new(*level))),
        }
    }
    all
}

pub(super) fn with_plugins(
    config: &Arc<LintConfig>,
    rules: &[(RuleEnum, RuleConfig)],
) -> Arc<LintConfig> {
    let plugins = rules
        .iter()
        .filter_map(|(rule, _)| LintPlugins::try_from(rule.plugin_name()).ok())
        .fold(config.plugins, |all, plugin| all | plugin);
    if plugins == config.plugins {
        return Arc::clone(config);
    }
    let mut with_plugins = (**config).clone();
    with_plugins.plugins = plugins;
    Arc::new(with_plugins)
}

pub(super) fn applied(
    config: &Config,
    mut state: ResolvedLinterState,
    path: &Path,
) -> ResolvedLinterState {
    let Some(chosen) = CHOSEN.get().and_then(|chosen| (chosen.of_file)(path)) else {
        return state;
    };
    let rules = with_levels(&state.rules, &config.base_rules, &chosen);
    state.config = with_plugins(&state.config, &rules);
    state.rules = Arc::from(rules);
    state
}
