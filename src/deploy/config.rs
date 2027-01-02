use std::collections::BTreeMap;

use anyhow::{Context as _, Result, bail};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::check;
use crate::config::one_or_many;
use crate::pipeline::config::Shell;
use crate::pipeline::graph::is_a_variable;

pub(crate) const ANY_BRANCH: &str = "*";
const LONGEST_CHECK: u64 = 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Recipe {
    CloudflareWorkers,
    CloudflarePages,
}

impl Recipe {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::CloudflareWorkers => "cloudflare-workers",
            Self::CloudflarePages => "cloudflare-pages",
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Check {
    pub(crate) url: String,
    #[serde(default = "success")]
    pub(crate) status: u16,
    pub(crate) text: Option<String>,
    #[serde(default = "minute")]
    pub(crate) timeout: u64,
}

const fn success() -> u16 {
    200
}

const fn minute() -> u64 {
    60
}

fn main_branch() -> String {
    "main".to_owned()
}

const fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Deployment {
    pub(crate) description: Option<String>,
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "crate::config::OneOrMany")]
    pub(crate) before: Vec<String>,
    pub(crate) recipe: Option<Recipe>,
    #[serde(default)]
    pub(crate) args: Vec<String>,
    pub(crate) run: Option<String>,
    pub(crate) shell: Option<Shell>,
    pub(crate) cwd: Option<String>,
    #[serde(default)]
    pub(crate) env: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "crate::config::OneOrMany")]
    pub(crate) env_file: Vec<String>,
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "crate::config::OneOrMany")]
    pub(crate) needs_env: Vec<String>,
    #[serde(default = "main_branch")]
    pub(crate) branch: String,
    #[serde(default = "yes")]
    pub(crate) clean: bool,
    pub(crate) check: Option<Check>,
    pub(crate) rollback: Option<String>,
    #[serde(default)]
    pub(crate) agents: bool,
}

impl Deployment {
    pub(crate) fn allows(&self, branch: &str) -> bool {
        self.branch == ANY_BRANCH || self.branch == branch
    }

    fn validate(&self) -> Result<()> {
        if self.recipe.is_some() == self.run.is_some() {
            bail!("needs either `recipe` or `run`, and not both");
        }
        let empty = [("run", &self.run), ("rollback", &self.rollback)]
            .into_iter()
            .find(|(_, script)| {
                let script = script.as_ref();
                script.is_some_and(|script| script.trim().is_empty())
            });
        if let Some((key, _)) = empty {
            bail!("has an empty `{key}`, so nothing would happen");
        }
        if self.recipe.is_none() && !self.args.is_empty() {
            bail!("sets `args` without a `recipe`; write them into `run`");
        }
        if self.recipe.is_some() && self.shell.is_some() {
            bail!("sets `shell` with a `recipe`; it belongs to `run`");
        }
        if self.args.iter().any(|arg| arg == "--dry-run") {
            bail!(
                "has `--dry-run` in `args`, so nothing would ever go out; look at the plan with `rasp deploy --dry-run`, and put `wrangler deploy --dry-run` into a task"
            );
        }
        if self.branch.trim().is_empty() {
            bail!("has an empty `branch`; name one, or \"*\" for every branch");
        }
        if let Some(bad) = self.needs_env.iter().find(|name| !is_a_variable(name)) {
            bail!("has `{bad}` in `needs_env`, which is not the name of a variable");
        }
        if let Some(wanted) = &self.check {
            check::address(&wanted.url).context("has a `check` that cannot work")?;
            if !(100..=599).contains(&wanted.status) {
                bail!(
                    "checks for the status {}, which no server sends",
                    wanted.status
                );
            }
            if !(1..=LONGEST_CHECK).contains(&wanted.timeout) {
                bail!("has a `check` whose `timeout` is not between 1 and {LONGEST_CHECK} seconds");
            }
        }
        Ok(())
    }
}

pub(crate) fn validate(deployments: &BTreeMap<String, Deployment>) -> Result<()> {
    let mut seen: BTreeMap<String, &String> = BTreeMap::new();
    for (name, deployment) in deployments {
        let is_plain = name.starts_with(|c: char| c.is_ascii_alphanumeric())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        if !is_plain {
            bail!("`[deploy.{name}]` needs a name of letters, digits, `-`, `_` and `.`");
        }
        if let Some(other) = seen.insert(name.to_ascii_lowercase(), name) {
            bail!("`[deploy.{other}]` and `[deploy.{name}]` differ only in upper and lower case");
        }
        deployment
            .validate()
            .with_context(|| format!("`[deploy.{name}]`"))?;
    }
    Ok(())
}
