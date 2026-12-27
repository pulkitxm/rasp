use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::SystemTime;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use twox_hash::XxHash3_128;

use super::SettingsKeys;
use super::managed::Tool;
use super::tool_key::{Key, contents};
use super::{Found, Linter, docker, java_inputs, kotlin, links, shell, shell_links};
use crate::cache::{Lookup, Mark, Pending, ResultCache, changed_since, mark};

struct Policy {
    tools: Vec<&'static Tool>,
    java: bool,
    configs: &'static [&'static str],
    home_configs: &'static [&'static str],
    env_prefixes: &'static [&'static str],
    whole_run: bool,
}

fn policy(linter: Linter) -> Option<Policy> {
    match linter {
        Linter::Shellcheck => Some(Policy {
            tools: vec![&shell::SHELLCHECK],
            java: false,
            configs: &[".shellcheckrc", "shellcheckrc", ".editorconfig"],
            home_configs: &[
                ".shellcheckrc",
                ".config/shellcheckrc",
                ".config/editorconfig.ini",
            ],
            env_prefixes: &["SHELLCHECK_"],
            whole_run: true,
        }),
        Linter::Scripts => Some(Policy {
            tools: vec![&shell::SHELLCHECK],
            java: false,
            configs: &[
                ".shellcheckrc",
                "shellcheckrc",
                ".editorconfig",
                ".npmrc",
                "pnpm-workspace.yaml",
            ],
            home_configs: &[
                ".shellcheckrc",
                ".config/shellcheckrc",
                ".config/editorconfig.ini",
            ],
            env_prefixes: &["SHELLCHECK_"],
            whole_run: false,
        }),
        Linter::Hadolint => Some(Policy {
            tools: vec![&shell::SHELLCHECK],
            java: false,
            configs: &[],
            home_configs: &[],
            env_prefixes: &["HADOLINT_", "SHELLCHECK_"],
            whole_run: false,
        }),
        Linter::Ktlint => Some(Policy {
            tools: vec![&kotlin::KTLINT],
            java: true,
            configs: &[".editorconfig"],
            home_configs: &[],
            env_prefixes: &["KTLINT_"],
            whole_run: false,
        }),
        Linter::Java => Some(Policy {
            tools: Vec::new(),
            java: true,
            configs: &[],
            home_configs: &[],
            env_prefixes: &["LANG", "LC_"],
            whole_run: false,
        }),
        Linter::Actionlint => Some(Policy {
            tools: vec![&shell::SHELLCHECK],
            java: false,
            configs: &[".github/actionlint.yaml", ".github/actionlint.yml"],
            home_configs: &[],
            env_prefixes: &["SHELLCHECK_"],
            whole_run: false,
        }),
        Linter::Lychee => Some(Policy {
            tools: vec![&links::LYCHEE],
            java: false,
            configs: &["lychee.toml", ".lycheeignore"],
            home_configs: &[],
            env_prefixes: &["LYCHEE_"],
            whole_run: false,
        }),
        #[cfg(feature = "sql")]
        Linter::Sqruff => Some(Policy {
            tools: Vec::new(),
            java: false,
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
    Unsure,
    Real(PathBuf),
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
                contents(&path).map_or(State::Missing, |bytes| State::of(&bytes))
            }
            Ok(_) => State::File,
        };
        Self {
            path,
            content,
            state,
        }
    }

    pub(crate) fn linted(
        path: PathBuf,
        content: bool,
        found: Option<bool>,
        at: SystemTime,
    ) -> Self {
        let mut seen = Self::observe(path, content);
        let is_there = seen.state != State::Missing;
        if found.is_some_and(|found| found != is_there)
            || (content && is_there && changed_since(&seen.path, at))
        {
            seen.state = State::Unsure;
        }
        seen
    }

    pub(crate) fn real(path: PathBuf) -> Self {
        let state = std::fs::canonicalize(&path).map_or(State::Missing, State::Real);
        Self {
            path,
            content: false,
            state,
        }
    }

    pub(crate) const fn unknown() -> Self {
        Self {
            path: PathBuf::new(),
            content: false,
            state: State::Unsure,
        }
    }
}

#[derive(Default)]
struct Observed {
    files: RwLock<HashMap<(PathBuf, bool), State>>,
}

impl Observed {
    fn holds(&self, dependency: &Dependency) -> bool {
        match &dependency.state {
            State::Unsure => return false,
            State::Real(real) => {
                return std::fs::canonicalize(&dependency.path).is_ok_and(|now| now == *real);
            }
            _ => {}
        }
        let key = (dependency.path.clone(), dependency.content);
        if let Ok(files) = self.files.read()
            && let Some(state) = files.get(&key)
        {
            return *state == dependency.state;
        }
        let state = Dependency::observe(key.0.clone(), key.1).state;
        let holds = state == dependency.state;
        if let Ok(mut files) = self.files.write() {
            drop(files.insert(key, state));
        }
        holds
    }
}

#[derive(Default)]
pub(crate) struct Linted {
    pub(crate) found: Vec<Found>,
    pub(crate) deps: BTreeMap<String, Vec<Dependency>>,
    pub(crate) failed: Vec<super::FileFailure>,
    pub(crate) settings: BTreeMap<String, u128>,
    pub(crate) skipped: Vec<crate::skipped::Skipped>,
    pub(crate) unlinted: Vec<String>,
    pub(crate) absent: Vec<super::missing::Absent>,
    pub(crate) unusable: Vec<super::Unusable>,
    pub(crate) lasting: BTreeSet<String>,
    pub(crate) behind: Vec<super::Behind>,
    pub(crate) stopped: BTreeSet<super::Place>,
    pub(crate) refused: Vec<crate::fmt::discover::ConfigError>,
    pub(crate) uncacheable: BTreeSet<String>,
    pub(crate) unchecked: Option<anyhow::Error>,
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
    inputs: Option<Inputs>,
}

struct Inputs {
    key: Key,
    linter: Linter,
    namespace: u128,
    seen: Vec<(PathBuf, Mark)>,
}

impl Inputs {
    fn of(key: Key, linter: Linter, namespace: u128, files: &[PathBuf]) -> Self {
        let seen = key
            .inputs()
            .chain(files)
            .map(|path| (path.clone(), mark(path)))
            .chain(key.watched().iter().cloned())
            .collect();
        Self {
            key,
            linter,
            namespace,
            seen,
        }
    }

    fn unchanged(&self) -> bool {
        self.seen.iter().all(|(path, before)| mark(path) == *before)
            && self.key.finish(&name(self.linter), rejects(self.linter)) == Some(self.namespace)
    }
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
            inputs: None,
        }
    }

    pub(crate) const fn caching(&self) -> bool {
        self.results.is_some()
    }

    pub(crate) fn finish(self, fresh: &Linted) {
        let Some(results) = self.results else {
            return;
        };
        if self.inputs.is_some_and(|inputs| !inputs.unchanged()) {
            return;
        }
        let mut by_path: BTreeMap<String, Vec<&Found>> = self
            .pending
            .iter()
            .map(|(rel, _, _)| (rel.clone(), Vec::new()))
            .collect();
        for item in &fresh.found {
            if !self.known.contains(&item.path) {
                return;
            }
            if let Some(slot) = by_path.get_mut(&item.path) {
                slot.push(item);
            }
        }
        for (rel, path, pending) in self.pending {
            let failure = fresh.failed.iter().find(|failure| failure.path == rel);
            let is_lasting = failure.is_none() || fresh.lasting.contains(&rel);
            if !is_lasting
                || fresh.uncacheable.contains(&rel)
                || fresh.skipped.iter().any(|file| file.path == rel)
                || !pending.still_holds(&path)
            {
                continue;
            }
            let failed = failure.map(|failure| failure.reason.as_str());
            let found = by_path.remove(&rel).unwrap_or_default();
            let deps = fresh.deps.get(&rel).map_or(&[][..], Vec::as_slice);
            if deps.iter().any(|target| target.state == State::Unsure) {
                continue;
            }
            let used = fresh.settings.get(&rel).copied().unwrap_or(0);
            if self.settings.of(&path) != Some(used) {
                continue;
            }
            results.store(
                pending,
                &CachedRef {
                    found,
                    deps,
                    failed,
                },
            );
        }
        drop(results.save());
    }
}

pub(crate) fn prepare(root: &Path, linter: Linter, files: Vec<PathBuf>, mut key: Key) -> Prepared {
    let Some(policy) = policy(linter) else {
        return Prepared::uncached(files);
    };
    let Some(namespace) = add_inputs(&mut key, root, linter, &policy, &files)
        .and_then(|()| key.finish(&name(linter), rejects(linter)))
    else {
        return Prepared::uncached(files);
    };
    let results = ResultCache::open(root, &name(linter), namespace);
    if !results.enabled() {
        return Prepared::uncached(files);
    }
    let mut prepared = look_up(root, linter, files, results, key.is_whole_run());
    if !prepared.pending.is_empty() {
        prepared.inputs = Some(Inputs::of(key, linter, namespace, &prepared.misses));
    }
    prepared
}

fn look_up(
    root: &Path,
    linter: Linter,
    files: Vec<PathBuf>,
    results: ResultCache,
    whole_run: bool,
) -> Prepared {
    let keys = SettingsKeys::default();
    let observed = Observed::default();
    let looked: Vec<(String, Lookup<Cached>)> = files
        .par_iter()
        .map(|file| {
            let rel = crate::engine::relative(root, file);
            let settings = keys
                .of(file)
                .filter(|_| !rel.contains(char::REPLACEMENT_CHARACTER));
            let Some(settings) = settings else {
                return (rel, Lookup::Miss(None));
            };
            let mut found = results.lookup(file, (&rel, settings), |cached: &Cached| {
                cached
                    .deps
                    .iter()
                    .all(|dependency| observed.holds(dependency))
            });
            if let Lookup::Miss(Some(pending)) = &mut found {
                pending.release_bytes();
            }
            (rel, found)
        })
        .collect();
    let mut hits = Vec::new();
    let mut failed = Vec::new();
    let mut misses = Vec::new();
    let mut pending = Vec::new();
    let mut known = BTreeSet::new();
    for (file, (rel, found)) in files.iter().zip(looked) {
        _ = known.insert(rel.clone());
        match found {
            Lookup::Hit(cached) => {
                hits.extend(cached.found);
                failed.extend(cached.failed.map(|reason| super::FileFailure {
                    tool: linter.tool(),
                    path: rel,
                    reason,
                }));
            }
            Lookup::Miss(Some(miss)) => {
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
        inputs: None,
    }
}

fn name(linter: Linter) -> String {
    if linter == Linter::Java {
        return "lint-java".to_owned();
    }
    if linter == Linter::Scripts {
        return "lint-scripts".to_owned();
    }
    format!("lint-{}", linter.tool())
}

fn rejects(linter: Linter) -> fn(&Path, &[u8]) -> bool {
    if linter == Linter::Java {
        java_inputs::reads_more
    } else {
        reads_outside_inputs
    }
}

fn add_inputs(
    key: &mut Key,
    root: &Path,
    linter: Linter,
    policy: &Policy,
    files: &[PathBuf],
) -> Option<()> {
    for tool in &policy.tools {
        key.tool(tool)?;
    }
    if policy.java {
        key.java()?;
    }
    key.ancestors(files, policy.configs)?;
    key.home(policy.home_configs);
    if policy.whole_run {
        key.depends_on_every_file();
    }
    if key.is_whole_run() {
        key.files(files.iter().cloned());
        if linter == Linter::Java {
            key.files(java_inputs::package_files(files));
        }
    }
    let options = std::env::var_os("SHELLCHECK_OPTS").unwrap_or_default();
    if policy.env_prefixes.contains(&"SHELLCHECK_")
        && shell_links::options_read_others(&options.to_string_lossy())
    {
        return None;
    }
    if linter == Linter::Hadolint {
        key.files(docker::config_file(root));
    }
    key.env(policy.env_prefixes);
    Some(())
}

fn reads_outside_inputs(path: &Path, bytes: &[u8]) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.ends_with("shellcheckrc") || [".editorconfig", "editorconfig.ini"].contains(&name)
        })
        && String::from_utf8_lossy(bytes)
            .to_lowercase()
            .contains("external-sources")
}

#[cfg(all(test, feature = "sql"))]
mod tests {
    use super::{Linter, Prepared, ResultCache, look_up};
    use std::path::Path;

    fn prepared(root: &Path) -> Prepared {
        let results = ResultCache::at(root.join("cache"), 1);
        look_up(
            root,
            Linter::Sqruff,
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
            let fresh = crate::tools::sql::lint(root, &run.misses);
            std::fs::write(&settings, own).unwrap();
            run.finish(&fresh);
            assert_eq!(prepared(root).misses.len(), unknown);
        }
    }
}
