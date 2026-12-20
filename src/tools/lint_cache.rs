use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use regex::Regex;
use twox_hash::XxHash3_128;

use super::managed::Tool;
use super::{Found, Linter, actions, docker, kotlin, shell};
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
            whole_run: false,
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
        _ => None,
    }
}

pub(crate) struct Prepared {
    pub(crate) hits: Vec<Found>,
    pub(crate) misses: Vec<PathBuf>,
    pending: Vec<(String, Pending)>,
    known: BTreeSet<String>,
    results: Option<ResultCache>,
}

impl Prepared {
    pub(crate) const fn uncached(files: Vec<PathBuf>) -> Self {
        Self {
            hits: Vec::new(),
            misses: files,
            pending: Vec::new(),
            known: BTreeSet::new(),
            results: None,
        }
    }

    pub(crate) fn finish(self, fresh: &[Found]) {
        let Some(results) = self.results else {
            return;
        };
        let mut by_path: BTreeMap<String, Vec<&Found>> = self
            .pending
            .iter()
            .map(|(rel, _)| (rel.clone(), Vec::new()))
            .collect();
        for item in fresh {
            if !self.known.contains(&item.path) {
                return;
            }
            if let Some(slot) = by_path.get_mut(&item.path) {
                slot.push(item);
            }
        }
        for (rel, pending) in self.pending {
            let found = by_path.remove(&rel).unwrap_or_default();
            results.store(pending, &found);
        }
        drop(results.save());
    }
}

pub(crate) fn prepare(root: &Path, linter: Linter, files: Vec<PathBuf>) -> Prepared {
    let Some(policy) = policy(linter) else {
        return Prepared::uncached(files);
    };
    let Some(namespace) = namespace(root, linter, &policy, &files) else {
        return Prepared::uncached(files);
    };
    let results = ResultCache::open(root, &format!("lint-{}", linter.tool()), namespace);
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
        match results.lookup::<Vec<Found>>(file, &rel) {
            Lookup::Hit(found) => hits.extend(found),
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
    Prepared {
        hits,
        misses,
        pending,
        known,
        results: Some(results),
    }
}

fn identity(tool: &Tool) -> Option<String> {
    let path = std::env::var_os(tool.env)
        .map(PathBuf::from)
        .or_else(|| tool.installed_path().ok())?;
    stamp(&path)
}

fn stamp(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some(format!("{}:{}:{modified}", path.display(), meta.len()))
}

fn namespace(root: &Path, linter: Linter, policy: &Policy, files: &[PathBuf]) -> Option<u128> {
    let mut parts = Vec::new();
    for tool in &policy.tools {
        parts.push(identity(tool)?);
    }
    if policy.java {
        parts.push(stamp(kotlin::java()?)?);
    }
    let mut candidates = BTreeSet::new();
    for file in files {
        let absolute = std::path::absolute(file).ok()?;
        for dir in absolute.ancestors().skip(1) {
            candidates.extend(policy.configs.iter().map(|name| dir.join(name)));
        }
    }
    if let Some(home) = std::env::home_dir() {
        candidates.extend(policy.home_configs.iter().map(|name| home.join(name)));
    }
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
        candidates.extend(
            policy
                .home_configs
                .iter()
                .filter_map(|name| name.strip_prefix(".config/"))
                .map(|name| PathBuf::from(&config).join(name)),
        );
    }
    if policy.whole_run {
        candidates.extend(files.iter().cloned());
        candidates.extend(local_references(root, files));
        candidates.extend(
            ["actionlint.yaml", "actionlint.yml"]
                .iter()
                .map(|name| root.join(".github").join(name)),
        );
    }
    for candidate in candidates {
        if let Ok(bytes) = std::fs::read(&candidate) {
            parts.push(format!(
                "{}={:x}",
                candidate.display(),
                XxHash3_128::oneshot(&bytes)
            ));
        }
    }
    let mut env: Vec<String> = std::env::vars()
        .filter(|(key, _)| {
            policy
                .env_prefixes
                .iter()
                .any(|prefix| key.starts_with(prefix))
        })
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    env.sort();
    parts.extend(env);
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    Some(crate::cache::namespace(
        &format!("lint-{}", linter.tool()),
        &parts,
    ))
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
