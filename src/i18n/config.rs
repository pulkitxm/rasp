use std::borrow::Cow;
use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use crate::diagnostic::Severity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
pub(crate) enum KeyStyle {
    #[serde(rename = "camelCase")]
    Camel,
    #[serde(rename = "PascalCase")]
    Pascal,
    #[serde(rename = "snake_case")]
    Snake,
    #[serde(rename = "kebab-case")]
    Kebab,
    #[serde(rename = "SCREAMING_SNAKE_CASE")]
    Screaming,
}

impl KeyStyle {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Camel => "camelCase",
            Self::Pascal => "PascalCase",
            Self::Snake => "snake_case",
            Self::Kebab => "kebab-case",
            Self::Screaming => "SCREAMING_SNAKE_CASE",
        }
    }

    pub(crate) fn matches(self, segment: &str) -> bool {
        let mut chars = segment.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        let rest = chars.as_str();
        match self {
            Self::Camel => {
                first.is_ascii_lowercase() && rest.chars().all(|c| c.is_ascii_alphanumeric())
            }
            Self::Pascal => {
                first.is_ascii_uppercase() && rest.chars().all(|c| c.is_ascii_alphanumeric())
            }
            Self::Snake => {
                first.is_ascii_lowercase()
                    && rest
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            }
            Self::Kebab => {
                first.is_ascii_lowercase()
                    && rest
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            }
            Self::Screaming => {
                first.is_ascii_uppercase()
                    && rest
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            }
        }
    }

    pub(crate) fn render(self, words: &[String]) -> String {
        let cap = |w: &str| {
            let mut c = w.chars();
            c.next()
                .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        };
        match self {
            Self::Camel => words
                .iter()
                .enumerate()
                .map(|(i, w)| if i == 0 { w.clone() } else { cap(w) })
                .collect(),
            Self::Pascal => words.iter().map(|w| cap(w)).collect(),
            Self::Snake => words.join("_"),
            Self::Kebab => words.join("-"),
            Self::Screaming => words.join("_").to_ascii_uppercase(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Usage {
    #[serde(default = "yes")]
    pub(crate) enabled: bool,
    #[serde(default, deserialize_with = "crate::config::globs")]
    pub(crate) include: Vec<String>,
    #[serde(default)]
    pub(crate) functions: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_unused: Vec<String>,
}

impl Default for Usage {
    fn default() -> Self {
        Self {
            enabled: true,
            include: Vec::new(),
            functions: Vec::new(),
            ignore_unused: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Extract {
    pub(crate) function: Option<String>,
    #[serde(default)]
    pub(crate) attributes: Vec<String>,
    pub(crate) key_style: Option<KeyStyle>,
    #[serde(default, deserialize_with = "crate::config::globs")]
    pub(crate) ignore: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_text: Vec<String>,
    pub(crate) catalog: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct AgentDef {
    #[schemars(with = "Option<Vec<String>>")]
    pub(crate) command: Vec<String>,
    #[serde(default)]
    pub(crate) stdin: bool,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Translate {
    pub(crate) agent: Option<String>,
    #[serde(default)]
    pub(crate) glossary: BTreeMap<String, String>,
    pub(crate) glossary_file: Option<String>,
    pub(crate) instructions: Option<String>,
    pub(crate) batch_size: Option<std::num::NonZeroUsize>,
    #[serde(default)]
    pub(crate) agents: BTreeMap<String, AgentDef>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Prefix {
    #[default]
    Always,
    AsNeeded,
    Never,
}

impl Prefix {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::AsNeeded => "as-needed",
            Self::Never => "never",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SameSite {
    Lax,
    Strict,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum CookiePriority {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(
    deny_unknown_fields,
    rename_all(deserialize = "kebab-case", serialize = "camelCase")
)]
pub(crate) struct CookieOptions {
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) max_age: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) domain: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "SameSite")]
    pub(crate) same_site: Option<SameSite>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) secure: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) partitioned: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "CookiePriority")]
    pub(crate) priority: Option<CookiePriority>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum Pathname {
    Same(String),
    Translated(BTreeMap<String, String>),
}

impl JsonSchema for Pathname {
    fn schema_name() -> Cow<'static, str> {
        "Pathname".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": ["string", "object"], "additionalProperties": { "type": "string" } })
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(
    deny_unknown_fields,
    rename_all(deserialize = "kebab-case", serialize = "camelCase")
)]
pub(crate) struct Domain {
    #[serde(rename = "domain")]
    pub(crate) name: String,
    pub(crate) default_locale: String,
    pub(crate) locales: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Prefix")]
    pub(crate) prefix: Option<Prefix>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DetectFrom {
    Cookie,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub(crate) enum Detect {
    IsOn(bool),
    From(DetectFrom),
}

impl Default for Detect {
    fn default() -> Self {
        Self::IsOn(true)
    }
}

impl JsonSchema for Detect {
    fn schema_name() -> Cow<'static, str> {
        "Detect".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": ["boolean", "string"], "enum": [true, false, "cookie"] })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum UnknownLocale {
    #[default]
    Default,
    NotFound,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Cookie {
    IsUsed(bool),
    Named(String),
    Options(CookieOptions),
}

impl Default for Cookie {
    fn default() -> Self {
        Self::IsUsed(true)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum FormatValue {
    Switch(bool),
    Digits(i64),
    Name(String),
}

impl JsonSchema for FormatValue {
    fn schema_name() -> Cow<'static, str> {
        "FormatValue".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": ["boolean", "integer", "string"] })
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, JsonSchema)]
pub(crate) struct Formats(BTreeMap<String, BTreeMap<String, FormatValue>>);

#[cfg(feature = "js")]
impl Formats {
    pub(crate) fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum FormatKind {
    Number,
    DateTime,
    List,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Generate {
    pub(crate) output: Option<String>,
    #[serde(default = "yes")]
    pub(crate) strict: bool,
    #[serde(default = "yes")]
    pub(crate) file_namespaces: bool,
    pub(crate) segment: Option<String>,
    #[serde(default)]
    pub(crate) prefix: Prefix,
    #[serde(default)]
    pub(crate) prefixes: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) pathnames: BTreeMap<String, Pathname>,
    #[serde(default)]
    pub(crate) domains: Vec<Domain>,
    #[serde(default)]
    pub(crate) detect_locale: Detect,
    #[serde(default)]
    pub(crate) unknown_locale: UnknownLocale,
    #[serde(default)]
    pub(crate) cookie: Cookie,
    #[serde(default = "yes")]
    pub(crate) alternate_links: bool,
    pub(crate) time_zone: Option<String>,
    pub(crate) handlers: Option<String>,
    #[serde(default)]
    pub(crate) formats: BTreeMap<FormatKind, Formats>,
}

impl Default for Generate {
    fn default() -> Self {
        Self {
            output: None,
            strict: true,
            file_namespaces: true,
            segment: None,
            prefix: Prefix::Always,
            prefixes: BTreeMap::new(),
            pathnames: BTreeMap::new(),
            domains: Vec::new(),
            detect_locale: Detect::default(),
            unknown_locale: UnknownLocale::Default,
            cookie: Cookie::default(),
            alternate_links: true,
            time_zone: None,
            handlers: None,
            formats: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct I18nConfig {
    pub(crate) source: Option<String>,
    #[serde(default)]
    pub(crate) locales: Vec<String>,
    #[serde(default)]
    pub(crate) paths: Vec<String>,
    #[serde(default, deserialize_with = "crate::config::globs")]
    pub(crate) exclude: Vec<String>,
    pub(crate) key_separator: Option<String>,
    #[serde(default)]
    pub(crate) allow_untranslated: Vec<String>,
    #[serde(default)]
    pub(crate) allow_untranslated_keys: Vec<String>,
    pub(crate) key_style: Option<KeyStyle>,
    pub(crate) key_pattern: Option<String>,
    #[serde(default)]
    pub(crate) usage: Usage,
    #[serde(default)]
    pub(crate) rules: BTreeMap<String, Severity>,
    #[serde(default)]
    pub(crate) extract: Extract,
    #[serde(default)]
    pub(crate) translate: Translate,
    #[serde(default)]
    pub(crate) generate: Generate,
}

const fn yes() -> bool {
    true
}

impl I18nConfig {
    pub(crate) fn separator(&self) -> &str {
        self.key_separator.as_deref().unwrap_or(".")
    }
}
