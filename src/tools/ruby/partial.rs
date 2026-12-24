use std::path::{Path, PathBuf};
use std::process::Output;

use anyhow::Result;
use serde::Deserialize;

use super::{asks_for_a_server, bundle_hint, run};
use crate::diagnostic::Severity;
use crate::style::plural;

const SHIM: &str = include_str!("../rubocop_partial.rb");
const SYNTAX: &str = "Lint/Syntax";

pub(super) struct Partial {
    dir: tempfile::TempDir,
    script: PathBuf,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Why {
    missing: Missing,
    hint: String,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(super) struct Missing {
    #[serde(rename = "missing")]
    names: Vec<String>,
    gems: Vec<String>,
    outdated: Vec<String>,
    no_plugins: Vec<String>,
    clashes: Vec<String>,
    key: String,
    unlisted: Vec<String>,
    skipped: Vec<String>,
    syntax_only: bool,
    blockers: Vec<String>,
}

pub(super) fn lacks_a_gem(told: &str) -> bool {
    [
        "cannot load such file -- ",
        "Unable to find gem ",
        "Unable to activate ",
        "Failed to load plugin ",
        "unrecognized cop or department ",
        " been extracted to the ",
    ]
    .iter()
    .any(|reason| told.contains(reason))
}

#[derive(Clone, Copy)]
pub(super) enum Plugins {
    All,
    Installed,
}

impl Plugins {
    pub(super) fn partial(self) -> Result<Option<Partial>> {
        match self {
            Self::All => Ok(None),
            Self::Installed => Partial::new().map(Some),
        }
    }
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
        let cache = dunce::canonicalize(self.dir.path())?;
        let own_cache = Some(("RUBOCOP_CACHE_ROOT", cache.as_path()));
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

    pub(super) const fn severity(&self, told: Severity) -> Severity {
        if self.syntax_only {
            Severity::Warn
        } else {
            told
        }
    }

    pub(super) fn unformatted(&self) -> Option<String> {
        let unlisted = (!self.unlisted.is_empty()).then(|| {
            let names = listed(&self.unlisted);
            format!("the config sets cops of {names}{}", self.unlisted_remedy())
        });
        let blocked = (!self.blockers.is_empty()).then(|| {
            let names = listed(&self.blockers);
            let blocks = |gem: &str| {
                self.blockers
                    .iter()
                    .any(|name| name.replace('/', "-") == gem)
            };
            let gems = self.gems.iter().chain(&self.outdated);
            let gems = gems.chain(&self.no_plugins);
            let known = gems.filter(|gem| blocks(gem)).count() == self.blockers.len();
            let remedy = self.install(|gem| blocks(gem) || !known);
            format!("{names} did not load and can change the layout{remedy}")
        });
        let reasons: Vec<String> = unlisted.into_iter().chain(blocked).collect();
        (!reasons.is_empty()).then(|| reasons.join("; "))
    }

    pub(super) fn why(mut self, root: &Path) -> Why {
        self.blockers.clear();
        let hint = bundle_hint(root).map_or_default(|hint| format!(" ({hint})"));
        Why {
            missing: self,
            hint,
        }
    }

    pub(super) fn beside(&self) -> String {
        if self.names.is_empty() {
            return String::new();
        }
        let names = listed(&self.names);
        format!("; {names} did not load either{}", self.install(|_| true))
    }

    fn install(&self, wanted: impl Fn(&str) -> bool) -> String {
        let bundled = std::env::var_os("BUNDLE_GEMFILE").is_some();
        let chosen = |gems: &[String], separator| {
            let gems = gems.iter().map(String::as_str);
            let gems: Vec<&str> = gems.filter(|gem| wanted(gem)).collect();
            (!gems.is_empty()).then(|| gems.join(separator))
        };
        let absent = if bundled {
            chosen(&self.gems, ", ")
                .map(|gems| format!("; add {gems} to the Gemfile and run `bundle install`"))
        } else {
            chosen(&self.gems, " ").map(|gems| format!("; run `gem install {gems}`"))
        };
        let update = if bundled {
            "bundle update"
        } else {
            "gem update"
        };
        let outdated = chosen(&self.outdated, " ").map(|gems| {
            format!("; run `{update} {gems}`, because the installed version cannot be a plugin")
        });
        let required = chosen(&self.no_plugins, " and ").map(|gems| {
            format!("; list {gems} under `require` instead, because no plugin comes with it")
        });
        absent
            .into_iter()
            .chain(outdated)
            .chain(required)
            .chain(self.clashes.iter().map(|clash| format!("; {clash}")))
            .collect()
    }

    fn unlisted_remedy(&self) -> String {
        if self.unlisted.is_empty() {
            return String::new();
        }
        let names = listed(&self.unlisted);
        format!("; list {names} under `{}` in that config", self.key)
    }

    fn told(&self, files: usize) -> String {
        let names = listed(&self.names);
        let count = plural(files, "file");
        let (as_what, fully) = if self.outdated.is_empty() {
            ("", "")
        } else {
            (" as a plugin", "fully ")
        };
        let left = if self.syntax_only {
            format!("only the syntax of {count} was checked")
        } else {
            let whose = if self.names.len() > 1 { "their" } else { "its" };
            let were = if files == 1 { "was" } else { "were" };
            let others = self.skipped.join(", ");
            format!("{count} {were} not {fully}checked by {whose} cops or by {others}")
        };
        format!(
            "{names} did not load{as_what}, so {left}{}{}",
            self.install(|_| true),
            self.unlisted_remedy()
        )
    }
}

impl Why {
    pub(super) fn told(&self, files: usize) -> String {
        self.missing.told(files) + &self.hint
    }
}
