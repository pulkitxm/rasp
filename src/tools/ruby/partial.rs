use std::path::{Path, PathBuf};
use std::process::Output;

use anyhow::Result;
use serde::Deserialize;

use super::{asks_for_a_server, bundle_hint, run};
use crate::style::plural;

const SHIM: &str = include_str!("../rubocop_partial.rb");
const SYNTAX: &str = "Lint/Syntax";

pub(super) struct Partial {
    dir: tempfile::TempDir,
    script: PathBuf,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Why {
    Missing { missing: Missing, hint: String },
    Failed(String),
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(super) struct Missing {
    #[serde(rename = "missing")]
    names: Vec<String>,
    gems: Vec<String>,
    key: String,
    unlisted: Vec<String>,
    skipped: Vec<String>,
    syntax_only: bool,
}

pub(super) fn lacks_a_gem(told: &str) -> bool {
    [
        "cannot load such file -- ",
        "Unable to find gem ",
        "Failed to load plugin ",
        "unrecognized cop or department ",
        " been extracted to the ",
    ]
    .iter()
    .any(|reason| told.contains(reason))
}

impl Partial {
    pub(super) fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let script = dir.path().join("partial.rb");
        std::fs::write(&script, SHIM)?;
        Ok(Self { dir, script })
    }

    pub(super) fn arguments(&self) -> [String; 2] {
        ["--require".to_owned(), self.script.display().to_string()]
    }

    pub(super) fn run(
        &self,
        args: &[String],
        root: &Path,
        limits: crate::child::Limits,
    ) -> Result<Output> {
        let mut all = self.arguments().to_vec();
        if asks_for_a_server(root) {
            all.push("--no-server".to_owned());
        }
        all.extend_from_slice(args);
        let own_cache = Some(("RUBOCOP_CACHE_ROOT", self.dir.path()));
        run(&all, None, root, own_cache, limits)
    }

    pub(super) fn missing(&self) -> Option<Missing> {
        let text = std::fs::read(self.dir.path().join("missing")).ok()?;
        serde_json::from_slice(&text).ok()
    }
}

fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [name] => name.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl Missing {
    pub(super) fn checked(&self, cop: &str) -> bool {
        cop == SYNTAX || !(self.syntax_only || self.skipped.iter().any(|skipped| skipped == cop))
    }

    pub(super) fn keeps_layout(&self) -> bool {
        let layout = |cop: &String| cop.starts_with("Layout/");
        self.unlisted.is_empty() && !self.syntax_only && !self.skipped.iter().any(layout)
    }

    pub(super) fn unformatted(&self) -> Option<String> {
        self.unlisted.is_empty().then(|| {
            format!(
                "{} did not load and can change the layout{}",
                listed(&self.names),
                self.remedy()
            )
        })
    }

    pub(super) fn why(self, root: &Path) -> Why {
        let hint = bundle_hint(root).map_or_default(|hint| format!(" ({hint})"));
        Why::Missing {
            missing: self,
            hint,
        }
    }

    fn remedy(&self) -> String {
        let install = if self.gems.is_empty() {
            String::new()
        } else {
            format!("; run `gem install {}`", self.gems.join(" "))
        };
        let list = if self.unlisted.is_empty() {
            String::new()
        } else {
            let names = listed(&self.unlisted);
            format!("; list {names} under `{}` in that config", self.key)
        };
        install + &list
    }

    fn told(&self, files: usize) -> String {
        let names = listed(&self.names);
        let count = plural(files, "file");
        let left = if self.syntax_only {
            format!("only the syntax of {count} was checked")
        } else {
            let whose = if self.names.len() > 1 { "their" } else { "its" };
            let were = if files == 1 { "was" } else { "were" };
            let others = self.skipped.join(", ");
            format!("{count} {were} not checked by {whose} cops or by {others}")
        };
        format!("{names} did not load, so {left}{}", self.remedy())
    }
}

impl Why {
    pub(super) fn told(&self, files: usize) -> String {
        match self {
            Self::Missing { missing, hint } => missing.told(files) + hint,
            Self::Failed(reason) => {
                format!("{reason}; {} not checked", plural(files, "file"))
            }
        }
    }
}
