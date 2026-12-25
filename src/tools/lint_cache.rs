use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value as Yaml;
use twox_hash::XxHash3_128;

use super::managed::Tool;
use super::tool_key::{Key, contents};
use super::{Found, Linter, actions, docker, kotlin, links, shell, step_sources};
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
    Real(PathBuf),
    Unknown,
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
            Ok(meta) if content && meta.is_file() => contents(&path)
                .map_or(State::Missing, |bytes| {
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
            state: State::Unknown,
        }
    }

    fn holds(&self) -> bool {
        match &self.state {
            State::Unknown => false,
            State::Real(real) => std::fs::canonicalize(&self.path).is_ok_and(|now| now == *real),
            state => Self::observe(self.path.clone(), self.content).state == *state,
        }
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
    pending: Vec<(String, Pending)>,
    known: BTreeSet<String>,
    results: Option<ResultCache>,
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
        }
    }

    pub(crate) const fn caching(&self) -> bool {
        self.results.is_some()
    }

    pub(crate) fn finish(self, fresh: &Linted) {
        let Some(results) = self.results else {
            return;
        };
        let mut by_path: BTreeMap<String, Vec<&Found>> = self
            .pending
            .iter()
            .map(|(rel, _)| (rel.clone(), Vec::new()))
            .collect();
        for item in &fresh.found {
            if !self.known.contains(&item.path) {
                return;
            }
            if let Some(slot) = by_path.get_mut(&item.path) {
                slot.push(item);
            }
        }
        for (rel, pending) in self.pending {
            let failure = fresh.failed.iter().find(|failure| failure.path == rel);
            if failure.is_some() && !fresh.lasting.contains(&rel)
                || fresh.skipped.iter().any(|file| file.path == rel)
            {
                continue;
            }
            let failed = failure.map(|failure| failure.reason.as_str());
            let found = by_path.remove(&rel).unwrap_or_default();
            let deps = fresh.deps.get(&rel).map_or(&[][..], Vec::as_slice);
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
    let mut hits = Vec::new();
    let mut failed = Vec::new();
    let mut misses = Vec::new();
    let mut pending = Vec::new();
    let mut known = BTreeSet::new();
    for file in &files {
        let rel = crate::engine::relative(root, file);
        _ = known.insert(rel.clone());
        match results.lookup(file, &rel, |cached: &Cached| {
            cached.deps.iter().all(Dependency::holds)
        }) {
            Lookup::Hit(cached) => {
                hits.extend(cached.found);
                failed.extend(cached.failed.map(|reason| super::FileFailure {
                    tool: linter.tool(),
                    path: rel,
                    reason,
                }));
            }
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
    if policy.whole_run {
        key.files(files.iter().cloned());
    }
    let options = std::env::var_os("SHELLCHECK_OPTS").unwrap_or_default();
    if policy.env_prefixes.contains(&"SHELLCHECK_")
        && step_sources::options_read_others(&options.to_string_lossy())
    {
        return None;
    }
    if linter == Linter::Actionlint {
        key.files(step_sources::read_by_steps(root, files)?);
        key.files(local_references(root, files));
        key.files(
            ["actionlint.yaml", "actionlint.yml"]
                .iter()
                .map(|name| root.join(".github").join(name)),
        );
    }
    key.env(policy.env_prefixes);
    key.finish(&format!("lint-{}", linter.tool()), reads_outside_inputs)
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

fn run_by(action: &Path) -> Vec<String> {
    let text = step_sources::read(action).unwrap_or_default();
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut run = Vec::new();
    for document in serde_yaml_ng::Deserializer::from_str(text) {
        let Ok(mut action) = Yaml::deserialize(document) else {
            break;
        };
        drop(action.apply_merge());
        let runs = action.get("runs").and_then(Yaml::as_mapping);
        let runs = runs.into_iter().flat_map(serde_yaml_ng::Mapping::values);
        run.extend(runs.filter_map(|file| file.as_str().map(str::to_owned)));
    }
    run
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
            for action in ["action.yml", "action.yaml"].map(|name| target.join(name)) {
                let run = run_by(&action).into_iter();
                found.extend(run.map(|file| target.join(file)));
                found.push(action);
            }
            found.push(target);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::local_references;

    #[cfg(unix)]
    #[test]
    fn a_pipe_in_place_of_an_action_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("w.yml");
        std::fs::write(&file, "- uses: ./act\n").unwrap();
        std::fs::create_dir_all(dir.path().join("act")).unwrap();
        let pipe = dir.path().join("act/action.yml");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        assert!(local_references(dir.path(), &[file]).contains(&pipe));
    }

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
        std::fs::create_dir_all(dir.path().join("act")).unwrap();
        for (action, name) in [
            (
                "runs: {using: node20, main: dist/index.js}",
                "dist/index.js",
            ),
            (
                "\u{feff}runs:\r\n  using: node20\r\n  post: end.js\r\n",
                "end.js",
            ),
            ("runs:\n  using: docker\n  image: Dockerfile", "Dockerfile"),
            ("runs: {main: a.js}\n---\nruns: {main: b.js}", "b.js"),
            ("x: &x {main: c.js}\nruns: {<<: *x}", "c.js"),
        ] {
            std::fs::write(dir.path().join("act/action.yml"), action).unwrap();
            std::fs::write(&file, "- uses: ./act\n").unwrap();
            let found = local_references(dir.path(), std::slice::from_ref(&file));
            let named = dir.path().join("act").join(name);
            assert!(found.contains(&named), "{action}: {found:?}");
        }
        std::fs::write(&file, "- uses: actions/checkout@v5\n- run: ./act\n").unwrap();
        assert_eq!(
            local_references(dir.path(), &[file]),
            [""; 0].map(std::path::PathBuf::from)
        );
    }
}
