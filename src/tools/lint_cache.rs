use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::SystemTime;

use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value as Yaml;
use twox_hash::XxHash3_128;

use super::managed::Tool;
use super::tool_key::Key;
use super::{Found, Linter, actions, docker, java_inputs, kotlin, links, shell};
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
        Linter::Hadolint => Some(Policy {
            tools: vec![&docker::HADOLINT],
            java: false,
            configs: &[".hadolint.yaml", ".hadolint.yml"],
            home_configs: &[
                ".config/hadolint.yaml",
                ".config/hadolint.yml",
                ".hadolint/hadolint.yaml",
                ".hadolint/hadolint.yml",
                "hadolint.yaml",
                "hadolint.yml",
            ],
            env_prefixes: &["HADOLINT_", "NO_COLOR"],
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
            tools: vec![&actions::ACTIONLINT, &shell::SHELLCHECK],
            java: false,
            configs: &[".shellcheckrc", "shellcheckrc"],
            home_configs: &[".shellcheckrc", ".config/shellcheckrc"],
            env_prefixes: &["SHELLCHECK_", "ACTIONLINT_"],
            whole_run: true,
        }),
        Linter::Lychee => Some(Policy {
            tools: vec![&links::LYCHEE],
            java: false,
            configs: &["lychee.toml", ".lycheeignore"],
            home_configs: &[],
            env_prefixes: &["LYCHEE_"],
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Dependency {
    path: PathBuf,
    content: bool,
    state: State,
}

impl Dependency {
    pub(crate) fn observe(path: PathBuf, content: bool) -> Self {
        let state = match std::fs::metadata(&path) {
            Err(_) => State::Missing,
            Ok(meta) if meta.is_dir() => State::Dir,
            Ok(_) if content => std::fs::read(&path).map_or(State::Missing, |bytes| {
                State::Content(format!("{:x}", XxHash3_128::oneshot(&bytes)))
            }),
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
}

#[derive(Default)]
struct Observed {
    files: RwLock<HashMap<(PathBuf, bool), State>>,
}

impl Observed {
    fn holds(&self, dependency: &Dependency) -> bool {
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
    pub(crate) const fn uncached(files: Vec<PathBuf>) -> Self {
        Self {
            hits: Vec::new(),
            failed: Vec::new(),
            misses: files,
            pending: Vec::new(),
            known: BTreeSet::new(),
            results: None,
            inputs: None,
        }
    }

    pub(crate) const fn caching(&self) -> bool {
        self.results.is_some()
    }

    pub(crate) fn finish(self, fresh: &Linted) {
        let (Some(results), Some(inputs)) = (self.results, self.inputs) else {
            return;
        };
        if !inputs.unchanged() {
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
            if failure.is_some() && !fresh.lasting.contains(&rel)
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
    let observed = Observed::default();
    let looked: Vec<(String, Lookup<Cached>)> = files
        .par_iter()
        .map(|file| {
            let rel = crate::engine::relative(root, file);
            let mut found = results.lookup(file, &rel, |cached: &Cached| {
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
    if key.is_whole_run() && !misses.is_empty() {
        hits.clear();
        failed.clear();
        misses = files;
    }
    Prepared {
        inputs: (!pending.is_empty()).then(|| Inputs::of(key, linter, namespace, &misses)),
        hits,
        failed,
        misses,
        pending,
        known,
        results: Some(results),
    }
}

fn name(linter: Linter) -> String {
    if linter == Linter::Java {
        return "lint-java".to_owned();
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
    if linter == Linter::Actionlint {
        key.files(local_references(root, files));
        key.files(
            ["actionlint.yaml", "actionlint.yml"]
                .iter()
                .map(|name| root.join(".github").join(name)),
        );
    }
    key.env(policy.env_prefixes);
    Some(())
}

fn reads_outside_inputs(path: &Path, bytes: &[u8]) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with("shellcheckrc") || name.contains("editorconfig"))
        && String::from_utf8_lossy(bytes).contains("external-sources")
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
fn uses_pattern() -> Regex {
    Regex::new(r##"uses:\s*['"]?(\./[^\s'"#]+)"##).expect("uses pattern compiles")
}

fn add_uses(value: &Yaml, targets: &mut BTreeSet<String>) {
    match value {
        Yaml::Mapping(entries) => {
            for (key, value) in entries {
                match value.as_str().filter(|_| key.as_str() == Some("uses")) {
                    Some(target) if target.starts_with("./") => {
                        _ = targets.insert(target.trim_end().to_owned());
                    }
                    _ => add_uses(value, targets),
                }
            }
        }
        Yaml::Sequence(values) => {
            for value in values {
                add_uses(value, targets);
            }
        }
        _ => {}
    }
}

fn local_references(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    static USES: LazyLock<Regex> = LazyLock::new(uses_pattern);
    let mut found = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let mut targets: BTreeSet<String> = USES
            .captures_iter(&text)
            .filter_map(|capture| Some(capture.get(1)?.as_str().to_owned()))
            .collect();
        for document in serde_yaml_ng::Deserializer::from_str(&text) {
            let Ok(document) = Yaml::deserialize(document) else {
                break;
            };
            add_uses(&document, &mut targets);
        }
        for target in targets {
            let target = root.join(target);
            found.extend(
                ["action.yml", "action.yaml"]
                    .iter()
                    .map(|name| target.join(name)),
            );
            found.push(target);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::local_references;

    #[test]
    fn a_local_action_is_found_in_every_way_yaml_can_name_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("w.yml");
        for (text, name) in [
            ("- uses: ./act", "act"),
            ("- uses : ./act # note", "act"),
            ("- \"uses\": './act'", "act"),
            ("- {name: a, uses: ./act}", "act"),
            ("- {\"uses\":\"./act\"}", "act"),
            ("- uses: >-\n    ./act", "act"),
            ("- uses: |\n    ./act\n", "act"),
            ("- uses: \"./my act\"", "my act"),
            ("- uses: ./my act", "my act"),
            ("- uses: \"./\\u0061ct\"", "act"),
            ("- uses: ./act\n- broken: [", "act"),
        ] {
            std::fs::write(&file, text).unwrap();
            let found = local_references(dir.path(), std::slice::from_ref(&file));
            let action = dir.path().join(name).join("action.yml");
            assert!(found.contains(&action), "{text}: {found:?}");
        }
        std::fs::write(&file, "- uses: actions/checkout@v5\n- run: ./act\n").unwrap();
        assert_eq!(
            local_references(dir.path(), &[file]),
            [""; 0].map(std::path::PathBuf::from)
        );
    }
}
