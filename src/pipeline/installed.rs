use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::around::Around;
use super::graph::Node;
use super::programs;

const MODULES: &str = "node_modules";

pub(super) struct Kind {
    folder: &'static str,
    locks: &'static [(&'static str, Manager)],
    states: &'static [(&'static str, Manager)],
}

pub(super) const OF_NODE: Kind = Kind {
    folder: MODULES,
    locks: &LOCKS,
    states: &STATES,
};

pub(super) const OF_PHP: Kind = Kind {
    folder: "vendor",
    locks: &[("composer.lock", Manager::Composer)],
    states: &[("composer/installed.json", Manager::Composer)],
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Manager {
    Npm,
    Pnpm,
    YarnOne,
    Yarn,
    Bun,
    Composer,
}

const LOCKS: [(&str, Manager); 6] = [
    ("npm-shrinkwrap.json", Manager::Npm),
    ("package-lock.json", Manager::Npm),
    ("pnpm-lock.yaml", Manager::Pnpm),
    ("yarn.lock", Manager::Yarn),
    ("bun.lock", Manager::Bun),
    ("bun.lockb", Manager::Bun),
];

const STATES: [(&str, Manager); 4] = [
    (".package-lock.json", Manager::Npm),
    (".pnpm/lock.yaml", Manager::Pnpm),
    (".yarn-state.yml", Manager::Yarn),
    (".yarn-integrity", Manager::YarnOne),
];

impl Manager {
    const fn reads(self, lock: Self) -> bool {
        matches!(
            (self, lock),
            (Self::Npm, Self::Npm)
                | (Self::Pnpm, Self::Pnpm)
                | (Self::Yarn | Self::YarnOne, Self::Yarn)
                | (Self::Composer, Self::Composer)
        )
    }

    fn has_installed(self, lock: &str, state: &str) -> bool {
        match self {
            Self::Npm => npm_has_installed(lock, state),
            Self::YarnOne => yarn_one_has_installed(lock, state),
            Self::Yarn => yarn_has_installed(lock, state),
            Self::Composer => composer_has_installed(lock, state),
            Self::Pnpm | Self::Bun => lock == state,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Package {
    version: Option<String>,
    resolved: Option<String>,
    integrity: Option<String>,
    link: bool,
    #[serde(rename = "optional")]
    is_optional: bool,
    #[serde(rename = "devOptional")]
    is_optional_for_development: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Packages {
    packages: BTreeMap<String, Package>,
}

impl Package {
    fn is_the_same(&self, other: &Self) -> bool {
        (&self.version, &self.resolved, &self.integrity, self.link)
            == (
                &other.version,
                &other.resolved,
                &other.integrity,
                other.link,
            )
    }

    const fn may_be_missing(&self) -> bool {
        self.is_optional || self.is_optional_for_development
    }
}

fn npm_has_installed(lock: &str, state: &str) -> bool {
    let read = |text: &str| serde_json::from_str::<Packages>(text).unwrap_or_default();
    let (lock, state) = (read(lock).packages, read(state).packages);
    let is_known = |(path, package): (&String, &Package)| {
        lock.get(path)
            .is_some_and(|known| known.is_the_same(package))
    };
    let is_there = |(path, package): (&String, &Package)| {
        !path.contains(MODULES) || package.may_be_missing() || state.contains_key(path)
    };
    state.iter().all(is_known) && lock.iter().all(is_there)
}

fn unquoted(text: &str) -> &str {
    text.trim().trim_matches('"')
}

fn yarn_one_has_installed(lock: &str, state: &str) -> bool {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Integrity {
        lockfile_entries: BTreeMap<String, String>,
    }
    let Ok(state) = serde_json::from_str::<Integrity>(state) else {
        return false;
    };
    let locked: BTreeSet<&str> = lock
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("resolved "))
        .map(unquoted)
        .collect();
    let installed: BTreeSet<&str> = state
        .lockfile_entries
        .values()
        .map(String::as_str)
        .collect();
    locked == installed
}

fn without_its_users(name: &str) -> String {
    match name.split_once("@virtual:") {
        Some((package, rest)) => {
            let source = rest.split_once('#').map_or(rest, |(_, source)| source);
            format!("{package}@{source}")
        }
        None => name.to_owned(),
    }
}

fn yarn_has_installed(lock: &str, state: &str) -> bool {
    let installed: BTreeSet<String> = state
        .lines()
        .filter(|line| line.starts_with('"'))
        .filter_map(|line| line.strip_suffix(':'))
        .map(|name| without_its_users(unquoted(name)))
        .collect();
    let mut locked = BTreeSet::new();
    let mut needed = BTreeSet::new();
    for entry in lock.split("\n\n") {
        let value = |key: &str| entry.lines().find_map(|line| line.trim().strip_prefix(key));
        if let Some(name) = value("resolution: ").map(unquoted) {
            _ = locked.insert(name.to_owned());
            if value("conditions: ").is_none() {
                _ = needed.insert(name.to_owned());
            }
        }
    }
    installed.is_subset(&locked) && needed.is_subset(&installed)
}

fn composer_has_installed(lock: &str, state: &str) -> bool {
    let read = |text: &str| {
        let all: Value = serde_json::from_str(text).ok()?;
        let lists = ["packages", "packages-dev"].into_iter();
        let lists = lists.filter_map(|name| all.get(name)?.as_array());
        let named = |package: &Value| {
            let of = |part: &str| package.get(part)?.get("reference").map(ToString::to_string);
            let text = |name: &str| package.get(name).map(ToString::to_string);
            (text("name"), text("version"), of("dist"), of("source"))
        };
        Some(lists.flatten().map(named).collect::<BTreeSet<_>>())
    };
    read(lock).is_some_and(|locked| read(state) == Some(locked))
}

fn makes_packages(node: &Node, in_folder: &str) -> bool {
    let spec = &node.spec;
    let mut made = spec.outputs.iter().chain(&spec.creates);
    spec.setup || made.any(|path| path.split('/').any(|part| part == in_folder))
}

fn first_file<'a>(
    folder: &Path,
    names: &'a [(&'a str, Manager)],
    is_wanted: impl Fn(Manager) -> bool,
) -> Option<(PathBuf, Manager)> {
    names
        .iter()
        .filter(|(_, manager)| is_wanted(*manager))
        .map(|(name, manager)| (folder.join(name), *manager))
        .find(|(path, _)| path.is_file())
}

pub(super) fn add(around: &Around, all: &mut Vec<u8>, node: &Node, top: &Path, kind: &Kind) {
    let makes_packages = makes_packages(node, kind.folder);
    let folders = node.dir.ancestors();
    for folder in folders.take_while(|folder| folder.starts_with(top)) {
        if let Some((lock, _)) = first_file(folder, kind.locks, |_| true) {
            programs::add_file(around, all, &lock);
        }
        if makes_packages {
            continue;
        }
        let state = first_file(&folder.join(kind.folder), kind.states, |_| true);
        let Some((state, manager)) = state else {
            continue;
        };
        let lock = first_file(folder, kind.locks, |lock| manager.reads(lock));
        let is_in_step = lock.is_some_and(|(lock, _)| is_in_step(around, &lock, &state, manager));
        if !is_in_step {
            programs::add_file(around, all, &state);
        }
    }
}

fn is_in_step(around: &Around, lock: &Path, state: &Path, manager: Manager) -> bool {
    let digest = |path: &Path| around.digest_of_a_tool(path).ok();
    let Some((locked, installed)) = digest(lock).zip(digest(state)) else {
        return false;
    };
    if locked == installed {
        return true;
    }
    if manager == Manager::Pnpm {
        return false;
    }
    let name = format!("{locked} installed as {installed}");
    let found = around.known(name, || {
        let text = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
        manager.has_installed(&text(lock), &text(state)).to_string()
    });
    found == "true"
}
