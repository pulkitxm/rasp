use std::{
    path::Path,
    sync::{Arc, OnceLock},
};

use rustc_hash::FxHashMap;

use super::{Config, LintPlugins, ResolvedLinterState, RuleConfig};
use crate::{AllowWarnDeny, rules::RuleEnum};

pub type Chosen = Arc<[(RuleEnum, AllowWarnDeny)]>;

#[derive(Debug, Clone, Copy)]
pub struct ChosenRules {
    pub of_file: fn(&Path) -> Option<Chosen>,
    pub everywhere: fn() -> Option<Chosen>,
    pub in_places: fn() -> Option<Chosen>,
}

static CHOSEN: OnceLock<ChosenRules> = OnceLock::new();

pub fn choose_rules_with(chosen: ChosenRules) {
    _ = CHOSEN.set(chosen);
}

pub(super) fn everywhere() -> Option<Chosen> {
    (CHOSEN.get()?.everywhere)()
}

fn turned_on() -> Vec<RuleEnum> {
    let Some(chosen) = CHOSEN.get() else {
        return Vec::new();
    };
    [(chosen.everywhere)(), (chosen.in_places)()]
        .iter()
        .flatten()
        .flat_map(|rules| rules.iter())
        .filter(|(_, level)| level.is_warn_deny())
        .map(|(rule, _)| rule.clone())
        .collect()
}

pub(super) fn typed() -> Vec<String> {
    turned_on()
        .iter()
        .filter(|rule| rule.is_tsgolint_rule())
        .map(|rule| format!("{}/{}", rule.plugin_name(), rule.name()))
        .collect()
}

pub fn chosen_rules_need_modules() -> bool {
    turned_on()
        .iter()
        .any(|rule| rule.plugin_name() == "import")
}

pub(super) fn with_levels(
    rules: &[(RuleEnum, RuleConfig)],
    known: &[(RuleEnum, RuleConfig)],
    chosen: &Chosen,
) -> Vec<(RuleEnum, RuleConfig)> {
    let levels: FxHashMap<&RuleEnum, AllowWarnDeny> =
        chosen.iter().map(|(rule, level)| (rule, *level)).collect();
    let mut all: Vec<_> = rules
        .iter()
        .filter(|(rule, _)| !levels.contains_key(rule))
        .cloned()
        .collect();
    for (rule, level) in chosen.iter().filter(|(_, level)| level.is_warn_deny()) {
        let set = [rules, known]
            .iter()
            .find_map(|rules| rules.iter().find(|(other, _)| other == rule).cloned());
        let (rule, config) = set.unwrap_or_else(|| (rule.clone(), RuleConfig::new(*level)));
        all.push((
            rule,
            RuleConfig {
                severity: *level,
                ..config
            },
        ));
    }
    all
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
    let plugins = rules
        .iter()
        .filter_map(|(rule, _)| LintPlugins::try_from(rule.plugin_name()).ok())
        .fold(state.config.plugins, |all, plugin| all | plugin);
    if plugins != state.config.plugins {
        let mut with_plugins = (*state.config).clone();
        with_plugins.plugins = plugins;
        state.config = Arc::new(with_plugins);
    }
    state.rules = Arc::from(rules);
    state
}
