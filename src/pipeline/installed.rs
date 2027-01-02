use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::around::Around;
use super::graph::Node;
use super::{bun, programs, system};

pub(super) const MODULES: &str = "node_modules";

pub(super) struct Kind {
    folder: &'static str,
    locks: &'static [(&'static str, Manager)],
    states: &'static [(&'static str, Manager)],
    states_beside: &'static [(&'static str, Manager)],
}

pub(super) const OF_NODE: Kind = Kind {
    folder: MODULES,
    locks: &LOCKS,
    states: &STATES,
    states_beside: &PLUG_AND_PLAY,
};

const VENDOR: &str = "vendor";
const CHOSEN_VENDOR: &str = "COMPOSER_VENDOR_DIR";

pub(super) const OF_PHP: Kind = Kind {
    folder: VENDOR,
    locks: &[("composer.lock", Manager::Composer)],
    states: &[("composer/installed.json", Manager::Composer)],
    states_beside: &[],
};

const LIBRARIES: [(&str, &str); 2] = [("glibc", "gnu"), ("musl", "musl")];
const PLUG_AND_PLAY: [(&str, Manager); 3] = [
    (".pnp.data.json", Manager::YarnPnp),
    (".pnp.cjs", Manager::YarnPnp),
    (".pnp.js", Manager::YarnPnp),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Manager {
    Npm,
    Pnpm,
    YarnOne,
    Yarn,
    YarnPnp,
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
                | (Self::Yarn | Self::YarnOne | Self::YarnPnp, Self::Yarn)
                | (Self::Composer, Self::Composer)
        )
    }

    fn has_installed(self, lock: &str, state: &str) -> bool {
        match self {
            Self::Npm => npm_has_installed(lock, state),
            Self::YarnOne => yarn_one_has_installed(lock, state),
            Self::Yarn => yarn_has_installed(lock, &names_in_modules(state)),
            Self::YarnPnp => {
                names_in_pnp(state).is_some_and(|installed| yarn_has_installed(lock, &installed))
            }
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
    dependencies: BTreeMap<String, Value>,
    #[serde(rename = "devDependencies")]
    dependencies_for_development: BTreeMap<String, Value>,
    #[serde(rename = "optionalDependencies")]
    optional_dependencies: BTreeMap<String, Value>,
    os: Vec<String>,
    cpu: Vec<String>,
    libc: Vec<String>,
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

    const fn is_optional(&self) -> bool {
        self.is_optional || self.is_optional_for_development
    }

    fn is_for_this_machine(&self, name: &str) -> bool {
        let libc = system::libc();
        let fits_the_libc = if self.libc.is_empty() {
            let mut others = LIBRARIES.iter().filter(|(own, _)| Some(*own) != libc);
            let is_known = LIBRARIES.iter().any(|(own, _)| Some(*own) == libc);
            !(is_known && others.any(|(_, sign)| name.contains(sign)))
        } else {
            libc.is_none_or(|libc| system::fits(&self.libc, libc))
        };
        fits_the_libc
            && system::fits(&self.os, system::os())
            && system::fits(&self.cpu, system::cpu())
    }

    fn needs(&self) -> impl Iterator<Item = &str> {
        let all = [
            &self.dependencies,
            &self.dependencies_for_development,
            &self.optional_dependencies,
        ];
        all.into_iter()
            .flat_map(|names| names.keys().map(String::as_str))
    }
}

fn npm_has_installed(lock: &str, state: &str) -> bool {
    let read = |text: &str| serde_json::from_str::<Packages>(text).unwrap_or_default();
    let (lock, state) = (read(lock).packages, read(state).packages);
    let is_known = |(path, package): (&String, &Package)| {
        lock.get(path)
            .is_some_and(|known| known.is_the_same(package))
    };
    let is_there = |path: &str| !path.contains(MODULES) || state.contains_key(path);
    let present = lock.iter().filter(|(path, _)| is_there(path));
    let needed: BTreeSet<&str> = present.flat_map(|(_, package)| package.needs()).collect();
    let may_be_missing = |(path, package): (&String, &Package)| {
        let (above, name) = path.rsplit_once("node_modules/").unwrap_or(("", path));
        let above = above.trim_end_matches('/');
        let is_possible = is_there(above) && package.is_for_this_machine(name);
        let has_the_other = [("gnu", "musl"), ("musl", "gnu")]
            .iter()
            .filter(|(sign, _)| name.contains(sign))
            .any(|(sign, other)| state.contains_key(&path.replace(sign, other)));
        package.is_optional() && !(is_possible && needed.contains(name) && !has_the_other)
    };
    let is_settled =
        |(path, package): (&String, &Package)| is_there(path) || may_be_missing((path, package));
    state.iter().all(is_known) && lock.iter().all(is_settled)
}

fn unquoted(text: &str) -> &str {
    text.trim().trim_matches('"')
}

fn yarn_one_has_installed(lock: &str, state: &str) -> bool {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Integrity {
        #[serde(default)]
        flags: Vec<String>,
        lockfile_entries: BTreeMap<String, String>,
    }
    let Ok(state) = serde_json::from_str::<Integrity>(state) else {
        return false;
    };
    if !state.flags.is_empty() {
        return false;
    }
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

fn names_in_modules(state: &str) -> BTreeSet<String> {
    state
        .lines()
        .filter(|line| line.starts_with('"'))
        .filter_map(|line| line.strip_suffix(':'))
        .map(|name| without_its_users(unquoted(name)))
        .collect()
}

fn registry_in_code(code: &str) -> Option<String> {
    let (_, text) = code.split_once("RAW_RUNTIME_STATE =")?;
    let mut signs = text.trim_start().strip_prefix('\'')?.chars();
    let mut found = String::with_capacity(text.len());
    loop {
        match signs.next()? {
            '\'' => return Some(found),
            '\\' => found.extend(signs.next().filter(|sign| *sign != '\n')),
            sign => found.push(sign),
        }
    }
}

type ByReference = Vec<(Option<String>, IgnoredAny)>;

fn names_in_pnp(state: &str) -> Option<BTreeSet<String>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Registry {
        package_registry_data: Vec<(Option<String>, ByReference)>,
    }
    let registry: Registry = if state.starts_with('{') {
        serde_json::from_str(state).ok()?
    } else {
        serde_json::from_str(&registry_in_code(state)?).ok()?
    };
    let packages = registry.package_registry_data.into_iter();
    let packages = packages.flat_map(|(name, sources)| {
        sources
            .into_iter()
            .filter_map(move |(source, _)| Some(format!("{}@{}", name.as_ref()?, source?)))
    });
    Some(packages.map(|name| without_its_users(&name)).collect())
}

fn yarn_has_installed(lock: &str, installed: &BTreeSet<String>) -> bool {
    let mut locked = BTreeSet::new();
    let mut needed = BTreeSet::new();
    for entry in lock.split("\n\n") {
        let value = |key: &str| entry.lines().find_map(|line| line.trim().strip_prefix(key));
        if let Some(name) = value("resolution: ").map(unquoted) {
            _ = locked.insert(name.to_owned());
            let conditions = value("conditions: ").map(unquoted);
            if conditions.and_then(system::meets) != Some(false) {
                _ = needed.insert(name.to_owned());
            }
        }
    }
    installed.is_subset(&locked) && needed.is_subset(installed)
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

fn vendor_in(folder: &Path, node: &Node) -> PathBuf {
    let of_the_task = node.spec.env.get(CHOSEN_VENDOR).map(PathBuf::from);
    let chosen = of_the_task.or_else(|| programs::variable(CHOSEN_VENDOR));
    let configured = || {
        let text = rasp_write::read_to_string(&folder.join("composer.json")).ok()?;
        let manifest: Value = serde_json::from_str(&text).ok()?;
        let name = manifest.pointer("/config/vendor-dir")?.as_str()?;
        let below_home = ["$HOME/", "~/"]
            .iter()
            .find_map(|home| name.strip_prefix(home));
        let in_the_home = below_home.zip(std::env::home_dir());
        Some(in_the_home.map_or_else(|| PathBuf::from(name), |(rest, home)| home.join(rest)))
    };
    let name = chosen.or_else(configured);
    folder.join(name.unwrap_or_else(|| PathBuf::from(VENDOR)))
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
    let folders = node.dir.ancestors();
    for folder in folders.take_while(|folder| folder.starts_with(top)) {
        if let Some((lock, _)) = first_file(folder, kind.locks, |_| true) {
            programs::add_file(around, all, &lock);
        }
        let place = if kind.folder == VENDOR {
            vendor_in(folder, node)
        } else {
            folder.join(kind.folder)
        };
        if makes_packages(node, &programs::name_of(&place)) {
            continue;
        }
        if kind.folder == MODULES
            && let Some((lock, _)) = first_file(folder, kind.locks, |lock| lock == Manager::Bun)
        {
            bun::add(around, all, node, folder, &lock);
        }
        let inside = first_file(&place, kind.states, |_| true);
        let beside = first_file(folder, kind.states_beside, |_| true);
        let beside = beside.filter(|(path, _)| !makes_packages(node, &programs::name_of(path)));
        for (state, manager) in inside.into_iter().chain(beside) {
            let lock = first_file(folder, kind.locks, |lock| manager.reads(lock));
            let is_in_step =
                lock.is_some_and(|(lock, _)| is_in_step(around, &lock, &state, manager));
            if is_in_step {
                continue;
            }
            if manager == Manager::YarnPnp {
                add_map(around, all, &state);
            } else {
                programs::add_file(around, all, &state);
            }
        }
    }
}

fn without_the_cache(map: &str) -> String {
    let parts = map.split('"').map(|part| {
        let is_elsewhere = part.starts_with("../") || Path::new(part).is_absolute();
        let archive = part.find(".zip/").filter(|_| is_elsewhere);
        let start = archive.and_then(|end| part.get(..end)?.rfind('/'));
        start.and_then(|start| part.get(start..)).unwrap_or(part)
    });
    parts.collect::<Vec<_>>().join("\"")
}

fn add_map(around: &Around, all: &mut Vec<u8>, path: &Path) {
    let Ok(digest) = around.digest_of_a_tool(path) else {
        return programs::add_length(all, path);
    };
    let found = around.known(format!("{digest} without the cache"), || {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        crate::output::hex(&Sha256::digest(without_the_cache(&text)))
    });
    all.extend(found.as_bytes());
    all.push(0);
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
    let (os, cpu) = (system::os(), system::cpu());
    let libc = system::libc().unwrap_or_default();
    let name = format!("{locked} installed as {installed} on {os} {cpu} {libc}");
    let found = around.known(name, || {
        let text = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
        manager.has_installed(&text(lock), &text(state)).to_string()
    });
    found == "true"
}
