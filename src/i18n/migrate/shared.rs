use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::Value;

use super::{LISTS, code_of};
use crate::i18n::discover;

const LOCKS: &[(&str, &str)] = &[
    ("pnpm-lock.yaml", "pnpm install"),
    ("yarn.lock", "yarn install"),
    ("bun.lock", "bun install"),
    ("bun.lockb", "bun install"),
    ("package-lock.json", "npm install"),
];

#[derive(Debug)]
pub(super) struct Package {
    pub(super) folder: PathBuf,
    pub(super) uses: Vec<PathBuf>,
}

pub(super) fn install_command(root: &Path) -> &'static str {
    let top = top_of(root);
    root.ancestors()
        .take_while(|folder| folder.starts_with(&top))
        .find_map(|folder| {
            let lock = LOCKS.iter().find(|(name, _)| folder.join(name).is_file())?;
            Some(lock.1)
        })
        .unwrap_or("npm install")
}

pub(super) fn top_of(root: &Path) -> PathBuf {
    let is_top = |folder: &&Path| {
        folder.join(".git").exists() || folder.join("pnpm-workspace.yaml").is_file()
    };
    root.ancestors().find(is_top).unwrap_or(root).to_path_buf()
}

pub(super) fn packages(root: &Path) -> Result<Vec<Package>> {
    let top = top_of(root);
    if top == root {
        return Ok(Vec::new());
    }
    let files = discover::code_files(&top, &crate::config::Config::default())?;
    let mut named: BTreeMap<String, (PathBuf, BTreeSet<String>)> = BTreeMap::new();
    for (path, _) in &files {
        if path.file_name().is_none_or(|name| name != "package.json") {
            continue;
        }
        let Some(folder) = path.parent() else {
            continue;
        };
        let json = crate::engine::read_text(path).ok();
        let json: Option<Value> = json.and_then(|text| serde_json::from_str(&text).ok());
        let Some(json) = json else {
            continue;
        };
        let lists = LISTS.iter().filter_map(|list| json.get(list)?.as_object());
        let needs = lists.flat_map(|list| list.keys().cloned()).collect();
        let name = json.get("name").and_then(Value::as_str);
        let name = if folder == root { Some("") } else { name };
        if let Some(name) = name {
            drop(named.insert(name.to_owned(), (folder.to_path_buf(), needs)));
        }
    }
    let mut open = vec![String::new()];
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    while let Some(name) = open.pop() {
        let Some((folder, needs)) = named.get(&name) else {
            continue;
        };
        if !seen.insert(name) {
            continue;
        }
        open.extend(needs.iter().cloned());
        if folder == root || *folder == top {
            continue;
        }
        let inside = files.iter().filter(|(path, _)| path.starts_with(folder));
        let uses: Vec<PathBuf> = inside
            .filter(|(path, _)| code_of(path).is_some_and(|text| super::code::names_package(&text)))
            .map(|(path, _)| path.clone())
            .collect();
        if !uses.is_empty() {
            found.push(Package {
                folder: folder.clone(),
                uses,
            });
        }
    }
    Ok(found)
}
