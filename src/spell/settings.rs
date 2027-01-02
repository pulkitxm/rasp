use std::collections::BTreeMap;

use anyhow::{Context as _, Result, bail};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::config::globs;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(rename = "SpellLocale")]
pub(crate) enum Locale {
    En,
    EnUs,
    EnGb,
    EnCa,
    EnAu,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Spell")]
pub(crate) struct Settings {
    #[serde(default)]
    pub(crate) strict: bool,
    pub(crate) locale: Option<Locale>,
    #[serde(default)]
    pub(crate) words: Vec<String>,
    #[serde(default)]
    pub(crate) identifiers: Vec<String>,
    #[serde(default)]
    pub(crate) corrections: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) identifier_corrections: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) ignore_patterns: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_word_patterns: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_identifier_patterns: Vec<String>,
    pub(crate) check_text: Option<bool>,
    pub(crate) check_file_names: Option<bool>,
    pub(crate) check_binary: Option<bool>,
    pub(crate) unicode: Option<bool>,
    #[serde(default, deserialize_with = "globs")]
    pub(crate) exclude: Vec<String>,
    pub(crate) hidden: Option<bool>,
    pub(crate) no_ignore: Option<bool>,
    pub(crate) no_ignore_parent: Option<bool>,
    pub(crate) no_ignore_dot: Option<bool>,
    pub(crate) no_ignore_vcs: Option<bool>,
    #[serde(default)]
    pub(crate) types: BTreeMap<String, FileType>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SpellFileType")]
pub(crate) struct FileType {
    #[serde(default, deserialize_with = "globs")]
    pub(crate) files: Vec<String>,
    pub(crate) locale: Option<Locale>,
    #[serde(default)]
    pub(crate) words: Vec<String>,
    #[serde(default)]
    pub(crate) identifiers: Vec<String>,
    #[serde(default)]
    pub(crate) corrections: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) identifier_corrections: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) ignore_patterns: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_word_patterns: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_identifier_patterns: Vec<String>,
    pub(crate) check_text: Option<bool>,
    pub(crate) check_file_names: Option<bool>,
    pub(crate) check_binary: Option<bool>,
    pub(crate) unicode: Option<bool>,
}

impl Settings {
    pub(crate) fn everywhere(&self) -> FileType {
        FileType {
            files: Vec::new(),
            locale: self.locale,
            words: self.words.clone(),
            identifiers: self.identifiers.clone(),
            corrections: self.corrections.clone(),
            identifier_corrections: self.identifier_corrections.clone(),
            ignore_patterns: self.ignore_patterns.clone(),
            ignore_word_patterns: self.ignore_word_patterns.clone(),
            ignore_identifier_patterns: self.ignore_identifier_patterns.clone(),
            check_text: self.check_text,
            check_file_names: self.check_file_names,
            check_binary: self.check_binary,
            unicode: self.unicode,
        }
    }

    pub(crate) fn sets_more_than_strict(&self) -> bool {
        let walk = [
            self.hidden,
            self.no_ignore,
            self.no_ignore_parent,
            self.no_ignore_dot,
            self.no_ignore_vcs,
        ];
        !self.exclude.is_empty()
            || !self.types.is_empty()
            || walk.iter().any(Option::is_some)
            || self.everywhere().sets_something()
    }

    pub(crate) fn validate(&self) -> Result<()> {
        self.everywhere().validate("spell")?;
        for (name, file_type) in &self.types {
            file_type.validate(&format!("spell.types.{name}"))?;
        }
        Ok(())
    }
}

pub(crate) fn needs_a_folder(glob: &str) -> bool {
    let mut name = glob;
    while let Some(rest) = name.strip_prefix("**/") {
        name = rest;
    }
    let mut open = 0_u32;
    name.chars().any(|sign| {
        match sign {
            '{' | '[' => open += 1,
            '}' | ']' => open = open.saturating_sub(1),
            _ => {}
        }
        sign == '/' && open == 0
    })
}

impl FileType {
    fn sets_something(&self) -> bool {
        let lists = [
            &self.words,
            &self.identifiers,
            &self.ignore_patterns,
            &self.ignore_word_patterns,
            &self.ignore_identifier_patterns,
        ];
        let switches = [
            self.check_text,
            self.check_file_names,
            self.check_binary,
            self.unicode,
        ];
        self.locale.is_some()
            || lists.iter().any(|list| !list.is_empty())
            || !self.corrections.is_empty()
            || !self.identifier_corrections.is_empty()
            || switches.iter().any(Option::is_some)
    }

    fn validate(&self, place: &str) -> Result<()> {
        if let Some(glob) = self.files.iter().find(|glob| needs_a_folder(glob)) {
            bail!(
                "`files` in [{place}] matches the names of files, so `{glob}` with a `/` never matches"
            );
        }
        for (key, patterns) in [
            ("ignore_patterns", &self.ignore_patterns),
            ("ignore_word_patterns", &self.ignore_word_patterns),
            (
                "ignore_identifier_patterns",
                &self.ignore_identifier_patterns,
            ),
        ] {
            for pattern in patterns {
                drop(
                    regex::Regex::new(pattern)
                        .with_context(|| format!("invalid pattern in {key} in [{place}]"))?,
                );
            }
        }
        Ok(())
    }
}
