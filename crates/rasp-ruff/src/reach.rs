use std::collections::BTreeSet;
use std::path::PathBuf;

use ruff_workspace::resolver::{ResolvedFile, match_exclusion};

use crate::discover::Resolver;

const ANY_FOLDER: &str = "\u{1}/\u{1}";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reach {
    pub ignores_like_git: bool,
    pub enters_git: bool,
    pub files: Vec<PathBuf>,
    pub modules: BTreeSet<PathBuf>,
    pub links: BTreeSet<PathBuf>,
    pub sources: BTreeSet<PathBuf>,
}

impl Reach {
    pub(crate) fn of(
        paths: &[Result<ResolvedFile, rasp_grep::ignore::Error>],
        resolver: &Resolver<'_>,
    ) -> Self {
        let root = std::env::current_dir().unwrap_or_default();
        let repositories = [root.join(".git"), root.join(ANY_FOLDER).join(".git")];
        let mut reach = Self {
            ignores_like_git: paths.iter().all(Result::is_ok),
            ..Self::default()
        };
        for settings in resolver.settings() {
            let rules = &settings.file_resolver;
            reach.ignores_like_git &= rules.respect_gitignore;
            let left_out = |git: &PathBuf| {
                [&rules.exclude, &rules.extend_exclude]
                    .into_iter()
                    .any(|excluded| match_exclusion(git, ".git", excluded))
            };
            reach.enters_git |= !repositories.iter().all(left_out);
            reach.sources.extend(settings.linter.src.iter().cloned());
        }
        reach.files = paths
            .iter()
            .flatten()
            .map(|file| file.path().to_path_buf())
            .collect();
        reach
    }
}
