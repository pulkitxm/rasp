use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use twox_hash::XxHash3_128;

use super::SettingsKeys;
use super::managed::Tool;
use super::tool_key::Key;
use super::{Found, Linter, docker, links, shell};
use crate::cache::{Lookup, Pending, ResultCache};

struct Policy {
    tools: Vec<&'static Tool>,
    configs: &'static [&'static str],
    home_configs: &'static [&'static str],
    env_prefixes: &'static [&'static str],
    whole_run: bool,
}

fn policy(linter: Linter) -> Option<Policy> {
    match linter {
        Linter::Shellcheck => Some(Policy {
            tools: vec![&shell::SHELLCHECK],
            configs: &[".shellcheckrc", "shellcheckrc", ".editorconfig"],
            home_configs: &[
                ".shellcheckrc",
                ".config/shellcheckrc",
                ".config/editorconfig.ini",
            ],
            env_prefixes: &["SHELLCHECK_"],
            whole_run: true,
        }),
        Linter::Hadolint => Some(Policy {
            tools: vec![&shell::SHELLCHECK],
            configs: &[],
            home_configs: &[],
            env_prefixes: &["HADOLINT_", "SHELLCHECK_"],
            whole_run: false,
        }),
        Linter::Ktlint => Some(Policy {
            tools: Vec::new(),
            configs: &[".editorconfig"],
            home_configs: &[],
            env_prefixes: &[],
            whole_run: false,
        }),
        Linter::Actionlint => Some(Policy {
            tools: vec![&shell::SHELLCHECK],
            configs: &[".github/actionlint.yaml", ".github/actionlint.yml"],
            home_configs: &[],
            env_prefixes: &["SHELLCHECK_"],
            whole_run: false,
        }),
        Linter::Lychee => Some(Policy {
            tools: vec![&links::LYCHEE],
            configs: &["lychee.toml", ".lycheeignore"],
            home_configs: &[],
            env_prefixes: &["LYCHEE_"],
            whole_run: false,
        }),
        #[cfg(feature = "sql")]
        Linter::Sqruff => Some(Policy {
            tools: Vec::new(),
            configs: &[],
            home_configs: &[],
            env_prefixes: &[],
            whole_run: false,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum State {
    Missing,
    Dir,
    File,
    Content(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Dependency {
    path: PathBuf,
    content: bool,
    state: State,
}

impl State {
    fn of(bytes: &[u8]) -> Self {
        Self::Content(format!("{:x}", XxHash3_128::oneshot(bytes)))
    }
}

impl Dependency {
    pub(crate) fn read(path: PathBuf, bytes: &[u8]) -> Self {
        Self {
            path,
            content: true,
            state: State::of(bytes),
        }
    }

    pub(crate) fn unread(path: PathBuf) -> Self {
        let mut seen = Self::observe(path, true);
        if matches!(seen.state, State::Content(_)) {
            seen.state = State::Missing;
        }
        seen
    }

    pub(crate) fn observe(path: PathBuf, content: bool) -> Self {
        let state = match std::fs::metadata(&path) {
            Err(_) => State::Missing,
            Ok(meta) if meta.is_dir() => State::Dir,
            Ok(meta) if content && meta.is_file() => {
                std::fs::read(&path).map_or(State::Missing, |bytes| State::of(&bytes))
            }
            Ok(_) => State::File,
        };
        Self {
            path,
            content,
            state,
        }
    }

    fn holds(&self) -> bool {
        Self::observe(self.path.clone(), self.content).state == self.state
    }
}

#[derive(Default)]
pub(crate) struct Linted {
    pub(crate) found: Vec<Found>,
    pub(crate) deps: BTreeMap<String, Vec<Dependency>>,
    pub(crate) failed: Vec<super::FileFailure>,
    pub(crate) skipped: Vec<crate::skipped::Skipped>,
    pub(crate) unlinted: Vec<String>,
    pub(crate) absent: Vec<super::missing::Absent>,
    pub(crate) unusable: Vec<super::Unusable>,
    pub(crate) lasting: BTreeSet<String>,
    pub(crate) settings: BTreeMap<String, u128>,
    pub(crate) refused: Vec<crate::fmt::discover::ConfigError>,
    pub(crate) uncacheable: BTreeSet<String>,
    pub(crate) unchecked: Option<anyhow::Error>,
}

impl Linted {
    pub(crate) fn append(&mut self, other: Self) {
        self.found.extend(other.found);
        self.deps.extend(other.deps);
        self.failed.extend(other.failed);
        self.skipped.extend(other.skipped);
        self.unlinted.extend(other.unlinted);
        self.absent.extend(other.absent);
        self.unusable.extend(other.unusable);
        self.lasting.extend(other.lasting);
        self.settings.extend(other.settings);
        self.uncacheable.extend(other.uncacheable);
        self.refused.extend(other.refused);
        self.unchecked = self.unchecked.take().or(other.unchecked);
    }

    pub(crate) fn fail(
        &mut self,
        tool: &'static str,
        name: &str,
        rels: &[String],
        error: &anyhow::Error,
    ) {
        self.failed.push(super::FileFailure::new(tool, name, error));
        self.unlinted.extend_from_slice(rels);
    }
}

impl From<Vec<Found>> for Linted {
    fn from(found: Vec<Found>) -> Self {
        Self {
            found,
            ..Self::default()
        }
    }
}

#[derive(Deserialize)]
struct Cached {
    found: Vec<Found>,
    deps: Vec<Dependency>,
    #[serde(default)]
    failed: Option<String>,
}

#[derive(Serialize)]
struct CachedRef<'a> {
    found: Vec<&'a Found>,
    deps: &'a [Dependency],
    #[serde(skip_serializing_if = "Option::is_none")]
    failed: Option<&'a str>,
}

pub(crate) struct Prepared {
    pub(crate) hits: Vec<Found>,
    pub(crate) failed: Vec<super::FileFailure>,
    pub(crate) misses: Vec<PathBuf>,
    pending: Vec<(String, PathBuf, Pending)>,
    known: BTreeSet<String>,
    results: Option<ResultCache>,
    settings: SettingsKeys,
}

impl Prepared {
    pub(crate) fn uncached(files: Vec<PathBuf>) -> Self {
        Self {
            hits: Vec::new(),
            failed: Vec::new(),
            misses: files,
            pending: Vec::new(),
            known: BTreeSet::new(),
            results: None,
            settings: SettingsKeys::default(),
        }
    }

    pub(crate) const fn caching(&self) -> bool {
        self.results.is_some()
    }

    pub(crate) fn finish(self, fresh: &Linted) {
        let Some(results) = self.results else {
            return;
        };
        let is_of_one_file = |failure: &super::FileFailure| self.known.contains(&failure.path);
        if !fresh.failed.iter().all(is_of_one_file) {
            return;
        }
        let mut by_path: BTreeMap<String, Vec<&Found>> = self
            .pending
            .iter()
            .map(|(rel, ..)| (rel.clone(), Vec::new()))
            .collect();
        for item in &fresh.found {
            if !self.known.contains(&item.path) {
                return;
            }
            if let Some(slot) = by_path.get_mut(&item.path) {
                slot.push(item);
            }
        }
        let is_left_out = |rel: &String| {
            fresh.unlinted.contains(rel)
                || fresh.uncacheable.contains(rel)
                || fresh.skipped.iter().any(|file| file.path == *rel)
        };
        for (rel, file, pending) in self.pending {
            let failure = fresh
                .failed
                .iter()
                .find(|failure| Path::new(&rel).starts_with(&failure.path));
            if failure.is_some_and(|failure| failure.path != rel || !fresh.lasting.contains(&rel))
                || is_left_out(&rel)
            {
                continue;
            }
            let failed = failure.map(|failure| failure.reason.as_str());
            let found = by_path.remove(&rel).unwrap_or_default();
            let deps = fresh.deps.get(&rel).map_or(&[][..], Vec::as_slice);
            let used = fresh.settings.get(&rel).copied().unwrap_or(0);
            if self.settings.of(&file) == Some(used) {
                results.store_unchanged(
                    &file,
                    pending,
                    &CachedRef {
                        found,
                        deps,
                        failed,
                    },
                );
            }
        }
        drop(results.save());
    }
}

pub(crate) fn prepare(
    root: &Path,
    linter: Linter,
    files: Vec<PathBuf>,
    settings: &str,
) -> Prepared {
    if crate::cache::disabled() {
        return Prepared::uncached(files);
    }
    let Some(policy) = policy(linter) else {
        return Prepared::uncached(files);
    };
    let Some(namespace) = namespace(root, linter, &policy, &files, settings) else {
        return Prepared::uncached(files);
    };
    let results = ResultCache::open(root, &format!("lint-{}", linter.tool()), namespace);
    if !results.enabled() {
        return Prepared::uncached(files);
    }
    look_up(root, linter.tool(), files, results, policy.whole_run)
}

fn look_up(
    root: &Path,
    tool: &'static str,
    files: Vec<PathBuf>,
    results: ResultCache,
    whole_run: bool,
) -> Prepared {
    let mut hits = Vec::new();
    let mut failed = Vec::new();
    let mut misses = Vec::new();
    let mut pending = Vec::new();
    let mut known = BTreeSet::new();
    let keys = SettingsKeys::default();
    for file in &files {
        let rel = crate::engine::relative(root, file);
        _ = known.insert(rel.clone());
        let Some(settings) = keys
            .of(file)
            .filter(|_| !rel.contains(char::REPLACEMENT_CHARACTER))
        else {
            misses.push(file.clone());
            continue;
        };
        match results.lookup(file, (&rel, settings), |cached: &Cached| {
            cached.deps.iter().all(Dependency::holds)
        }) {
            Lookup::Hit(cached) => {
                hits.extend(cached.found);
                failed.extend(cached.failed.map(|reason| super::FileFailure {
                    tool,
                    path: rel,
                    reason,
                }));
            }
            Lookup::Miss(Some(mut miss)) => {
                miss.release_bytes();
                pending.push((rel, file.clone(), miss));
                misses.push(file.clone());
            }
            Lookup::Miss(None) => misses.push(file.clone()),
        }
    }
    if whole_run && !misses.is_empty() {
        hits.clear();
        failed.clear();
        misses = files;
    }
    Prepared {
        hits,
        failed,
        misses,
        pending,
        known,
        results: Some(results),
        settings: keys,
    }
}

fn namespace(
    root: &Path,
    linter: Linter,
    policy: &Policy,
    files: &[PathBuf],
    settings: &str,
) -> Option<u128> {
    let mut key = Key::new(settings.to_owned());
    for tool in &policy.tools {
        key.tool(tool)?;
    }
    key.ancestors(files, policy.configs)?;
    key.home(policy.home_configs);
    if policy.whole_run {
        key.files(files.iter().cloned());
    }
    if linter == Linter::Hadolint {
        key.files(docker::config_file(root));
    }
    key.env(policy.env_prefixes);
    key.finish(&format!("lint-{}", linter.tool()), reads_outside_inputs)
}

fn reads_outside_inputs(path: &Path, bytes: &[u8]) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with("shellcheckrc") || name.contains("editorconfig"))
        && String::from_utf8_lossy(bytes).contains("external-sources")
}

#[cfg(all(test, feature = "sql"))]
mod tests {
    use std::path::Path;

    use super::{Prepared, ResultCache, look_up};
    use crate::tools::Linter;

    fn prepared(root: &Path) -> Prepared {
        let results = ResultCache::at(root.join("cache"), 1);
        look_up(
            root,
            Linter::Sqruff.tool(),
            vec![root.join("a.sql")],
            results,
            false,
        )
    }

    #[test]
    fn findings_under_settings_that_were_there_for_a_moment_are_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let settings = root.join(".sqruff");
        let own = "[sqruff]\nmax_line_length = 80\n";
        let other = "[sqruff]\nmax_line_length = 90\n";
        std::fs::write(root.join("a.sql"), "SELECT a FROM b;\n").unwrap();
        for (used, unknown) in [(other, 1), (own, 0)] {
            std::fs::write(&settings, own).unwrap();
            let run = prepared(root);
            assert_eq!(run.misses.len(), 1);
            std::fs::write(&settings, used).unwrap();
            let fresh = crate::tools::sql::lint(root, &run.misses).unwrap();
            std::fs::write(&settings, own).unwrap();
            run.finish(&fresh);
            assert_eq!(prepared(root).misses.len(), unknown);
        }
    }
}
