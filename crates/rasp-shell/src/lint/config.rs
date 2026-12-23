use std::fmt;
use std::path::{Path, PathBuf};

use super::directive::{Directives, Silenced};
use super::reader::settings;
use super::sourced::Library;
use super::tree::Tree;
use super::{Finding, places};
use crate::ast::File;

pub const CONFIG_NAMES: [&str; 2] = [".shellcheckrc", "shellcheckrc"];

#[derive(Debug, Default, Clone)]
pub struct Config {
    pub(super) directives: Directives,
    pub(super) source: Option<String>,
    pub(super) folders: Vec<String>,
    found: Vec<Finding>,
}

pub type Source<'a> = &'a (dyn Fn(&Path) -> Option<String> + Sync);

#[derive(Default, Clone, Copy)]
pub struct LintOptions<'a> {
    pub config: Option<&'a Config>,
    pub source: Option<Source<'a>>,
    pub shell: Option<&'a str>,
}

impl fmt::Debug for LintOptions<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LintOptions")
            .field("config", &self.config)
            .field("shell", &self.shell)
            .finish_non_exhaustive()
    }
}

impl Config {
    #[must_use]
    pub fn read(text: &str) -> Self {
        let settings = settings(text);
        let empty = File::default();
        let mut found = places(
            &Tree::new(text, &empty, &Library::default()),
            settings.notes,
            0,
        );
        for finding in &mut found {
            finding.in_config = true;
        }
        Self {
            directives: settings.directives,
            source: settings.source,
            folders: settings.folders,
            found,
        }
    }

    #[must_use]
    pub fn external_sources(&self) -> bool {
        self.directives.external.unwrap_or_default()
    }

    #[must_use]
    pub fn is_ksh(&self) -> bool {
        self.directives.shell == Some(super::shell::Shell::Ksh)
    }

    #[must_use]
    pub fn candidates(script: &Path, home: Option<&Path>, settings: Option<&Path>) -> Vec<PathBuf> {
        let folders = script
            .parent()
            .into_iter()
            .flat_map(|folder| folder.ancestors());
        let near = folders.flat_map(|folder| CONFIG_NAMES.map(|name| folder.join(name)));
        let home = home.map(|folder| folder.join(CONFIG_NAMES[0]));
        let settings = settings.map(|folder| folder.join(CONFIG_NAMES[1]));
        near.chain(home).chain(settings).collect()
    }

    pub(super) fn findings(&self, script: &Directives, broken: bool) -> Vec<Finding> {
        let silenced = Silenced::new(script);
        let kept = |found: &&Finding| {
            !silenced.covers(found.code, usize::MAX - 1)
                && (!broken || !super::reader::UNREAD.contains(&found.code))
        };
        self.found.iter().filter(kept).cloned().collect()
    }
}
