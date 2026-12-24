use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use twox_hash::XxHash3_128;

use super::managed::Tool;
use super::tool_key::Key;
use super::{Found, Linter, actions, dart, dart_inputs, docker, kotlin, links, shell};
use crate::cache::{Lookup, Pending, ResultCache};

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
            configs: &[".shellcheckrc", "shellcheckrc"],
            home_configs: &[".shellcheckrc", ".config/shellcheckrc"],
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
        Linter::Dart => Some(Policy {
            tools: Vec::new(),
            java: false,
            configs: dart_inputs::CONFIGS,
            home_configs: &[],
            env_prefixes: &["DART_", "FLUTTER_", "PUB_"],
            whole_run: true,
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

    fn holds(&self) -> bool {
        Self::observe(self.path.clone(), self.content).state == self.state
    }
}

#[derive(Default)]
pub(crate) struct Linted {
    pub(crate) found: Vec<Found>,
    pub(crate) deps: BTreeMap<String, Vec<Dependency>>,
    pub(crate) failed: Vec<super::FileFailure>,
    pub(crate) refused: Vec<crate::fmt::discover::ConfigError>,
    pub(crate) unchecked: Vec<super::FileFailure>,
}

impl From<Vec<Found>> for Linted {
    fn from(found: Vec<Found>) -> Self {
        Self {
            found,
            deps: BTreeMap::new(),
            failed: Vec::new(),
            refused: Vec::new(),
            unchecked: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
struct Cached {
    found: Vec<Found>,
    deps: Vec<Dependency>,
}

#[derive(Serialize)]
struct CachedRef<'a> {
    found: Vec<&'a Found>,
    deps: &'a [Dependency],
}

pub(crate) struct Prepared {
    pub(crate) hits: Vec<Found>,
    pub(crate) misses: Vec<PathBuf>,
    pending: Vec<(String, Pending)>,
    known: BTreeSet<String>,
    results: Option<ResultCache>,
    dart: Option<(u128, String)>,
}

impl Prepared {
    pub(crate) const fn uncached(files: Vec<PathBuf>) -> Self {
        Self {
            hits: Vec::new(),
            misses: files,
            pending: Vec::new(),
            known: BTreeSet::new(),
            results: None,
            dart: None,
        }
    }

    pub(crate) const fn caching(&self) -> bool {
        self.results.is_some()
    }

    pub(crate) fn finish(self, root: &Path, fresh: &Linted) {
        let Some(results) = self.results else {
            return;
        };
        if let Some((before, settings)) = &self.dart {
            let files: Vec<PathBuf> = self.known.iter().map(|rel| root.join(rel)).collect();
            let now = policy(Linter::Dart)
                .and_then(|policy| namespace(root, Linter::Dart, &policy, &files, settings));
            if now != Some(*before) {
                return;
            }
        }
        let mut by_path: BTreeMap<String, Vec<&Found>> = self
            .pending
            .iter()
            .map(|(rel, _)| (rel.clone(), Vec::new()))
            .collect();
        for item in &fresh.found {
            let is_own = self.known.contains(&item.path)
                && !(self.dart.is_some() && is_dart_config(&item.path));
            if is_own {
                if let Some(slot) = by_path.get_mut(&item.path) {
                    slot.push(item);
                }
            } else {
                let shared = root.join(&item.path);
                let below = shared.parent().filter(|_| self.dart.is_some());
                let is_below =
                    |path: &String| below.is_some_and(|dir| root.join(path).starts_with(dir));
                if !self.known.iter().any(is_below) {
                    return;
                }
                let of_dir = by_path.iter_mut().filter(|(path, _)| is_below(path));
                of_dir.for_each(|(_, slot)| slot.push(item));
            }
        }
        for (rel, pending) in self.pending {
            if fresh.failed.iter().any(|failure| failure.path == rel) {
                continue;
            }
            let found = by_path.remove(&rel).unwrap_or_default();
            let deps = fresh.deps.get(&rel).map_or(&[][..], Vec::as_slice);
            results.store(pending, &CachedRef { found, deps });
        }
        drop(results.save());
    }
}

fn is_dart_config(path: &str) -> bool {
    path.rsplit('/').next().is_some_and(dart::is_dart_config)
}

pub(crate) fn prepare_fix(root: &Path, files: &[PathBuf]) -> Prepared {
    let asked: Vec<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    prepare_as(
        root,
        "fix",
        Linter::Dart,
        files.to_vec(),
        &format!("{asked:?}"),
    )
}

pub(crate) fn prepare(
    root: &Path,
    linter: Linter,
    files: Vec<PathBuf>,
    settings: &str,
) -> Prepared {
    prepare_as(root, "lint", linter, files, settings)
}

fn prepare_as(
    root: &Path,
    kind: &str,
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
    let results = ResultCache::open(root, &format!("{kind}-{}", linter.tool()), namespace);
    if !results.enabled() {
        return Prepared::uncached(files);
    }
    let mut hits = Vec::new();
    let mut misses = Vec::new();
    let mut pending = Vec::new();
    let mut known = BTreeSet::new();
    for file in &files {
        let rel = crate::engine::relative(root, file);
        _ = known.insert(rel.clone());
        match results.lookup(file, &rel, |cached: &Cached| {
            cached.deps.iter().all(Dependency::holds)
        }) {
            Lookup::Hit(cached) => hits.extend(cached.found),
            Lookup::Miss(Some(mut miss)) => {
                miss.release_bytes();
                pending.push((rel, miss));
                misses.push(file.clone());
            }
            Lookup::Miss(None) => misses.push(file.clone()),
        }
    }
    if policy.whole_run && !misses.is_empty() {
        hits.clear();
        misses = files;
    }
    if linter == Linter::Dart {
        let mut shared = BTreeSet::new();
        hits.retain(|item: &Found| {
            let is_own = known.contains(&item.path) && !is_dart_config(&item.path);
            is_own || shared.insert(format!("{item:?}"))
        });
    }
    Prepared {
        hits,
        misses,
        pending,
        known,
        results: Some(results),
        dart: (linter == Linter::Dart).then(|| (namespace, settings.to_owned())),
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
    if policy.java {
        key.binary(kotlin::java()?)?;
    }
    key.ancestors(files, policy.configs)?;
    key.home(policy.home_configs);
    if policy.whole_run && linter != Linter::Dart {
        key.files(files.iter().cloned());
    }
    if linter == Linter::Actionlint {
        key.files(local_references(root, files));
        key.files(
            ["actionlint.yaml", "actionlint.yml"]
                .iter()
                .map(|name| root.join(".github").join(name)),
        );
    }
    if linter == Linter::Dart {
        dart::add_inputs(root, files, &mut key)?;
    }
    key.env(policy.env_prefixes);
    key.finish(&format!("lint-{}", linter.tool()), |path, bytes| {
        reads_outside_inputs(path, bytes) || dart_inputs::reads_more(path)
    })
}

fn reads_outside_inputs(path: &Path, bytes: &[u8]) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with("shellcheckrc"))
        && String::from_utf8_lossy(bytes).contains("external-sources")
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
fn uses_pattern() -> Regex {
    Regex::new(r##"uses:\s*['"]?(\./[^\s'"#]+)"##).expect("uses pattern compiles")
}

fn local_references(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    static USES: LazyLock<Regex> = LazyLock::new(uses_pattern);
    let mut found = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        for capture in USES.captures_iter(&text) {
            let Some(target) = capture.get(1) else {
                continue;
            };
            let target = root.join(target.as_str());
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
