use std::sync::LazyLock;

use toml::{Table, Value};

pub(crate) const PACKAGES: [(&str, &[&str]); 14] = [
    ("astro", &["astro"]),
    ("convex", &["convex"]),
    ("drizzle", &["drizzle-orm"]),
    ("next", &["next"]),
    ("playwright", &["@playwright/test"]),
    ("qwik", &["@builder.io/qwik", "@qwik.dev/core"]),
    ("react", &["react"]),
    ("reactNative", &["react-native"]),
    ("solid", &["solid-js"]),
    ("svelte", &["svelte"]),
    ("tailwind", &["tailwindcss"]),
    ("test", &["jest", "mocha", "ava", "vitest"]),
    ("turborepo", &["turbo"]),
    ("vue", &["vue"]),
];

pub(crate) const OPTIONS_LIKE_BIOME: [(&str, &str); 11] = [
    (
        "no-unused-vars",
        "varsIgnorePattern = \"^_\"\nargsIgnorePattern = \"^_\"\ncaughtErrorsIgnorePattern = \"^_\"\nignoreRestSiblings = true",
    ),
    ("no-return-assign", "options = [\"always\"]"),
    ("no-sequences", "allowInParentheses = false"),
    ("eqeqeq", "options = [\"always\", { null = \"ignore\" }]"),
    ("no-labels", "allowLoop = true"),
    ("typescript/no-require-imports", "allowAsImport = true"),
    (
        "typescript/consistent-type-imports",
        "disallowTypeAnnotations = false",
    ),
    ("one-var", "options = [\"never\"]"),
    (
        "unicorn/no-useless-undefined",
        "checkArguments = false\ncheckArrowFunctionBody = false",
    ),
    (
        "prefer-const",
        "destructuring = \"all\"\nignoreReadBeforeAssign = true",
    ),
    (
        "typescript/no-extraneous-class",
        "allowConstructorOnly = true\nallowEmpty = true\nallowWithDecorator = true",
    ),
];

pub(crate) struct Rule {
    pub(crate) group: &'static str,
    pub(crate) name: &'static str,
    pub(crate) level: &'static str,
    pub(crate) recommended: bool,
    pub(crate) domains: Vec<&'static str>,
    pub(crate) equal: Vec<&'static str>,
    pub(crate) typed: Option<&'static str>,
    pub(crate) within: Option<&'static str>,
    pub(crate) is_narrower: bool,
    pub(crate) is_syntax: bool,
    pub(crate) language: Option<&'static str>,
    pub(crate) also: Vec<&'static str>,
    pub(crate) native: Vec<&'static str>,
}

pub(crate) static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    rasp_biome_rules::TABLE
        .lines()
        .filter_map(Rule::read)
        .collect()
});

impl Rule {
    fn read(line: &'static str) -> Option<Self> {
        let mut words = line.split(' ');
        let (group, name) = words.next()?.split_once('/')?;
        let mut rule = Self {
            group,
            name,
            level: words.next()?,
            recommended: false,
            domains: Vec::new(),
            equal: Vec::new(),
            typed: None,
            within: None,
            is_narrower: false,
            is_syntax: false,
            language: None,
            also: Vec::new(),
            native: Vec::new(),
        };
        for word in words {
            match word.split_at_checked(1) {
                Some(("@", domain)) => rule.domains.push(domain),
                Some(("=", equal)) => rule.equal.push(equal),
                Some((">", narrower)) => {
                    rule.equal.push(narrower);
                    rule.is_narrower = true;
                }
                Some(("~", typed)) => rule.typed = Some(typed),
                Some(("<", wider)) => rule.within = Some(wider),
                Some(("!", _)) => rule.is_syntax = true,
                Some(("#", language)) => rule.language = Some(language),
                Some(("+", language)) => rule.also.push(language),
                Some(("$", native)) => rule.native.push(native),
                _ => rule.recommended = true,
            }
        }
        Some(rule)
    }

    pub(crate) fn named(name: &str) -> Option<&'static Self> {
        RULES.iter().find(|rule| rule.name == name)
    }
}

pub(crate) fn like_biome(rule: &str, level: &str) -> Value {
    let level = Value::String(level.to_owned());
    let options = OPTIONS_LIKE_BIOME.iter().find(|(name, _)| *name == rule);
    match options {
        Some((_, options)) if level.as_str() != Some("off") => {
            let mut table: Table = toml::from_str(options).unwrap_or_default();
            drop(table.insert("level".to_owned(), level));
            Value::Table(table)
        }
        _ => level,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::RULES;
    use crate::diagnostic::Severity;
    use crate::rules::CATALOG;

    #[test]
    fn strict_turns_on_the_rules_of_check_that_biome_has_on_by_default() {
        let wanted: BTreeSet<&str> = RULES
            .iter()
            .filter(|rule| rule.recommended && rule.group != "nursery")
            .flat_map(|rule| rule.native.iter().copied())
            .collect();
        let copied: BTreeSet<&str> = RULES
            .iter()
            .flat_map(|rule| rule.native.iter().copied())
            .collect();
        let on: BTreeSet<&str> = CATALOG
            .iter()
            .filter(|rule| copied.contains(rule.id) && rule.strict != Severity::Off)
            .map(|rule| rule.id)
            .collect();
        assert_eq!(on, wanted);
    }

    #[test]
    fn strict_has_the_levels_of_biome() {
        for rule in RULES
            .iter()
            .filter(|rule| rule.recommended && rule.group != "nursery")
        {
            for id in &rule.native {
                let meta = CATALOG.iter().find(|meta| meta.id == *id).unwrap();
                let wanted = if rule.level == "warn" || *id == "css-duplicate-properties" {
                    Severity::Warn
                } else {
                    Severity::Error
                };
                assert_eq!(meta.strict, wanted, "{id}");
            }
        }
    }

    #[test]
    fn the_guide_names_every_rule_that_only_biome_has_on_by_default() {
        let guide =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("site/src/data/guides/lint.ts");
        let guide = std::fs::read_to_string(guide).unwrap();
        let named: BTreeSet<&str> = guide
            .lines()
            .filter(|line| line.trim_start().starts_with("\"For "))
            .flat_map(|line| line.split('`').skip(1).step_by(2))
            .collect();
        let missing: BTreeSet<&str> = RULES
            .iter()
            .filter(|rule| rule.recommended && rule.group != "nursery")
            .filter(|rule| rule.equal.is_empty() && rule.native.is_empty())
            .filter(|rule| rule.within.is_none() && !rule.is_syntax)
            .filter(|rule| rule.language != Some("biome"))
            .map(|rule| rule.name)
            .collect();
        assert_eq!(named, missing);
    }
}
