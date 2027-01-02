use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use serde_json::{Map, Value, json};

use super::{DEFAULT_PLUGINS, JavascriptLint, rule};
use crate::biome_rules::{PACKAGES, RULES, Rule, like_biome};
use crate::config::RuleSetting;
use crate::diagnostic::Severity;
use crate::oxlint;

const SAME_MISTAKE: [(&str, &str); 13] = [
    ("no-cond-assign", "biome/no-assign-in-expressions"),
    (
        "no-unsafe-optional-chaining",
        "biome/no-unsafe-optional-chaining",
    ),
    (
        "no-new-native-nonconstructor",
        "biome/no-invalid-builtin-instantiation",
    ),
    (
        "typescript/no-extraneous-class",
        "unicorn/no-static-only-class",
    ),
    (
        "typescript/no-wrapper-object-types",
        "biome/no-banned-types",
    ),
    ("react/exhaustive-deps", "biome/use-exhaustive-dependencies"),
    ("react/jsx-key", "biome/use-jsx-key-in-iterable"),
    (
        "react/no-render-return-value",
        "biome/no-render-return-value",
    ),
    ("jsx-a11y/anchor-has-content", "biome/use-anchor-content"),
    ("jsx-a11y/heading-has-content", "biome/use-heading-content"),
    (
        "jsx-a11y/interactive-supports-focus",
        "biome/use-focusable-interactive",
    ),
    ("jsx-a11y/no-redundant-roles", "biome/no-redundant-roles"),
    (
        "jsx-a11y/prefer-tag-over-role",
        "biome/use-semantic-elements",
    ),
];

const TESTS: [&str; 6] = [
    "**/*.{test,spec,cy,e2e}.*",
    "**/*-{test,spec}.*",
    "**/__tests__/**",
    "**/test/**",
    "**/tests/**",
    "**/e2e/**",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Scope {
    packages: Vec<&'static str>,
    in_tests: bool,
}

fn scope(rule: &Rule, name: &str) -> Option<Scope> {
    if rule.domains.is_empty() {
        return Some(Scope::default());
    }
    let has_twin = |prefix: &str| rule.equal.iter().any(|name| name.starts_with(prefix));
    let (is_of_vitest, is_of_jest) = (name.starts_with("vitest/"), name.starts_with("jest/"));
    let packages: Vec<&str> = PACKAGES
        .iter()
        .filter(|(domain, _)| rule.domains.contains(domain))
        .flat_map(|(_, packages)| packages.iter().copied())
        .filter(|package| {
            let is_vitest = *package == "vitest";
            !(is_of_vitest && !is_vitest || is_of_jest && is_vitest && has_twin("vitest/"))
        })
        .collect();
    (!packages.is_empty()).then(|| Scope {
        packages,
        in_tests: rule.domains.contains(&"test"),
    })
}

fn canonical(name: &str) -> String {
    oxlint::rule(name).map_or_else(|| name.to_owned(), |(name, _)| name)
}

fn plugin_of(name: &str) -> Option<&str> {
    name.split_once('/').map(|(plugin, _)| plugin)
}

fn names_in(config: &Value) -> Option<impl Iterator<Item = &String>> {
    config.get("rules")?.as_object().map(Map::keys)
}

struct Named(BTreeSet<String>);

impl Named {
    fn holds(&self, name: &str) -> bool {
        self.0.contains(&canonical(name))
    }

    fn of(own: &JavascriptLint, extended: &[Value]) -> Self {
        let elsewhere = extended.iter().filter_map(|config| names_in(config));
        let names = own.rules.keys().chain(elsewhere.flatten());
        Self(names.map(|name| canonical(name)).collect())
    }

    fn leaves_to_another(&self, name: &str) -> bool {
        self.holds(name)
            || SAME_MISTAKE.iter().any(|(other, kept)| {
                *other == name || *kept == name && self.holds(other) && !self.holds(kept)
            })
    }
}

type LevelsInBiome = BTreeMap<&'static str, &'static str>;

fn on_by_default(own: &Named) -> BTreeMap<Scope, LevelsInBiome> {
    let mut found: BTreeMap<Scope, LevelsInBiome> = BTreeMap::new();
    for rule in RULES.iter() {
        if !rule.recommended || rule.group == "nursery" || rule.language.is_some() {
            continue;
        }
        for name in &rule.equal {
            if own.leaves_to_another(name) {
                continue;
            }
            if let Some(scope) = scope(rule, name) {
                _ = found.entry(scope).or_default().insert(name, rule.level);
            }
        }
    }
    found
}

fn group_in_biome(name: &str) -> Option<&'static str> {
    if plugin_of(name) != Some("biome") {
        return None;
    }
    let rule = RULES.iter().find(|rule| rule.equal.contains(&name))?;
    Some(match rule.group {
        "performance" => "perf",
        group => group,
    })
}

struct Levels(BTreeMap<String, Severity>);

impl Levels {
    fn of(own: &JavascriptLint, extended: &[Value]) -> Self {
        let mut levels = BTreeMap::new();
        for config in extended.iter().rev() {
            let categories = config.get("categories").and_then(Value::as_object);
            for (category, level) in categories.into_iter().flatten() {
                let level = match level {
                    Value::String(level) if matches!(level.as_str(), "off" | "allow") => {
                        Severity::Off
                    }
                    Value::String(level) if level == "warn" => Severity::Warn,
                    _ => Severity::Error,
                };
                _ = levels.insert(category.clone(), level);
            }
        }
        for (category, level) in &own.categories {
            if let Value::String(name) = json!(category) {
                _ = levels.insert(name, *level);
            }
        }
        Self(levels)
    }

    fn of_category(&self, category: &str) -> Option<Severity> {
        self.0.get(category).copied()
    }

    fn of_rule(&self, name: &str) -> Option<Severity> {
        group_in_biome(name)
            .and_then(|group| self.of_category(group))
            .or_else(|| self.of_category(oxlint::category(name)?))
    }

    fn settings(&self, rules: &LevelsInBiome) -> Result<Map<String, Value>> {
        rules
            .iter()
            .map(|(name, in_biome)| {
                let level = match self.of_rule(name) {
                    None => *in_biome,
                    Some(Severity::Error) => "error",
                    Some(Severity::Warn) => "warn",
                    Some(Severity::Off) => "off",
                };
                let setting: RuleSetting = like_biome(name, level).try_into()?;
                Ok(((*name).to_owned(), rule(name, &setting)?))
            })
            .collect()
    }
}

fn leave_to_the_named(overrides: &mut [Value], chosen: &BTreeSet<&str>) {
    for item in overrides {
        let Some(rules) = item.get_mut("rules").and_then(Value::as_object_mut) else {
            continue;
        };
        let named = Named(rules.keys().map(|name| canonical(name)).collect());
        for (other, kept) in SAME_MISTAKE {
            if chosen.contains(kept) && named.holds(other) && !named.holds(kept) {
                drop(rules.insert(kept.to_owned(), json!("off")));
            }
        }
    }
}

fn entry<'m>(config: &'m mut Map<String, Value>, key: &str) -> Option<&'m mut Map<String, Value>> {
    config
        .entry(key)
        .or_insert_with(|| json!({}))
        .as_object_mut()
}

pub(super) fn add_to(
    config: &mut Map<String, Value>,
    own: &JavascriptLint,
    extended: &[Value],
) -> Result<()> {
    let named = Named::of(own, extended);
    let levels = Levels::of(own, extended);
    let mut scopes = on_by_default(&named);
    let chosen: BTreeSet<&str> = scopes.values().flat_map(BTreeMap::keys).copied().collect();
    let everywhere = scopes.remove(&Scope::default()).unwrap_or_default();
    let of_project: BTreeSet<String> = own.plugins.as_ref().map_or_else(
        || DEFAULT_PLUGINS.map(str::to_owned).into(),
        |plugins| {
            let known = |name: &String| oxlint::plugin(name).map(str::to_owned);
            plugins.iter().filter_map(known).collect()
        },
    );
    let added: BTreeSet<&str> = chosen
        .iter()
        .filter_map(|name| plugin_of(name))
        .filter(|plugin| !of_project.contains(*plugin))
        .collect();
    let mut plugins: BTreeSet<String> = own.plugins.iter().flatten().cloned().collect();
    plugins.extend(of_project.iter().cloned());
    plugins.extend(added.iter().map(|plugin| (*plugin).to_owned()));
    drop(config.insert("plugins".to_owned(), json!(plugins)));
    if levels.of_category("correctness").is_none()
        && let Some(categories) = entry(config, "categories")
    {
        drop(categories.insert("correctness".to_owned(), json!("error")));
    }
    let mut rules = levels.settings(&everywhere)?;
    let twins = SAME_MISTAKE
        .iter()
        .filter(|(other, kept)| !named.holds(other) && chosen.contains(kept))
        .map(|(other, _)| (*other).to_owned());
    let is_on = |category: &str| {
        levels
            .of_category(category)
            .map_or(category == "correctness", |level| level != Severity::Off)
    };
    let of_added = oxlint::rules_of(&added, is_on);
    for name in twins.chain(of_added) {
        if !everywhere.contains_key(name.as_str()) && !named.holds(&name) {
            drop(rules.insert(name, json!("off")));
        }
    }
    if let Some(all) = entry(config, "rules") {
        rules.append(all);
        *all = rules;
    }
    let mut overrides = Vec::new();
    for (scope, rules) in &scopes {
        let files: &[&str] = if scope.in_tests { &TESTS } else { &["**/*"] };
        overrides.push(json!({
            "files": files,
            "packages": scope.packages,
            "rules": levels.settings(rules)?,
        }));
    }
    let mut of_project: Vec<Value> = extended
        .iter()
        .rev()
        .filter_map(|config| config.get("overrides")?.as_array())
        .flatten()
        .cloned()
        .collect();
    for item in of_project.iter_mut().filter_map(Value::as_object_mut) {
        drop(item.remove("jsPlugins"));
    }
    if let Some(Value::Array(own)) = config.get_mut("overrides") {
        of_project.append(own);
    }
    leave_to_the_named(&mut of_project, &chosen);
    overrides.append(&mut of_project);
    drop(config.insert("overrides".to_owned(), Value::Array(overrides)));
    Ok(())
}
