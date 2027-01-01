use std::collections::BTreeMap;

use anyhow::{Result, bail};
use schemars::JsonSchema;
use serde::Deserialize;

use super::report::Kind;
use crate::config::globs;
use crate::diagnostic::Severity;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    #[serde(default, deserialize_with = "some_globs")]
    pub(crate) entry: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some_globs")]
    pub(crate) project: Option<Vec<String>>,
    #[serde(default, deserialize_with = "globs")]
    pub(crate) ignore: Vec<String>,
    #[serde(default, deserialize_with = "globs")]
    pub(crate) ignore_files: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_dependencies: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_binaries: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_unresolved: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_members: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_used_in_file: Option<UsedInFile>,
    #[serde(default)]
    pub(crate) ignore_issues: BTreeMap<String, Vec<Kind>>,
    #[serde(default, deserialize_with = "globs")]
    pub(crate) ignore_workspaces: Vec<String>,
    #[serde(default)]
    pub(crate) include_entry_exports: Option<bool>,
    #[serde(default)]
    pub(crate) include: Vec<Kind>,
    #[serde(default)]
    pub(crate) exclude: Vec<Kind>,
    #[serde(default)]
    pub(crate) rules: BTreeMap<Kind, Severity>,
    #[serde(default)]
    pub(crate) paths: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub(crate) plugins: BTreeMap<String, Plugin>,
    #[serde(default)]
    pub(crate) workspaces: BTreeMap<String, Workspace>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Workspace {
    #[serde(default, deserialize_with = "some_globs")]
    pub(crate) entry: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some_globs")]
    pub(crate) project: Option<Vec<String>>,
    #[serde(default, deserialize_with = "globs")]
    pub(crate) ignore: Vec<String>,
    #[serde(default, deserialize_with = "globs")]
    pub(crate) ignore_files: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_dependencies: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_binaries: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_unresolved: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_members: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_used_in_file: Option<UsedInFile>,
    #[serde(default)]
    pub(crate) ignore_issues: BTreeMap<String, Vec<Kind>>,
    #[serde(default)]
    pub(crate) include_entry_exports: Option<bool>,
    #[serde(default)]
    pub(crate) paths: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub(crate) plugins: BTreeMap<String, Plugin>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "expected true, false or a list of export kinds, such as [\"type\", \"interface\"]"
)]
pub(crate) enum UsedInFile {
    Every(bool),
    Kinds(Vec<ExportKind>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ExportKind {
    Class,
    Enum,
    Function,
    Interface,
    Member,
    Type,
    Variable,
}

impl ExportKind {
    pub(crate) const ALL: [Self; 7] = [
        Self::Class,
        Self::Enum,
        Self::Function,
        Self::Interface,
        Self::Member,
        Self::Type,
        Self::Variable,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Enum => "enum",
            Self::Function => "function",
            Self::Interface => "interface",
            Self::Member => "member",
            Self::Type => "type",
            Self::Variable => "variable",
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "expected true, false, a list of config files, or a table with `config`, `entry` and `project`"
)]
pub(crate) enum Plugin {
    On(bool),
    Config(Vec<String>),
    Files(PluginFiles),
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PluginFiles {
    pub(crate) config: Option<Vec<String>>,
    pub(crate) entry: Option<Vec<String>>,
    pub(crate) project: Option<Vec<String>>,
}

fn some_globs<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error> {
    globs(deserializer).map(Some)
}

impl Settings {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.workspaces.contains_key(".") {
            bail!(
                "`[deadcode.workspaces.\".\"]` is the project itself; put its settings directly under [deadcode]"
            );
        }
        check_plugins(&self.plugins, "deadcode.plugins")?;
        for (name, workspace) in &self.workspaces {
            check_plugins(
                &workspace.plugins,
                &format!("deadcode.workspaces.\"{name}\".plugins"),
            )?;
        }
        Ok(())
    }
}

#[cfg(feature = "js")]
fn check_plugins(plugins: &BTreeMap<String, Plugin>, place: &str) -> Result<()> {
    if plugins.is_empty() {
        return Ok(());
    }
    let known = super::js::plugin_names();
    for name in plugins.keys() {
        if !known.contains(&name.as_str()) {
            let hint = crate::rules::closest(name, &known);
            bail!("unknown plugin `{name}` in [{place}]{hint}");
        }
    }
    Ok(())
}

#[cfg(not(feature = "js"))]
const fn check_plugins(_: &BTreeMap<String, Plugin>, _: &str) -> Result<()> {
    Ok(())
}
