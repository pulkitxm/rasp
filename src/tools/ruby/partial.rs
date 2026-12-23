use std::path::{Path, PathBuf};
use std::process::Output;

use anyhow::Result;
use serde::Deserialize;

use super::{asks_for_a_server, bundle_hint, run};

const SHIM: &str = include_str!("../rubocop_partial.rb");
const SYNTAX: &str = "Lint/Syntax";

pub(super) struct Partial {
    dir: tempfile::TempDir,
    script: PathBuf,
}

#[derive(Deserialize)]
pub(super) struct Missing {
    missing: Vec<String>,
    skipped: Vec<String>,
    syntax_only: bool,
}

pub(super) fn lacks_a_gem(output: &Output) -> bool {
    let stderr = String::from_utf8_lossy(&output.stderr);
    [
        "cannot load such file -- ",
        "Unable to find gem ",
        "Failed to load plugin ",
    ]
    .iter()
    .any(|reason| stderr.contains(reason))
}

impl Partial {
    pub(super) fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let script = dir.path().join("partial.rb");
        std::fs::write(&script, SHIM)?;
        Ok(Self { dir, script })
    }

    pub(super) fn run(
        &self,
        args: &[String],
        root: &Path,
        limits: crate::child::Limits,
    ) -> Result<Output> {
        let mut all = vec!["--require".to_owned(), self.script.display().to_string()];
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

    pub(super) fn reason(&self, root: &Path) -> String {
        let (files, gems): (Vec<String>, Vec<String>) = self
            .missing
            .iter()
            .cloned()
            .partition(|name| name.starts_with('.'));
        let mut reason = format!("{} did not load, so ", listed(&self.missing));
        reason.push_str(&if self.syntax_only {
            "only the syntax of Ruby files was checked".to_owned()
        } else {
            format!("neither its cops nor {} ran", self.skipped.join(", "))
        });
        if files.is_empty() || !gems.is_empty() {
            let gems: Vec<String> = gems.iter().map(|gem| gem.replace('/', "-")).collect();
            reason.push_str(&format!("; run `gem install {}`", gems.join(" ")));
        }
        if let Some(hint) = bundle_hint(root) {
            reason.push_str(&format!(" ({hint})"));
        }
        reason
    }
}
