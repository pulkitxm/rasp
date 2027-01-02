use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use serde_json::{Map, Value, json};

use super::{Category, DEFAULT_PLUGINS, JavascriptLint, rule};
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

struct Named(BTreeSet<String>);

impl Named {
    fn holds(&self, name: &str) -> bool {
        self.0.contains(&canonical(name))
    }

    fn leaves_to_another(&self, name: &str) -> bool {
        self.holds(name)
            || SAME_MISTAKE.iter().any(|(other, kept)| {
                *other == name || *kept == name && self.holds(other) && !self.holds(kept)
            })
    }
}

fn on_by_default(own: &Named) -> BTreeMap<Scope, BTreeSet<&'static str>> {
    let mut found: BTreeMap<Scope, BTreeSet<&'static str>> = BTreeMap::new();
    for rule in RULES.iter() {
        if !rule.recommended || rule.group == "nursery" || rule.language.is_some() {
            continue;
        }
        for name in &rule.equal {
            if own.leaves_to_another(name) {
                continue;
            }
            if let Some(scope) = scope(rule, name) {
                _ = found.entry(scope).or_default().insert(name);
            }
        }
    }
    found
}

fn errors(names: &BTreeSet<&'static str>) -> Result<Map<String, Value>> {
    names
        .iter()
        .map(|name| {
            let setting: RuleSetting = like_biome(name, "error").try_into()?;
            Ok(((*name).to_owned(), rule(name, &setting)?))
        })
        .collect()
}

fn entry<'m>(config: &'m mut Map<String, Value>, key: &str) -> Option<&'m mut Map<String, Value>> {
    config
        .entry(key)
        .or_insert_with(|| json!({}))
        .as_object_mut()
}

pub(super) fn add_to(config: &mut Map<String, Value>, own: &JavascriptLint) -> Result<()> {
    let named = Named(own.rules.keys().map(|name| canonical(name)).collect());
    let mut scopes = on_by_default(&named);
    let chosen: BTreeSet<&str> = scopes.values().flatten().copied().collect();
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
    if !own.categories.contains_key(&Category::Correctness)
        && let Some(categories) = entry(config, "categories")
    {
        drop(categories.insert("correctness".to_owned(), json!("error")));
    }
    let mut rules = errors(&everywhere)?;
    let twins = SAME_MISTAKE
        .iter()
        .filter(|(other, kept)| !named.holds(other) && chosen.contains(kept))
        .map(|(other, _)| (*other).to_owned());
    let is_on = |category: &str| {
        let mut set = own.categories.iter();
        let set = set.find(|(name, _)| json!(name) == category);
        set.map_or(category == "correctness", |(_, level)| {
            *level != Severity::Off
        })
    };
    let of_added = oxlint::rules_of(&added, is_on);
    for name in twins.chain(of_added) {
        if !everywhere.contains(name.as_str()) && !named.holds(&name) {
            drop(rules.insert(name, json!("off")));
        }
    }
    if let Some(all) = entry(config, "rules") {
        rules.append(all);
        *all = rules;
    }
    let mut overrides = Vec::new();
    for (scope, names) in &scopes {
        let files: &[&str] = if scope.in_tests { &TESTS } else { &["**/*"] };
        overrides.push(json!({
            "files": files,
            "packages": scope.packages,
            "rules": errors(names)?,
        }));
    }
    if let Some(Value::Array(own)) = config.get_mut("overrides") {
        overrides.append(own);
    }
    drop(config.insert("overrides".to_owned(), Value::Array(overrides)));
    Ok(())
}
