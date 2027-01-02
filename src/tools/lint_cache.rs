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
use super::{Found, Linter, docker, java_inputs, links, shell, shell_links};
use crate::cache::{Lookup, Pending, Quiet, ResultCache, changed_since};

struct Policy {
    tools: Vec<&'static Tool>,
    configs: &'static [&'static str],
    home_configs: &'static [&'static str],
    env_prefixes: &'static [&'static str],
    whole_run: bool,
}

impl Policy {
    const fn of_the_file_alone() -> Self {
        Self {
            tools: Vec::new(),
            configs: &[],
            home_configs: &[],
            env_prefixes: &[],
            whole_run: false,
        }
    }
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
        Linter::Scripts => Some(Policy {
            tools: vec![&shell::SHELLCHECK],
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
        Linter::Java => Some(Policy {
            tools: Vec::new(),
            configs: &[],
            home_configs: &[],
            env_prefixes: &["LANG", "LC_"],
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
            configs: &[
                "lychee.toml",
                ".lycheeignore",
                "package.json",
                "pyproject.toml",
                "Cargo.toml",
            ],
            home_configs: &[],
            env_prefixes: &["LYCHEE_"],
            whole_run: false,
        }),
        Linter::Yaml | Linter::Markdown => Some(Policy::of_the_file_alone()),
        #[cfg(feature = "sql")]
        Linter::Sqruff => Some(Policy::of_the_file_alone()),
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
        rasp_write::note_read(&path);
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
        rasp_write::note_read(&path);
        let state = match rasp_write::metadata(&path) {
            Err(error) if content && !rasp_write::is_absent(&error) => State::Unsure,
            Err(_) => State::Missing,
            Ok(meta) if meta.is_dir() => State::Dir,
            Ok(meta) if content && meta.is_file() => {
                contents(&path).map_or(State::Unsure, |bytes| State::of(&bytes))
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
        rasp_write::note_read(&path);
        let state = rasp_write::canonicalize(&path).map_or(State::Missing, State::Real);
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
                return rasp_write::canonicalize(&dependency.path).is_ok_and(|now| now == *real);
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
    pub(crate) skipped: Vec<crate::skipped::Skipped>,
    pub(crate) unlinted: Vec<String>,
    pub(crate) absent: Vec<super::missing::Absent>,
    pub(crate) unusable: Vec<super::Unusable>,
    pub(crate) lasting: BTreeSet<String>,
    pub(crate) behind: Vec<super::Behind>,
    pub(crate) settings: BTreeMap<String, u128>,
    pub(crate) stopped: BTreeSet<super::Place>,
    pub(crate) refused: Vec<crate::fmt::discover::ConfigError>,
    pub(crate) uncacheable: BTreeSet<String>,
    pub(crate) unchecked: Option<anyhow::Error>,
}

impl Linted {
    pub(crate) fn append(&mut self, other: Self) {
        super::add_to(&mut self.found, other.found);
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

impl FromIterator<Self> for Linted {
    fn from_iter<I: IntoIterator<Item = Self>>(runs: I) -> Self {
        let runs: Vec<Self> = runs.into_iter().collect();
        let mut all = Self::default();
        all.found
            .reserve_exact(runs.iter().map(|run| run.found.len()).sum());
        for run in runs {
            all.append(run);
        }
        all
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
    found: super::kept::Kept,
    deps: Vec<Dependency>,
    #[serde(default)]
    failed: Option<String>,
}

#[derive(Serialize)]
struct CachedRef<'a> {
    found: super::kept::Kept,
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
    quiet: Quiet,
}

impl Inputs {
    fn of(key: Key, linter: Linter, namespace: u128, files: &[PathBuf]) -> Self {
        let quiet = key.quiet(files);
        Self {
            key,
            linter,
            namespace,
            quiet,
        }
    }

    fn unchanged(&mut self) -> bool {
        self.quiet.held()
            && self.key.has_the_same_tools()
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
            inputs: None,
            settings: SettingsKeys::default(),
        }
    }

    pub(crate) const fn caching(&self) -> bool {
        self.results.is_some()
    }

    pub(crate) fn finish(self, fresh: &Linted) {
        let (Some(results), Some(mut inputs)) = (self.results, self.inputs) else {
            return;
        };
        if !inputs.unchanged() {
            return;
        }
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
            if !self.known.contains(item.path.as_str()) {
                return;
            }
            if let Some(slot) = by_path.get_mut(item.path.as_str()) {
                slot.push(item);
            }
        }
        let mut later = inputs.quiet.later();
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
            if deps
                .iter()
                .any(|target| target.state == State::Unsure || !later.held(&target.path))
            {
                continue;
            }
            let used = fresh.settings.get(&rel).copied().unwrap_or(0);
            if self.settings.of(&file) == Some(used) {
                results.store_unchanged(
                    &file,
                    pending,
                    &CachedRef {
                        found: found.into_iter().collect(),
                        deps,
                        failed,
                    },
                );
            }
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
    let whole_run = key.is_whole_run();
    let mut ready = look_up(root, linter.tool(), files, results, whole_run);
    ready.inputs =
        (!ready.pending.is_empty()).then(|| Inputs::of(key, linter, namespace, &ready.misses));
    ready
}

fn look_up(
    root: &Path,
    tool: &'static str,
    files: Vec<PathBuf>,
    results: ResultCache,
    whole_run: bool,
) -> Prepared {
    let observed = Observed::default();
    let keys = SettingsKeys::default();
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
    let known_before = looked.iter().map(|(_, found)| match found {
        Lookup::Hit(cached) => cached.found.len(),
        Lookup::Miss(_) => 0,
    });
    let mut hits = Vec::with_capacity(known_before.sum());
    let mut failed = Vec::new();
    let mut misses = Vec::new();
    let mut pending = Vec::new();
    let mut known = BTreeSet::new();
    for (file, (rel, found)) in files.iter().zip(looked) {
        _ = known.insert(rel.clone());
        match found {
            Lookup::Hit(cached) => {
                hits.extend(cached.found.into_found());
                failed.extend(cached.failed.map(|reason| super::FileFailure {
                    tool,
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
        inputs: None,
        hits,
        failed,
        misses,
        pending,
        known,
        results: Some(results),
        settings: keys,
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
    if linter == Linter::Java {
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
    if linter == Linter::Ktlint {
        let setup = super::project_formatter::kotlin_setup;
        key.part(Some(super::project_formatter::identity(files, setup)))?;
    }
    if linter == Linter::Hadolint {
        key.files(docker::config_places(root));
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
    use std::path::Path;

    use super::{Dependency, Prepared, ResultCache, State, look_up};
    use crate::tools::Linter;

    fn prepared(root: &Path) -> Prepared {
        let results = ResultCache::at(root.join("cache"), 1);
        let files = vec![root.join("a.sql")];
        let mut ready = look_up(root, Linter::Sqruff.tool(), files, results, false);
        let key = super::Key::new(String::new());
        let linter = Linter::Sqruff;
        ready.inputs = key
            .finish(&super::name(linter), super::rejects(linter))
            .map(|namespace| super::Inputs::of(key, linter, namespace, &ready.misses));
        assert!(ready.inputs.is_some(), "the settings can be read");
        ready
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
            std::thread::sleep(std::time::Duration::from_millis(40));
            let run = prepared(root);
            assert_eq!(run.misses.len(), 1);
            std::fs::write(&settings, used).unwrap();
            let fresh = crate::tools::sql::lint(root, &run.misses);
            std::fs::write(&settings, own).unwrap();
            run.finish(&fresh);
            assert_eq!(prepared(root).misses.len(), unknown);
        }
    }

    #[test]
    fn settings_that_rasp_replaces_are_never_missing_for_a_key() {
        const TEXT: &str = "[sqruff]\nmax_line_length = 80\n";
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join(".sqruff");
        std::fs::write(&path, TEXT).unwrap();
        let key = || {
            let mut key = super::Key::new(String::new());
            key.file(path.clone());
            key.finish("sqruff", |_, _| false)
        };
        let (kept, real) = (key(), Dependency::real(path.clone()).state);
        let without = super::Key::new(String::new()).finish("sqruff", |_, _| false);
        assert!(kept.is_some() && kept != without);
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                for round in 0..100 {
                    rasp_write::replace(&path, format!("{TEXT}# {round}\n")).unwrap();
                    rasp_write::replace(&path, TEXT).unwrap();
                }
            });
            while !writer.is_finished() {
                let content = Dependency::observe(path.clone(), true).state;
                assert!(matches!(content, State::Content(_)), "{content:?}");
                let file = Dependency::observe(path.clone(), false).state;
                assert!(matches!(file, State::File), "{file:?}");
                assert_eq!(Dependency::real(path.clone()).state, real);
                let now = key();
                assert!(now.is_some() && now != without, "the settings are there");
            }
            writer.join().unwrap();
        });
        assert_eq!(key(), kept);
    }
}
