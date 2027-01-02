use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use serde::de::IgnoredAny;

use super::around::Around;
use super::graph::Node;
use super::installed::MODULES;

const WITH_TEXT: &str = "bun.lock";

type Names = BTreeMap<String, IgnoredAny>;

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Manifest {
    name: String,
    version: String,
    dependencies: Names,
    dev_dependencies: Names,
    optional_dependencies: Names,
}

fn manifest_in(folder: &Path) -> Option<Manifest> {
    let text = rasp_write::read(&folder.join("package.json")).ok()?;
    serde_json::from_slice(&text).ok()
}

struct Installed {
    user: String,
    name: String,
    found: String,
}

fn installed_for(folder: &Path, home: &Path) -> Vec<Installed> {
    let Some(manifest) = manifest_in(folder) else {
        return Vec::new();
    };
    let Manifest {
        name: user,
        dependencies,
        dev_dependencies,
        optional_dependencies,
        ..
    } = manifest;
    let names: BTreeSet<String> = [dependencies, dev_dependencies, optional_dependencies]
        .into_iter()
        .flat_map(Names::into_keys)
        .collect();
    let above = || folder.ancestors().take_while(|at| at.starts_with(home));
    names
        .into_iter()
        .map(|name| {
            let found = above().find_map(|at| manifest_in(&at.join(MODULES).join(&name)));
            let found = found.unwrap_or_default();
            Installed {
                user: user.clone(),
                found: format!("{}@{}", found.name, found.version),
                name,
            }
        })
        .collect()
}

fn is_in(lock: &str, installed: &Installed) -> bool {
    let Installed { user, name, found } = installed;
    let after = |key: &str| {
        let start = format!("\"{key}\": [\"");
        let at = memchr::memmem::find(lock.as_bytes(), start.as_bytes())?;
        lock.get(at + start.len()..)
    };
    let locked = after(&format!("{user}/{name}")).or_else(|| after(name));
    locked.is_some_and(|locked| {
        let is_of_the_workspace = locked
            .strip_prefix(name.as_str())
            .is_some_and(|source| source.starts_with("@workspace:"));
        let is_the_same = locked
            .strip_prefix(found.as_str())
            .is_some_and(|rest| rest.starts_with('"'));
        is_of_the_workspace || is_the_same
    })
}

pub(super) fn add(around: &Around, all: &mut Vec<u8>, node: &Node, home: &Path, lock: &Path) {
    let folders = node.dir.ancestors();
    let folders: Vec<&Path> = folders.take_while(|at| at.starts_with(home)).collect();
    if !folders.iter().any(|at| at.join(MODULES).is_dir()) {
        return;
    }
    let installed: Vec<Installed> = folders
        .iter()
        .flat_map(|folder| installed_for(folder, home))
        .collect();
    let lines = installed.iter().map(|package| {
        let Installed { user, name, found } = package;
        format!("{user} {name} {found}\n")
    });
    let lines: String = lines.collect();
    let is_in_step = lock.ends_with(WITH_TEXT)
        && around.digest_of_a_tool(lock).is_ok_and(|digest| {
            let list = crate::cache::content(lines.as_bytes());
            let found = around.known(format!("{digest} holds {list:032x}"), || {
                let text = std::fs::read_to_string(lock).unwrap_or_default();
                installed
                    .iter()
                    .all(|package| is_in(&text, package))
                    .to_string()
            });
            found == "true"
        });
    if !is_in_step {
        all.extend(lines.as_bytes());
        all.push(0);
    }
}
