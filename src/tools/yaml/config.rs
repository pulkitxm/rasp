use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};

use crate::config::{Config, globs};
use crate::diagnostic::Severity;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct YamlLint {
    #[serde(default, deserialize_with = "globs")]
    pub(crate) exclude: Vec<String>,
    #[serde(default)]
    pub(crate) rules: Rules,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Setting<T> {
    level: Option<Severity>,
    pub(super) options: T,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct NoOptions;

impl<'de> Deserialize<'de> for NoOptions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let table = toml::Table::deserialize(deserializer)?;
        table.keys().next().map_or(Ok(Self), |key| {
            Err(D::Error::custom(format!(
                "unknown field `{key}`, this rule only takes a `level`"
            )))
        })
    }
}

impl JsonSchema for NoOptions {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "NoOptions".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "object", "additionalProperties": false })
    }
}

impl<'de, T: Default + DeserializeOwned> Deserialize<'de> for Setting<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut table = match toml::Value::deserialize(deserializer)? {
            toml::Value::Table(table) => table,
            level => {
                return Ok(Self {
                    level: Some(level.try_into().map_err(D::Error::custom)?),
                    options: T::default(),
                });
            }
        };
        let level = table.remove("level").map(toml::Value::try_into);
        Ok(Self {
            level: Some(
                level
                    .transpose()
                    .map_err(D::Error::custom)?
                    .unwrap_or(Severity::Error),
            ),
            options: table.try_into().map_err(D::Error::custom)?,
        })
    }
}

impl<T: JsonSchema> JsonSchema for Setting<T> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        format!("YamlRule{}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let level = generator.subschema_for::<Severity>();
        let mut table = T::json_schema(generator);
        let properties = table
            .ensure_object()
            .entry("properties")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(properties) = properties.as_object_mut() {
            drop(properties.insert("level".to_owned(), level.clone().to_value()));
        }
        json_schema!({ "anyOf": [level, table] })
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct DuplicateKeys {
    pub(super) merge_keys: bool,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct UnknownTags {
    pub(super) allow: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct EmptyLines {
    pub(super) max: usize,
    pub(super) max_start: usize,
    pub(super) max_end: usize,
}

impl Default for EmptyLines {
    fn default() -> Self {
        Self {
            max: 2,
            max_start: 0,
            max_end: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct LineLength {
    pub(super) max: usize,
    pub(super) allow_non_breakable_words: bool,
    pub(super) allow_non_breakable_inline_mappings: bool,
}

impl Default for LineLength {
    fn default() -> Self {
        Self {
            max: 80,
            allow_non_breakable_words: true,
            allow_non_breakable_inline_mappings: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LineEnd {
    #[default]
    Unix,
    Dos,
    Platform,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct NewLines {
    #[serde(rename = "type")]
    pub(super) end: LineEnd,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Marker {
    pub(super) present: bool,
}

impl Default for Marker {
    fn default() -> Self {
        Self { present: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Consistent {
    Consistent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected a number of spaces or `consistent`")]
pub(crate) enum Spaces {
    Number(usize),
    Consistent(Consistent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Loose {
    Whatever,
    Consistent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "expected true, false, `whatever` or `consistent`"
)]
pub(crate) enum Sequences {
    Indented(bool),
    Loose(Loose),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Indentation {
    pub(super) spaces: Spaces,
    pub(super) indent_sequences: Sequences,
}

impl Default for Indentation {
    fn default() -> Self {
        Self {
            spaces: Spaces::Consistent(Consistent::Consistent),
            indent_sequences: Sequences::Indented(true),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum NonEmpty {
    NonEmpty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected true, false or `non-empty`")]
pub(crate) enum Forbid {
    All(bool),
    NonEmpty(NonEmpty),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Brackets {
    pub(super) forbid: Forbid,
    pub(super) min_spaces_inside: usize,
    pub(super) max_spaces_inside: usize,
    pub(super) min_spaces_inside_empty: Option<usize>,
    pub(super) max_spaces_inside_empty: Option<usize>,
}

impl Default for Brackets {
    fn default() -> Self {
        Self {
            forbid: Forbid::All(false),
            min_spaces_inside: 0,
            max_spaces_inside: 0,
            min_spaces_inside_empty: None,
            max_spaces_inside_empty: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Colons {
    pub(super) max_spaces_before: usize,
    pub(super) max_spaces_after: usize,
}

impl Default for Colons {
    fn default() -> Self {
        Self {
            max_spaces_before: 0,
            max_spaces_after: 1,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Commas {
    pub(super) max_spaces_before: usize,
    pub(super) min_spaces_after: usize,
    pub(super) max_spaces_after: usize,
}

impl Default for Commas {
    fn default() -> Self {
        Self {
            max_spaces_before: 0,
            min_spaces_after: 1,
            max_spaces_after: 1,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Hyphens {
    pub(super) max_spaces_after: usize,
}

impl Default for Hyphens {
    fn default() -> Self {
        Self {
            max_spaces_after: 1,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Comments {
    pub(super) require_starting_space: bool,
    pub(super) ignore_shebangs: bool,
    pub(super) min_spaces_from_content: usize,
}

impl Default for Comments {
    fn default() -> Self {
        Self {
            require_starting_space: true,
            ignore_shebangs: true,
            min_spaces_from_content: 2,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Truthy {
    pub(super) allowed_values: Vec<String>,
    pub(super) check_keys: bool,
}

impl Default for Truthy {
    fn default() -> Self {
        Self {
            allowed_values: vec!["true".to_owned(), "false".to_owned()],
            check_keys: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct EmptyValues {
    pub(super) forbid_in_block_mappings: bool,
    pub(super) forbid_in_flow_mappings: bool,
    pub(super) forbid_in_block_sequences: bool,
}

impl Default for EmptyValues {
    fn default() -> Self {
        Self {
            forbid_in_block_mappings: true,
            forbid_in_flow_mappings: true,
            forbid_in_block_sequences: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct OctalValues {
    pub(super) forbid_implicit_octal: bool,
    pub(super) forbid_explicit_octal: bool,
}

impl Default for OctalValues {
    fn default() -> Self {
        Self {
            forbid_implicit_octal: true,
            forbid_explicit_octal: true,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each way to write a number is its own setting"
)]
pub(crate) struct FloatValues {
    pub(super) require_numeral_before_decimal: bool,
    pub(super) forbid_scientific_notation: bool,
    pub(super) forbid_nan: bool,
    pub(super) forbid_inf: bool,
}

macro_rules! rules {
    ($($field:ident: $options:ty = $id:literal, $default:ident;)*) => {
        #[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
        #[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
        pub(crate) struct Rules {
            $(pub(super) $field: Setting<$options>,)*
        }

        pub(crate) const IDS: &[&str] = &[$($id,)*];

        impl Rules {
            fn levels(&self) -> Vec<(&'static str, Option<Severity>, Severity)> {
                vec![$(($id, self.$field.level, Severity::$default),)*]
            }
        }
    };
}

rules! {
    syntax: NoOptions = "yaml/syntax", Error;
    duplicate_keys: DuplicateKeys = "yaml/duplicate-keys", Error;
    no_anchors: NoOptions = "yaml/no-anchors", Off;
    no_aliases: NoOptions = "yaml/no-aliases", Off;
    one_document: NoOptions = "yaml/one-document", Off;
    unknown_tags: UnknownTags = "yaml/unknown-tags", Off;
    unknown_directives: NoOptions = "yaml/unknown-directives", Off;
    braces: Brackets = "yaml/braces", Off;
    brackets: Brackets = "yaml/brackets", Off;
    colons: Colons = "yaml/colons", Off;
    commas: Commas = "yaml/commas", Off;
    comments: Comments = "yaml/comments", Off;
    comments_indentation: NoOptions = "yaml/comments-indentation", Off;
    document_end: Marker = "yaml/document-end", Off;
    document_start: Marker = "yaml/document-start", Off;
    empty_lines: EmptyLines = "yaml/empty-lines", Off;
    hyphens: Hyphens = "yaml/hyphens", Off;
    indentation: Indentation = "yaml/indentation", Off;
    line_length: LineLength = "yaml/line-length", Off;
    new_line_at_end_of_file: NoOptions = "yaml/new-line-at-end-of-file", Off;
    new_lines: NewLines = "yaml/new-lines", Off;
    trailing_spaces: NoOptions = "yaml/trailing-spaces", Off;
    truthy: Truthy = "yaml/truthy", Off;
    key_ordering: NoOptions = "yaml/key-ordering", Off;
    empty_values: EmptyValues = "yaml/empty-values", Off;
    octal_values: OctalValues = "yaml/octal-values", Off;
    float_values: FloatValues = "yaml/float-values", Off;
    duplicate_anchors: NoOptions = "yaml/duplicate-anchors", Off;
    unused_anchors: NoOptions = "yaml/unused-anchors", Off;
}

pub(crate) struct Chosen<'a> {
    pub(super) rules: &'a Rules,
    levels: BTreeMap<&'static str, Severity>,
}

impl<'a> Chosen<'a> {
    pub(crate) fn new(config: &'a Config) -> Self {
        let rules = &config.lint.yaml.rules;
        let level = |(id, set, default): (&'static str, Option<Severity>, Severity)| {
            let named = super::super::named(config, id).then_some(Severity::Error);
            let set = set.filter(|level| *level != Severity::Off || named.is_none());
            let level = set.or(named).unwrap_or(default);
            (level != Severity::Off).then_some((id, level))
        };
        Self {
            rules,
            levels: rules.levels().into_iter().filter_map(level).collect(),
        }
    }

    pub(super) fn level(&self, id: &str) -> Option<Severity> {
        self.levels.get(id).copied()
    }

    pub(crate) fn identity(&self) -> String {
        format!("{:?} {:?}", self.rules, self.levels)
    }
}

pub(crate) fn is_off_unless_named(config: &Config, id: &str) -> bool {
    let levels = config.lint.yaml.rules.levels();
    levels
        .into_iter()
        .any(|(known, set, default)| known == id && set.unwrap_or(default) == Severity::Off)
}
