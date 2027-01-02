use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail};
use serde_json::{Map, Value as Json};

use super::{Files, Removal, Source};

pub(super) const TARGET: &str = ".oxlintrc.json";
const WRAPPER: &str = include_str!("flat.mjs");
const SCOPE: &str = "rasp-scope:";
const DEFAULT_PLUGINS: &[&str] = &["typescript", "unicorn", "oxc"];
const FLAT: &[&str] = &[
    "eslint.config.js",
    "eslint.config.mjs",
    "eslint.config.cjs",
    "eslint.config.ts",
    "eslint.config.mts",
    "eslint.config.cts",
];
const LEGACY: &[&str] = &[
    ".eslintrc.js",
    ".eslintrc.cjs",
    ".eslintrc.yaml",
    ".eslintrc.yml",
    ".eslintrc.json",
    ".eslintrc",
];
const SETTINGS: &[&str] = &["react", "jsx-a11y", "next", "jsdoc", "vitest"];
const SHOWN: usize = 8;
const MOST_GLOBS: usize = 64;
const RECOMMENDED: &[&str] = &[
    "constructor-super",
    "for-direction",
    "getter-return",
    "no-async-promise-executor",
    "no-case-declarations",
    "no-class-assign",
    "no-compare-neg-zero",
    "no-cond-assign",
    "no-const-assign",
    "no-constant-condition",
    "no-control-regex",
    "no-debugger",
    "no-delete-var",
    "no-dupe-args",
    "no-dupe-class-members",
    "no-dupe-else-if",
    "no-dupe-keys",
    "no-duplicate-case",
    "no-empty",
    "no-empty-character-class",
    "no-empty-pattern",
    "no-ex-assign",
    "no-extra-boolean-cast",
    "no-extra-semi",
    "no-fallthrough",
    "no-func-assign",
    "no-global-assign",
    "no-import-assign",
    "no-inner-declarations",
    "no-invalid-regexp",
    "no-irregular-whitespace",
    "no-loss-of-precision",
    "no-misleading-character-class",
    "no-mixed-spaces-and-tabs",
    "no-new-symbol",
    "no-nonoctal-decimal-escape",
    "no-obj-calls",
    "no-octal",
    "no-prototype-builtins",
    "no-redeclare",
    "no-regex-spaces",
    "no-self-assign",
    "no-setter-return",
    "no-shadow-restricted-names",
    "no-sparse-arrays",
    "no-this-before-super",
    "no-unexpected-multiline",
    "no-unreachable",
    "no-unsafe-finally",
    "no-unsafe-negation",
    "no-unsafe-optional-chaining",
    "no-unused-labels",
    "no-unused-vars",
    "no-useless-backreference",
    "no-useless-catch",
    "no-useless-escape",
    "no-with",
    "require-yield",
    "use-isnan",
    "valid-typeof",
];
static EMPTY: std::sync::LazyLock<Map<String, Json>> = std::sync::LazyLock::new(Map::new);

pub(super) fn is_config(name: &str) -> bool {
    FLAT.contains(&name) || LEGACY.contains(&name)
}

#[derive(Default)]
struct Converted {
    plugins: Vec<&'static str>,
    recommended: Map<String, Json>,
    config: Map<String, Json>,
}

impl Converted {
    fn plugin(&mut self, plugin: &'static str) {
        if !DEFAULT_PLUGINS.contains(&plugin) && !self.plugins.contains(&plugin) {
            self.plugins.push(plugin);
        }
    }
}

fn names(label: &str, names: &[String]) -> String {
    if names.len() > SHOWN {
        crate::style::plural(names.len(), label.trim_end_matches('s'))
    } else {
        format!("{label} {}", names.join(", "))
    }
}

fn level(value: &Json) -> Option<&'static str> {
    match value {
        Json::Number(number) => match number.as_u64()? {
            0 => Some("off"),
            1 => Some("warn"),
            2 => Some("error"),
            _ => None,
        },
        Json::String(text) => match text.as_str() {
            "off" => Some("off"),
            "warn" => Some("warn"),
            "error" => Some("error"),
            _ => None,
        },
        _ => None,
    }
}

fn rule_value(value: &Json) -> Option<(&'static str, Json)> {
    match value {
        Json::Array(items) => {
            let (first, options) = items.split_first()?;
            let level = level(first)?;
            if options.is_empty() || level == "off" {
                return Some((level, Json::from(level)));
            }
            let mut converted = vec![Json::from(level)];
            converted.extend(options.iter().cloned());
            Some((level, Json::Array(converted)))
        }
        other => level(other).map(|level| (level, Json::from(level))),
    }
}

fn known(name: &str) -> Option<(String, Option<&'static str>)> {
    let (rule, plugin) = crate::oxlint::rule(name).or_else(|| {
        let base = name.strip_prefix("@typescript-eslint/")?;
        crate::oxlint::rule(base).filter(|(_, plugin)| plugin.is_none())
    })?;
    let rule = rule
        .strip_prefix("next/")
        .map_or_else(|| rule.clone(), |base| format!("nextjs/{base}"));
    Some((rule, plugin))
}

fn with_defaults_of_eslint(name: &str, value: Json) -> Json {
    let (level, options) = match value.as_array().and_then(|items| items.split_first()) {
        Some((level, options)) => (level.clone(), options),
        None => (value.clone(), &[][..]),
    };
    if level == "off" {
        return value;
    }
    match (name, options) {
        ("eqeqeq", [Json::String(kind)]) if kind == "allow-null" => {
            serde_json::json!([level, "always", { "null": "ignore" }])
        }
        ("no-unused-vars", []) => serde_json::json!([level, { "caughtErrors": "none" }]),
        ("no-unused-vars", [Json::String(vars)]) => {
            serde_json::json!([level, { "vars": vars, "caughtErrors": "none" }])
        }
        ("no-unused-vars", [Json::Object(own)]) if !own.contains_key("caughtErrors") => {
            let mut own = own.clone();
            drop(own.insert("caughtErrors".to_owned(), "none".into()));
            serde_json::json!([level, own])
        }
        _ => value,
    }
}

fn readable_options(value: Json, canonical: &str, what: &str, source: &mut Source) -> Json {
    let Some((level, options)) = value.as_array().and_then(|items| items.split_first()) else {
        return value;
    };
    let Err(reason) = crate::oxlint::takes(canonical, options) else {
        return value;
    };
    let reason = reason.lines().next().unwrap_or_default();
    source.lost(
        format!("options of {what}"),
        format!("{reason}; the rule runs with its defaults"),
    );
    level.clone()
}

fn rules(
    rules: &Map<String, Json>,
    scope: &str,
    source: &mut Source,
    plugins: &mut Vec<&'static str>,
) -> (Map<String, Json>, Vec<String>) {
    let mut converted = Map::new();
    let mut imported = Vec::new();
    for (name, value) in rules {
        let what = format!("{scope}rule {name}");
        let Some((level, value)) = rule_value(value) else {
            source.lost(what, "not a valid ESLint rule setting");
            continue;
        };
        match known(name) {
            Some((canonical, _)) if level == "off" && converted.contains_key(&canonical) => {}
            Some((canonical, _))
                if canonical == *name
                    && converted.get(&canonical).is_some_and(|twin| *twin != "off") =>
            {
                source.dropped(
                    what,
                    "one rule stands for it and its typescript twin, which decides",
                );
            }
            Some((canonical, plugin)) => {
                if let Some(plugin) = plugin
                    && !DEFAULT_PLUGINS.contains(&plugin)
                    && !plugins.contains(&plugin)
                {
                    plugins.push(plugin);
                }
                let value = with_defaults_of_eslint(name, value);
                let value = readable_options(value, &canonical, &what, source);
                if !imported.contains(&canonical) {
                    imported.push(canonical.clone());
                }
                drop(converted.insert(canonical, value));
            }
            None if level == "off" => {
                source.dropped(what, "turned off, and oxlint does not have it either");
            }
            None => source.lost(what, "oxlint does not implement it"),
        }
    }
    (converted, imported)
}

fn strings(value: &Json) -> Vec<String> {
    match value {
        Json::String(text) => vec![text.clone()],
        Json::Array(items) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn global(value: &Json) -> Option<&'static str> {
    match value {
        Json::Bool(true) => Some("writable"),
        Json::Bool(false) => Some("readonly"),
        Json::String(text) => match text.as_str() {
            "writable" | "writeable" | "true" => Some("writable"),
            "readonly" | "readable" | "false" => Some("readonly"),
            "off" => Some("off"),
            _ => None,
        },
        _ => None,
    }
}

fn globals(value: &Json, scope: &str, source: &mut Source) -> Map<String, Json> {
    let mut converted = Map::new();
    for (name, setting) in value.as_object().into_iter().flatten() {
        match global(setting) {
            Some(setting) => {
                drop(converted.insert(name.clone(), Json::from(setting)));
            }
            None => source.lost(
                format!("{scope}global {name}"),
                "not readonly, writable or off",
            ),
        }
    }
    converted
}

fn plugin_list(value: &Json, scope: &str, source: &mut Source, out: &mut Converted) {
    for name in strings(value) {
        let what = format!("{scope}plugin {name}");
        if name == "prettier" {
            source.dropped(what, "rasp fmt formats files instead");
            continue;
        }
        match crate::oxlint::plugin(&name) {
            Some(plugin) => out.plugin(plugin),
            None => source.lost(
                what,
                "oxlint has no built-in version; keep ESLint as a pipeline task for its rules",
            ),
        }
    }
}

fn recommended(source: &mut Source, out: &mut Converted) {
    let mut missing = Vec::new();
    for name in RECOMMENDED {
        match crate::oxlint::rule(name) {
            Some((canonical, _)) => {
                let value = with_defaults_of_eslint(name, Json::from("error"));
                drop(out.recommended.insert(canonical, value));
            }
            None => missing.push(*name),
        }
    }
    source.imported(format!(
        "eslint:recommended as {}",
        crate::style::plural(out.recommended.len(), "rule")
    ));
    if !missing.is_empty() {
        source.dropped(
            format!("{} of eslint:recommended", missing.join(", ")),
            "oxlint does not have them",
        );
    }
    source.dropped(
        "no-undef of eslint:recommended",
        "oxlint's version is not finished and does not read `/* global */` comments; TypeScript finds the same mistakes",
    );
}

fn extends(value: &Json, source: &mut Source, out: &mut Converted) {
    for name in strings(value) {
        let what = format!("extends {name}");
        if name == "eslint:recommended" {
            recommended(source, out);
        } else if matches!(
            name.as_str(),
            "prettier" | "eslint-config-prettier" | "plugin:prettier/recommended"
        ) {
            source.dropped(
                what,
                "it turns off style rules, and rasp fmt formats instead",
            );
        } else if let Some(plugin) = name
            .strip_prefix("plugin:")
            .and_then(|rest| rest.rsplit_once('/'))
            .and_then(|(plugin, _)| crate::oxlint::plugin(plugin))
        {
            out.plugin(plugin);
            source.lost(
                what,
                format!(
                    "the preset's rules are not expanded; the {plugin} plugin is on, so set the rules you rely on"
                ),
            );
        } else {
            source.lost(
                what,
                "a shared config whose rules are not expanded; copy the rules you rely on",
            );
        }
    }
}

fn plain_globs(glob: &str) -> Option<Vec<String>> {
    static GROUP: std::sync::LazyLock<Option<regex::Regex>> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"([?@])\(([\w.*?|-]*)\)").ok());
    let is_extended = glob.match_indices('(').any(|(at, _)| {
        glob.get(..at)
            .is_some_and(|before| before.ends_with(['?', '@', '!', '+', '*']))
    });
    if !is_extended {
        return Some(vec![glob.to_owned()]);
    }
    if glob.contains('\\') {
        return None;
    }
    let found = GROUP.as_ref()?.captures(glob)?;
    let (all, kind, inner) = (found.get(0)?, found.get(1)?, found.get(2)?);
    let (before, after) = (glob.get(..all.start())?, glob.get(all.end()..)?);
    let none = (kind.as_str() == "?").then_some("");
    let mut globs = Vec::new();
    for name in none.into_iter().chain(inner.as_str().split('|')) {
        let one = format!("{before}{name}{after}");
        let has_more = |part: &str| one.matches(part).count() > glob.matches(part).count();
        if one.is_empty() || one.starts_with(['/', '!']) || has_more("**") || has_more("//") {
            return None;
        }
        globs.extend(plain_globs(&one)?);
        if globs.len() > MOST_GLOBS {
            return None;
        }
    }
    Some(globs)
}

fn override_globs(
    entry: &Map<String, Json>,
    key: &str,
    scope: &str,
    source: &mut Source,
) -> Option<Vec<String>> {
    let patterns = entry.get(key).map_or_default(strings);
    let mut globs = Vec::new();
    let mut is_whole = true;
    for pattern in &patterns {
        if let Some(plain) = plain_globs(pattern) {
            globs.extend(plain);
        } else {
            is_whole = false;
            source.lost(
                format!("{scope}{key} {pattern}"),
                "oxlint has no glob with the same meaning",
            );
        }
    }
    (is_whole || (key == "files" && !globs.is_empty())).then_some(globs)
}

fn options(rule: &Json) -> &[Json] {
    rule.as_array()
        .and_then(|items| items.get(1..))
        .unwrap_or_default()
}

fn with_options_below(
    config: &Map<String, Json>,
    index: usize,
    source: &mut Source,
) -> Option<Map<String, Json>> {
    let entries = config.get("overrides")?.as_array()?;
    let mut entry = entries.get(index)?.as_object()?.clone();
    let matched = |entry: &Map<String, Json>| {
        ["files", "excludedFiles"].map(|key| entry.get(key).map_or_default(strings))
    };
    let files = matched(&entry);
    let earlier: Vec<_> = entries
        .iter()
        .take(index)
        .filter_map(Json::as_object)
        .collect();
    for (name, rule) in entry
        .get_mut("rules")
        .and_then(Json::as_object_mut)
        .into_iter()
        .flatten()
    {
        let Some((level, _)) = rule_value(rule).filter(|(level, _)| *level != "off") else {
            continue;
        };
        if !options(rule).is_empty() {
            continue;
        }
        let of = |entry: &Map<String, Json>| {
            let rule = entry.get("rules").and_then(|rules| rules.get(name));
            rule.map_or_default(|rule| options(rule).to_vec())
        };
        let mut found = Vec::new();
        let mut is_settled = false;
        for entry in earlier.iter().rev() {
            let options = of(entry);
            if !options.is_empty() {
                found.push(options);
                is_settled = matched(entry) == files;
            }
            if is_settled {
                break;
            }
        }
        if !is_settled {
            found.push(of(config));
        }
        found.dedup();
        match found.as_slice() {
            [options] if options.is_empty() => {}
            [options] => {
                let items = std::iter::once(Json::from(level)).chain(options.iter().cloned());
                *rule = items.collect();
            }
            _ => source.lost(
                format!("overrides[{index}] options of rule {name}"),
                "ESLint takes them from an earlier override that holds for other files",
            ),
        }
    }
    Some(entry)
}

fn override_entry(
    index: usize,
    entry: &Map<String, Json>,
    source: &mut Source,
    out: &mut Converted,
) -> Option<Json> {
    let scope = format!("overrides[{index}] ");
    let files = override_globs(entry, "files", &scope, source);
    let excluded = override_globs(entry, "excludedFiles", &scope, source);
    let (files, excluded) = files.zip(excluded)?;
    let mut converted = Map::new();
    for (key, value) in entry {
        match key.as_str() {
            "files" => {
                drop(converted.insert("files".to_owned(), Json::from(files.as_slice())));
            }
            "excludedFiles" => {
                drop(converted.insert("excludeFiles".to_owned(), Json::from(excluded.as_slice())));
            }
            "rules" => {
                let mut plugins = Vec::new();
                let (rules, _) = rules(
                    value.as_object().unwrap_or(&EMPTY),
                    &scope,
                    source,
                    &mut plugins,
                );
                for plugin in plugins {
                    out.plugin(plugin);
                }
                drop(converted.insert("rules".to_owned(), Json::Object(rules)));
            }
            "env" => {
                drop(converted.insert("env".to_owned(), value.clone()));
            }
            "globals" => {
                drop(converted.insert(
                    "globals".to_owned(),
                    Json::Object(globals(value, &scope, source)),
                ));
            }
            "plugins" => plugin_list(value, &scope, source, out),
            "parser" | "parserOptions" => source.dropped(
                format!("{scope}{key}"),
                "oxlint parses JavaScript, TypeScript and JSX itself",
            ),
            other => source.lost(
                format!("{scope}{other}"),
                "oxlint overrides have no equivalent",
            ),
        }
    }
    converted
        .contains_key("files")
        .then_some(Json::Object(converted))
}

fn has_own_scope(config: &Map<String, Json>) -> bool {
    let is_on = |key: &str| config.get("env").and_then(|env| env.get(key)) == Some(&true.into());
    let source_type = config
        .get("parserOptions")
        .and_then(|options| options.get("sourceType"));
    is_on("node") || is_on("commonjs") || source_type.is_some_and(|kind| kind == "module")
}

fn convert(config: &Map<String, Json>, source: &mut Source) -> Converted {
    let mut out = Converted::default();
    let mut imported = Vec::new();
    for (key, value) in config {
        match key.as_str() {
            "rules" => {
                let mut plugins = Vec::new();
                let (rules, names_imported) = rules(
                    value.as_object().unwrap_or(&EMPTY),
                    "",
                    source,
                    &mut plugins,
                );
                for plugin in plugins {
                    out.plugin(plugin);
                }
                if !names_imported.is_empty() {
                    imported.push(names("rules", &names_imported));
                }
                drop(out.config.insert("rules".to_owned(), Json::Object(rules)));
            }
            "env" => {
                let enabled: Vec<String> = value
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(name, _)| name.clone())
                    .collect();
                imported.push(names("env", &enabled));
                drop(out.config.insert("env".to_owned(), value.clone()));
            }
            "globals" => {
                let converted = globals(value, "", source);
                let shown: Vec<String> = converted.keys().cloned().collect();
                imported.push(names("globals", &shown));
                drop(
                    out.config
                        .insert("globals".to_owned(), Json::Object(converted)),
                );
            }
            "ignorePatterns" => {
                let patterns = strings(value);
                imported.push(names("ignorePatterns", &patterns));
                drop(
                    out.config
                        .insert("ignorePatterns".to_owned(), Json::from(patterns)),
                );
            }
            "settings" => {
                let mut kept = Map::new();
                for (name, setting) in value.as_object().into_iter().flatten() {
                    if !SETTINGS.contains(&name.as_str()) {
                        source.lost(format!("settings {name}"), "oxlint reads no such setting");
                    } else if let Some(readable) = readable_setting(name, setting, source) {
                        drop(kept.insert(name.clone(), readable));
                    }
                }
                if !kept.is_empty() {
                    imported.push(names("settings", &kept.keys().cloned().collect::<Vec<_>>()));
                    drop(out.config.insert("settings".to_owned(), Json::Object(kept)));
                }
            }
            "plugins" => plugin_list(value, "", source, &mut out),
            "extends" => extends(value, source, &mut out),
            "overrides" => {
                let converted: Vec<Json> = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .filter_map(|(index, _)| {
                        let entry = with_options_below(config, index, source)?;
                        override_entry(index, &entry, source, &mut out)
                    })
                    .collect();
                imported.push(crate::style::plural(converted.len(), "override"));
                drop(
                    out.config
                        .insert("overrides".to_owned(), Json::Array(converted)),
                );
            }
            "root" | "$schema" => source.dropped(key.clone(), "oxlint does not need it"),
            "parser" | "parserOptions" => source.dropped(
                key.clone(),
                "oxlint parses JavaScript, TypeScript and JSX itself",
            ),
            "reportUnusedDisableDirectives" => source.lost(
                key.clone(),
                "pass --report-unused-disable-directives to rasp lint instead",
            ),
            other => source.lost(other.to_owned(), "oxlint has no equivalent"),
        }
    }
    if !out.recommended.is_empty() {
        let mut rules = std::mem::take(&mut out.recommended);
        if let Some(Json::Object(own)) = out.config.remove("rules") {
            rules.extend(own);
        }
        drop(out.config.insert("rules".to_owned(), Json::Object(rules)));
    }
    if has_own_scope(config)
        && let Some(Json::Object(rules)) = out.config.get_mut("rules")
        && let Some(rule) = rules.get_mut("no-redeclare")
        && rule.as_str().is_some_and(|level| level != "off")
    {
        *rule = serde_json::json!([rule, { "builtinGlobals": false }]);
    }
    if !out.plugins.is_empty() {
        imported.push(format!("plugins {}", out.plugins.join(", ")));
    }
    for item in imported {
        source.imported(item);
    }
    out
}

fn merge_map(
    existing: &mut Map<String, Json>,
    incoming: Map<String, Json>,
    section: &str,
    source: &mut Source,
) {
    for (key, value) in incoming {
        match existing.get(&key) {
            Some(current) if *current == value => {}
            Some(current) => source.lost(
                format!("{section} {key}"),
                format!("{TARGET} already sets it to {current}"),
            ),
            None => {
                drop(existing.insert(key, value));
            }
        }
    }
}

fn merge(existing: &mut Map<String, Json>, converted: Converted, source: &mut Source) {
    if !converted.plugins.is_empty() {
        let mut plugins: Vec<String> = existing.get("plugins").map_or_else(
            || DEFAULT_PLUGINS.iter().map(|p| (*p).to_owned()).collect(),
            strings,
        );
        for plugin in converted.plugins {
            if !plugins.iter().any(|p| p == plugin) {
                plugins.push(plugin.to_owned());
            }
        }
        drop(existing.insert("plugins".to_owned(), Json::from(plugins)));
    }
    for (key, value) in converted.config {
        match (key.as_str(), value) {
            ("ignorePatterns", Json::Array(items)) => {
                let list = existing
                    .entry("ignorePatterns")
                    .or_insert_with(|| Json::Array(Vec::new()));
                if let Json::Array(list) = list {
                    for item in items {
                        if !list.contains(&item) {
                            list.push(item);
                        }
                    }
                }
            }
            ("overrides", Json::Array(items)) => {
                let list = existing
                    .entry("overrides")
                    .or_insert_with(|| Json::Array(Vec::new()));
                if let Json::Array(list) = list {
                    for item in items {
                        if !list.contains(&item) {
                            list.push(item);
                        }
                    }
                }
            }
            (section, Json::Object(map)) => {
                let entry = existing
                    .entry(section)
                    .or_insert_with(|| Json::Object(Map::new()));
                if let Json::Object(entry) = entry {
                    merge_map(entry, map, section, source);
                }
            }
            (section, value) => {
                drop(existing.insert(section.to_owned(), value));
            }
        }
    }
}

fn without_comments(text: &str) -> std::borrow::Cow<'_, str> {
    static PARTS: std::sync::LazyLock<Option<regex::Regex>> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#""(?:\\.|[^"\\])*"|//[^\n]*|(?s:/\*.*?\*/)"#).ok()
    });
    let Some(parts) = &*PARTS else {
        return text.into();
    };
    parts.replace_all(text, |found: &regex::Captures<'_>| {
        if found[0].starts_with('"') {
            found[0].to_owned()
        } else {
            " ".to_owned()
        }
    })
}

fn parse_legacy(name: &str, text: &str) -> Result<Json> {
    let yaml = || crate::merged_yaml::from_str(text).with_context(|| format!("invalid {name}"));
    match name {
        ".eslintrc.yaml" | ".eslintrc.yml" => yaml(),
        ".eslintrc" => crate::deep_json::from_str(text)
            .or_else(|_| crate::merged_yaml::from_str(&without_comments(text)).or_else(|_| yaml())),
        _ => crate::deep_json::from_str(text).with_context(|| format!("invalid {name}")),
    }
}

fn readable_setting(name: &str, setting: &Json, source: &mut Source) -> Option<Json> {
    let readable = |setting: Json| {
        let settings = Map::from_iter([(name.to_owned(), setting)]);
        crate::oxlint::validate(&serde_json::json!({ "settings": settings })).is_ok()
    };
    let Some(options) = setting.as_object() else {
        source.lost(
            format!("settings {name}"),
            format!("oxlint cannot read `{setting}`"),
        );
        return None;
    };
    let mut kept = Map::new();
    for (key, value) in options {
        let option = Map::from_iter([(key.clone(), value.clone())]);
        if readable(Json::Object(option)) {
            drop(kept.insert(key.clone(), value.clone()));
        } else if name == "react" && key == "version" && value == "detect" {
            source.dropped(
                "settings react.version",
                "oxlint does not look up the installed version",
            );
        } else {
            source.lost(
                format!("settings {name}.{key}"),
                format!("oxlint cannot read `{value}`"),
            );
        }
    }
    (!kept.is_empty() || options.is_empty()).then_some(Json::Object(kept))
}

fn existing_target(files: &Files) -> Result<Map<String, Json>> {
    let Some(text) = files.read(&files.path(TARGET))? else {
        return Ok(Map::new());
    };
    match serde_json::from_str::<Json>(&text) {
        Ok(Json::Object(map)) => Ok(map),
        Ok(_) => bail!("{TARGET} is not a JSON object"),
        Err(_) if crate::deep_json::from_str::<Json>(&text).is_ok() => bail!(
            "{TARGET} has comments, which writing it would lose; merge by hand (see `rasp config migrate --dry-run` after moving it aside)"
        ),
        Err(error) => Err(error).with_context(|| format!("invalid {TARGET}")),
    }
}

fn npx() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["npx.cmd", "npx.exe"]
    } else {
        &["npx"]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

fn readable_scope(config: &mut Json, scope: &str, source: &mut Source) {
    let rules = config.get_mut("rules").and_then(Json::as_object_mut);
    for (name, value) in rules.into_iter().flatten() {
        let canonical = known(name).map_or_else(|| name.clone(), |(canonical, _)| canonical);
        let what = format!("{scope}rule {name}");
        *value = readable_options(value.take(), &canonical, &what, source);
    }
}

fn anchored(glob: &str, sign: &str) -> String {
    let (not, glob) = glob
        .strip_prefix('!')
        .map_or(("", glob), |glob| ("!", glob));
    let inside = glob.strip_suffix('/').unwrap_or(glob);
    if inside.contains('/') || matches!(inside, "" | "**") {
        return format!("{not}{glob}");
    }
    format!("{not}{sign}{glob}")
}

fn with_scope(item: &Map<String, Json>, scope: &Json, at: usize, source: &mut Source) -> Json {
    let (back, ignores): (Vec<String>, Vec<String>) = strings(&scope["ignores"])
        .into_iter()
        .partition(|glob| glob.starts_with('!'));
    for glob in back {
        source.lost(
            format!("overrides[{at}] ignores {glob}"),
            "oxlint cannot take a file back into an override",
        );
    }
    let mut item = item.clone();
    drop(item.insert("files".to_owned(), scope["files"].clone()));
    drop(item.insert("excludeFiles".to_owned(), Json::from(ignores)));
    Json::Object(item)
}

fn with_scopes(items: Vec<Json>, source: &mut Source) -> Vec<Json> {
    let mut scoped = Vec::new();
    for item in items {
        let Some(item) = item.as_object() else {
            continue;
        };
        let mut plain = Vec::new();
        for file in strings(item.get("files").unwrap_or(&Json::Null)) {
            match file
                .strip_prefix(SCOPE)
                .and_then(|scope| serde_json::from_str::<Json>(scope).ok())
            {
                Some(scope) => scoped.push(with_scope(item, &scope, scoped.len(), source)),
                None => plain.push(file),
            }
        }
        if !plain.is_empty() {
            let mut item = item.clone();
            drop(item.insert("files".to_owned(), Json::from(plain)));
            scoped.push(Json::Object(item));
        }
    }
    for item in &mut scoped {
        for key in ["files", "excludeFiles"] {
            if let Some(globs) = item.get_mut(key) {
                *globs = strings(globs)
                    .iter()
                    .map(|glob| anchored(glob, "./"))
                    .collect();
            }
        }
    }
    scoped
}

fn readable_config(mut config: Json, known: &Map<String, Json>, source: &mut Source) -> Json {
    if let Some(patterns) = config.get_mut("ignorePatterns") {
        let own = known.get("ignorePatterns").map_or_default(strings);
        let anchor = |glob: &String| {
            if own.contains(glob) {
                return glob.clone();
            }
            anchored(glob, "/")
        };
        *patterns = strings(patterns).iter().map(anchor).collect();
    }
    if let Some(overrides) = config.get_mut("overrides").and_then(Json::as_array_mut) {
        let own = known.get("overrides").and_then(Json::as_array);
        let (kept, new): (Vec<Json>, Vec<Json>) = std::mem::take(overrides)
            .into_iter()
            .partition(|item| own.is_some_and(|own| own.contains(item)));
        overrides.extend(kept);
        overrides.extend(with_scopes(new, source));
    }
    readable_scope(&mut config, "", source);
    let overrides = config.get_mut("overrides").and_then(Json::as_array_mut);
    for (at, item) in overrides.into_iter().flatten().enumerate() {
        readable_scope(item, &format!("overrides[{at}] "), source);
    }
    if let Some(settings) = config.get_mut("settings").and_then(Json::as_object_mut) {
        let own = std::mem::take(settings);
        settings.extend(own.into_iter().filter_map(|(name, setting)| {
            let setting = readable_setting(&name, &setting, source)?;
            Some((name, setting))
        }));
    }
    config
}

fn pretty(config: &Json) -> Result<String> {
    Ok(serde_json::to_string_pretty(config)? + "\n")
}

fn flat_config(files: &mut Files, sources: &mut Vec<Source>, name: &str) -> Result<()> {
    let mut source = Source::new(name, TARGET);
    let version = crate::oxlint::VERSION;
    let merge = files.has(TARGET);
    let shown = format!(
        "npx @oxlint/migrate@{version} --js-plugins=false --details{} {name}",
        if merge { " --merge" } else { "" }
    );
    let Some(npx) = npx() else {
        source.lost(
            name,
            format!(
                "a JavaScript config, which needs Node to read; install Node and run `{shown}`"
            ),
        );
        source.is_unread = true;
        sources.push(source);
        return Ok(());
    };
    let scratch = crate::crash::folder()?;
    let output = scratch.path().join(TARGET);
    let known = match existing_target(files) {
        Ok(known) => known,
        Err(error) => {
            source.fail(name, format!("{error:#}"));
            source.is_unread = true;
            sources.push(source);
            return Ok(());
        }
    };
    if let Some(text) = files.read(&files.path(TARGET))? {
        std::fs::write(&output, text)?;
    }
    let mut args: Vec<std::ffi::OsString> = vec![
        "--yes".into(),
        format!("@oxlint/migrate@{version}").into(),
        "--js-plugins=false".into(),
        "--details".into(),
        "--output-file".into(),
        output.clone().into(),
    ];
    if merge {
        args.push("--merge".into());
    }
    let wrapper = scratch.path().join("eslint.config.mjs");
    std::fs::write(&wrapper, WRAPPER)?;
    args.push(wrapper.into());
    let mut command = Command::new(npx);
    let package = files.read(&files.path("package.json"))?;
    if package.is_some_and(|text| text.contains("\"devEngines\"")) {
        _ = command.env("npm_config_force", "true");
    }
    let status = command
        .args(args)
        .env("RASP_ESLINT_CONFIG", files.path(name))
        .current_dir(files.path(""))
        .stdout(Stdio::from(std::io::stderr()))
        .status()
        .with_context(|| format!("cannot run `{shown}`"))?;
    if !status.success() {
        source.fail(
            name,
            format!(
                "`{shown}` failed with {status}. It loads {name} with Node, so every package {name} imports must be installed: run your package manager's install, then rasp config migrate again"
            ),
        );
        source.is_unread = true;
        sources.push(source);
        return Ok(());
    }
    let lost = std::fs::read(scratch.path().join("lost.json")).unwrap_or_default();
    let lost: Vec<(String, String)> = serde_json::from_slice(&lost).unwrap_or_default();
    for (what, why) in lost {
        source.lost(what, why);
    }
    let text =
        std::fs::read_to_string(&output).with_context(|| format!("`{shown}` wrote no {TARGET}"))?;
    let written: Json =
        serde_json::from_str(&text).with_context(|| format!("`{shown}` wrote no JSON"))?;
    let text = pretty(&readable_config(written, &known, &mut source))?;
    files.write(files.path(TARGET), text);
    source.imported(format!(
        "rules, plugins and settings with `{shown}`, which lists the rules it skipped above"
    ));
    source.dropped(
        name,
        "rasp does not delete a JavaScript config; remove it once you have checked the result",
    );
    sources.push(source);
    Ok(())
}

fn needed_below(files: &Files, source: &mut Source) {
    let top = files.path("");
    let of_packages = super::format::with_names(files, &["package.json"]);
    for path in super::format::with_names(files, LEGACY).chain(of_packages) {
        let folder = path.parent().unwrap_or(&path);
        if folder == top {
            continue;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let text = crate::engine::read_text(&path).unwrap_or_default();
        let config = if name == "package.json" {
            let package = serde_json::from_str::<Json>(&text).unwrap_or_default();
            let Some(config) = package.get("eslintConfig") else {
                continue;
            };
            config.clone()
        } else {
            parse_legacy(&name, &text).unwrap_or_default()
        };
        let extends = config.get("extends").map_or_default(strings);
        let is_apart = config.get("root") == Some(&Json::Bool(true))
            && !extends.iter().any(|one| one.starts_with("../"));
        if !is_apart {
            source.lost(
                format!("what {} takes from {}", files.shown(&path), source.name),
                "ESLint reads both for that folder, so write its settings into a rasp.toml there first",
            );
        }
    }
}

fn ignores_in_package_json(files: &Files) -> Result<bool> {
    if files.has(".eslintignore") {
        return Ok(false);
    }
    let text = files.read(&files.path("package.json"))?.unwrap_or_default();
    let package: Json = serde_json::from_str(&text).unwrap_or_default();
    let patterns = package.get("eslintIgnore").map_or_default(strings);
    Ok(!patterns.is_empty())
}

pub(crate) fn import(files: &mut Files, sources: &mut Vec<Source>) -> Result<()> {
    if let Some(name) = FLAT.iter().find(|name| files.has(name)) {
        return flat_config(files, sources, name);
    }
    let found = LEGACY.iter().find(|name| files.has(name));
    let (label, config, removal) = match found {
        Some(name @ (&".eslintrc.js" | &".eslintrc.cjs")) => {
            let mut source = Source::new(*name, TARGET);
            source.lost(
                *name,
                format!(
                    "a JavaScript config; convert it with `npx @eslint/migrate-config {name}`, install the packages it names and rerun"
                ),
            );
            source.is_unread = true;
            sources.push(source);
            return Ok(());
        }
        Some(name) => {
            let path = files.path(name);
            let text = files.read(&path)?.unwrap_or_default();
            (
                (*name).to_owned(),
                parse_legacy(name, &text)?,
                Removal::Files(vec![path]),
            )
        }
        None => {
            let Some(text) = files.read(&files.path("package.json"))? else {
                return Ok(());
            };
            let package: Json = serde_json::from_str(&text).context("invalid package.json")?;
            let Some(config) = package.get("eslintConfig") else {
                return Ok(());
            };
            (
                "eslintConfig in package.json".to_owned(),
                config.clone(),
                Removal::PackageKey("eslintConfig"),
            )
        }
    };
    let Json::Object(config) = config else {
        bail!("{label} is not a JSON object");
    };
    let mut source = Source::new(label, TARGET);
    source.removal = Some(removal);
    needed_below(files, &mut source);
    if ignores_in_package_json(files)? {
        source.lost(
            "eslintIgnore in package.json",
            "write its patterns into ignorePatterns first",
        );
    }
    let ignored = files.read(&files.path(".eslintignore"))?;
    let takes_back = |text: String| text.lines().any(|line| line.starts_with('!'));
    if config.get("ignorePatterns").is_some() && ignored.is_some_and(takes_back) {
        source.lost(
            "the lines of .eslintignore that start with `!`",
            "they take files of ignorePatterns back in, so write both lists into ignorePatterns first",
        );
    }
    let converted = convert(&config, &mut source);
    let merged = existing_target(files).and_then(|mut target| {
        merge(&mut target, converted, &mut source);
        let value = Json::Object(target);
        crate::oxlint::validate(&value)?;
        Ok(value)
    });
    let value = match merged {
        Ok(value) => value,
        Err(error) => {
            source.imported.clear();
            source.fail("the whole file", format!("{error:#}"));
            sources.push(source);
            return Ok(());
        }
    };
    files.write(files.path(TARGET), pretty(&value)?);
    sources.push(source);
    Ok(())
}

#[cfg(all(test, feature = "js"))]
mod tests {
    use serde_json::json;

    use super::{Source, convert, rule_value};

    #[test]
    fn normalizes_rule_levels() {
        assert_eq!(rule_value(&json!(2)).unwrap().1, json!("error"));
        assert_eq!(
            rule_value(&json!(["warn", { "max": 4 }])).unwrap().1,
            json!(["warn", { "max": 4 }])
        );
        assert_eq!(rule_value(&json!([1])).unwrap().1, json!("warn"));
        assert!(rule_value(&json!("sometimes")).is_none());
    }

    #[test]
    fn maps_rules_plugins_and_overrides_to_oxlint() {
        let config = json!({
            "root": true,
            "env": { "browser": true },
            "plugins": ["react", "@typescript-eslint", "local-rules"],
            "extends": ["eslint:recommended", "plugin:react/recommended", "airbnb"],
            "rules": {
                "no-debugger": 2,
                "@typescript-eslint/no-explicit-any": ["warn"],
                "react-hooks/exhaustive-deps": "error",
                "local-rules/no-foo": "error",
                "import/no-unresolved": "off"
            },
            "overrides": [{ "files": "*.test.ts", "excludedFiles": "e2e/**", "rules": { "no-console": "off" } }],
            "ignorePatterns": "dist/"
        });
        let mut source = Source::new(".eslintrc.json", ".oxlintrc.json");
        let converted = convert(config.as_object().unwrap(), &mut source);
        assert_eq!(converted.plugins, ["react"]);
        let rules = converted.config["rules"].as_object().unwrap();
        assert_eq!(rules.len(), 57, "{rules:?}");
        for (rule, level) in [
            ("no-debugger", "error"),
            ("no-dupe-keys", "error"),
            ("typescript/no-explicit-any", "warn"),
            ("react/exhaustive-deps", "error"),
        ] {
            assert_eq!(rules[rule], level, "{rule}");
        }
        assert_eq!(
            converted.config["overrides"],
            json!([{ "files": ["*.test.ts"], "excludeFiles": ["e2e/**"], "rules": { "no-console": "off" } }])
        );
        assert_eq!(converted.config["ignorePatterns"], json!(["dist/"]));
        let lost: Vec<&str> = source
            .skipped
            .iter()
            .filter(|skip| skip.lost)
            .map(|skip| skip.what.as_str())
            .collect();
        assert_eq!(
            lost,
            [
                "plugin local-rules",
                "extends plugin:react/recommended",
                "extends airbnb",
                "rule local-rules/no-foo"
            ]
        );
        crate::oxlint::validate(&serde_json::Value::Object(converted.config)).unwrap();
    }
}
