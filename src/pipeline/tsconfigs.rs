use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::around::Around;
use super::programs;

const MOST: usize = 1000;
const REFERENCE: char = '>';

const OF_PYRIGHT: &str = "pyrightconfig.json";

fn is_a_config(path: &Path) -> bool {
    let name = programs::name_of(path);
    let is_json = path.extension().is_some_and(|ending| ending == "json");
    is_json && (name.starts_with("tsconfig") || name.starts_with("jsconfig")) || name == OF_PYRIGHT
}

fn names_in(text: &str, may_name_packages: bool) -> Vec<String> {
    let text = text.trim_start_matches('\u{feff}');
    let Ok(config) = crate::deep_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let is_a_path =
        |name: &&str| !may_name_packages || name.starts_with('.') || Path::new(name).is_absolute();
    let bases = match config.get("extends") {
        Some(Value::Array(bases)) => bases.iter().collect(),
        base => Vec::from_iter(base),
    };
    let bases = bases.into_iter().filter_map(Value::as_str);
    let references = config.get("references").and_then(Value::as_array);
    let references = references.into_iter().flatten();
    let references = references.filter_map(|reference| reference.get("path")?.as_str());
    bases
        .filter(is_a_path)
        .map(ToOwned::to_owned)
        .chain(references.map(|name| format!("{REFERENCE}{name}")))
        .collect()
}

fn found(folder: &Path, name: &str) -> Option<PathBuf> {
    let path = crate::canonical::without_parents(&folder.join(name));
    let with_an_ending = PathBuf::from(format!("{}.json", path.display()));
    [with_an_ending, path.join("tsconfig.json"), path]
        .into_iter()
        .find(|path| path.is_file())
}

#[derive(Debug, Default)]
pub(super) struct Configs {
    files: BTreeSet<PathBuf>,
    projects: BTreeSet<PathBuf>,
}

impl Configs {
    pub(super) fn of(around: &Around, folder: &Path) -> Self {
        let own = programs::listed(folder).into_iter();
        let mut left: Vec<(PathBuf, bool)> = own
            .filter(|path| is_a_config(path))
            .map(|path| {
                let may_name_packages = programs::name_of(&path) != OF_PYRIGHT;
                (path, may_name_packages)
            })
            .collect();
        let mut configs = Self::default();
        while let Some((config, may_name_packages)) = left.pop() {
            if configs.files.len() == MOST || !configs.files.insert(config.clone()) {
                continue;
            }
            let Ok(digest) = around.digest_of_a_tool(&config) else {
                continue;
            };
            let kind = if may_name_packages { "names" } else { "paths" };
            let names = around.known(format!("{digest} {kind}"), || {
                let text = std::fs::read_to_string(&config).unwrap_or_default();
                names_in(&text, may_name_packages).join("\n")
            });
            let beside = config.parent().unwrap_or(folder);
            for name in names.lines() {
                let reference = name.strip_prefix(REFERENCE);
                let Some(path) = found(beside, reference.unwrap_or(name)) else {
                    continue;
                };
                if reference.is_some() {
                    configs
                        .projects
                        .extend(path.parent().map(Path::to_path_buf));
                }
                left.push((path, may_name_packages));
            }
        }
        configs
    }

    pub(super) fn add_to(&self, all: &mut Vec<u8>, around: &Around) {
        for config in &self.files {
            programs::add_file(around, all, config);
        }
    }

    pub(super) fn projects_beside(self, folder: &Path) -> impl Iterator<Item = PathBuf> {
        let projects = self.projects.into_iter();
        projects.filter(move |project| !project.starts_with(folder) && !folder.starts_with(project))
    }
}
