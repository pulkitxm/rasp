use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::compiled::{dep_infos, sources};
use super::{Event, Workspace};

pub(super) struct Config {
    folder: PathBuf,
    table: toml::Table,
}

fn read(path: &Path) -> Option<toml::Table> {
    toml::from_str(&rasp_write::own_text(path)?).ok()
}

pub(super) fn configs(root: &Path) -> Vec<Config> {
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".cargo")));
    let mut folders: Vec<PathBuf> = root.ancestors().map(|dir| dir.join(".cargo")).collect();
    folders.extend(home.filter(|home| !folders.contains(home)));
    folders
        .into_iter()
        .filter_map(|folder| {
            let named = ["config", "config.toml"].map(|name| folder.join(name));
            let table = named.iter().find_map(|path| read(path))?;
            let folder = folder.parent()?.to_path_buf();
            Some(Config { folder, table })
        })
        .collect()
}

fn first(value: &toml::Value) -> Option<&str> {
    value
        .as_str()
        .or_else(|| value.as_array()?.first()?.as_str())
}

pub(super) fn target(configs: &[Config]) -> Option<String> {
    let from_config = |config: &Config| {
        let named = first(config.table.get("build")?.get("target")?)?;
        Some(
            if Path::new(named)
                .extension()
                .is_some_and(|ext| ext == "json")
            {
                config.folder.join(named).to_str()?.to_owned()
            } else {
                named.to_owned()
            },
        )
    };
    std::env::var("CARGO_BUILD_TARGET")
        .ok()
        .or_else(|| configs.iter().find_map(from_config))
        .filter(|target| !target.is_empty() && target != "host-tuple")
}

pub(super) fn denies_warnings(configs: &[Config]) -> bool {
    let set = std::env::var("CARGO_BUILD_WARNINGS").ok().or_else(|| {
        let mut own = configs.iter().map(|config| &config.table);
        let set = own.find_map(|table| table.get("build")?.get("warnings")?.as_str());
        set.map(str::to_owned)
    });
    set.is_some_and(|level| level == "deny")
}

fn of_clippy(root: &Path, package: &Path) -> Option<PathBuf> {
    let chosen = std::env::var_os("CLIPPY_CONF_DIR").map(PathBuf::from);
    let start = chosen.map_or_else(|| package.to_path_buf(), |dir| root.join(dir));
    super::canonical(&start)
        .ancestors()
        .flat_map(|dir| [".clippy.toml", "clippy.toml"].map(|name| dir.join(name)))
        .find(|path| path.is_file())
}

pub(super) fn missed_by_clippy(workspace: &Workspace, stdout: &str) -> bool {
    let chosen: BTreeMap<&str, PathBuf> = workspace
        .packages
        .iter()
        .filter_map(|package| {
            let folder = package.manifest_path.parent()?;
            Some((
                &*package.id,
                super::canonical(&of_clippy(&workspace.root, folder)?),
            ))
        })
        .collect();
    if chosen.is_empty() {
        return false;
    }
    let is_unread = |list: &Path, settings: &PathBuf| {
        let list = rasp_write::own_text(list).unwrap_or_default();
        let read: Vec<PathBuf> = sources(&list).collect();
        let lists_settings = read.iter().any(|file| file.ends_with("Cargo.toml"));
        let mut read = read.iter().map(|file| workspace.root.join(file));
        lists_settings && !read.any(|file| super::canonical(&file) == *settings)
    };
    stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Event>(line).ok())
        .filter(|event| event.reason == "compiler-artifact")
        .any(|event| {
            let Some(settings) = chosen.get(&*event.package_id) else {
                return false;
            };
            let mut lists = event.filenames.iter().flat_map(|file| dep_infos(file));
            lists.any(|list| is_unread(&list, settings))
        })
}

pub(super) fn missed_by_cargo(workspace: &Workspace, stdout: &str) -> bool {
    let members: BTreeSet<&str> = (workspace.packages.iter())
        .map(|package| &*package.id)
        .collect();
    let is_old = |list: &PathBuf| {
        let Some(text) = rasp_write::own_text(list) else {
            return false;
        };
        sources(&text)
            .map(|file| workspace.root.join(file))
            .any(|file| crate::cache::changed_after(&file, list))
    };
    stdout
        .lines()
        .filter(|line| line.contains("\"fresh\":true"))
        .filter_map(|line| serde_json::from_str::<Event>(line).ok())
        .filter(|event| event.reason == "compiler-artifact" && members.contains(&*event.package_id))
        .any(|event| {
            let mut lists = event.filenames.iter().flat_map(|file| dep_infos(file));
            lists.any(|list| is_old(&list))
        })
}

fn flags(value: Option<&toml::Value>) -> Vec<String> {
    match value {
        Some(toml::Value::String(flags)) => words(flags),
        Some(toml::Value::Array(flags)) => flags
            .iter()
            .filter_map(|flag| flag.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn words(flags: &str) -> Vec<String> {
    flags.split_whitespace().map(str::to_owned).collect()
}

pub(super) fn rust_flags(configs: &[Config], meets: impl Fn(&str) -> bool) -> Vec<String> {
    if let Ok(encoded) = std::env::var("CARGO_ENCODED_RUSTFLAGS") {
        let flags = encoded.split('\u{1f}').filter(|flag| !flag.is_empty());
        return flags.map(str::to_owned).collect();
    }
    if let Ok(written) = std::env::var("RUSTFLAGS") {
        return words(&written);
    }
    let of_target: Vec<String> = configs
        .iter()
        .filter_map(|config| config.table.get("target")?.as_table())
        .flatten()
        .filter(|(name, _)| meets(name))
        .flat_map(|(_, table)| flags(table.get("rustflags")))
        .collect();
    if !of_target.is_empty() {
        return of_target;
    }
    configs
        .iter()
        .flat_map(|config| {
            flags(
                config
                    .table
                    .get("build")
                    .and_then(|build| build.get("rustflags")),
            )
        })
        .collect()
}

pub(super) fn patched(root: &Path) -> BTreeSet<String> {
    let mut tables: Vec<toml::Table> = read(&root.join("Cargo.toml")).into_iter().collect();
    tables.extend(configs(root).into_iter().map(|config| config.table));
    tables
        .iter()
        .filter_map(|table| table.get("patch")?.as_table())
        .flat_map(toml::Table::values)
        .filter_map(toml::Value::as_table)
        .flatten()
        .filter(|(_, patch)| patch.get("path").is_some())
        .map(|(name, patch)| {
            let renamed = patch.get("package").and_then(toml::Value::as_str);
            renamed.unwrap_or(name).to_owned()
        })
        .collect()
}
