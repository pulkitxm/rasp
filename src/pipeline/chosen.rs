use std::path::PathBuf;

use super::graph::Node;
use super::programs::{self, Names, Tools};

const ABOVE: [(&str, &[&str]); 7] = [
    (
        "cargo",
        &[
            ".cargo/config.toml",
            ".cargo/config",
            "rust-toolchain.toml",
            "rust-toolchain",
        ],
    ),
    ("go", &["go.work"]),
    ("java", &[".java-version", ".sdkmanrc"]),
    ("node", &[".node-version", ".nvmrc"]),
    ("php", &[".php-version"]),
    ("python", &[".python-version"]),
    ("ruby", &[".ruby-version"]),
];
const ABOVE_FOR_ALL: [&str; 4] = [".mise.toml", ".tool-versions", "mise.toml", ".envrc"];
const SHELLS: [&str; 3] = ["bash", "pwsh", "sh"];
const AT_HOME: [(&str, &str, &str, &[&str]); 2] = [
    ("cargo", "CARGO_HOME", ".cargo", &["config.toml", "config"]),
    (
        "gradle",
        "GRADLE_USER_HOME",
        ".gradle",
        &["gradle.properties", "init.gradle", "init.gradle.kts"],
    ),
];

pub(super) fn settings_above(node: &Node, tools: &Tools, is_early: bool) -> Vec<PathBuf> {
    let has_a_tool = is_early
        || tools
            .iter()
            .any(|(name, tool)| !SHELLS.contains(&name.as_str()) && tool.was_found());
    let wanted = ABOVE
        .iter()
        .filter(|(tool, _)| is_early || tools.contains_key(*tool))
        .flat_map(|(_, files)| files.iter())
        .chain(ABOVE_FOR_ALL.iter().filter(|_| has_a_tool));
    let wanted: Vec<&str> = wanted.copied().collect();
    node.dir
        .ancestors()
        .take_while(|_| !wanted.is_empty())
        .flat_map(|folder| wanted.iter().map(move |file| folder.join(file)))
        .filter(|file| file.is_file())
        .collect()
}

pub(super) fn settings_at_home(tools: &Tools) -> impl Iterator<Item = PathBuf> {
    let started = AT_HOME
        .iter()
        .filter(|(tool, ..)| tools.contains_key(*tool));
    started.flat_map(|(_, variable, usual, files)| {
        let home =
            crate::variables::path(variable).or_else(|| Some(std::env::home_dir()?.join(usual)));
        let home = home.into_iter();
        home.flat_map(|home| files.iter().map(move |file| home.join(file)))
    })
}

pub(super) fn programs_of_the_task(node: &Node, names: &Names) -> Vec<PathBuf> {
    let path = node.spec.env.iter().find(|(name, _)| {
        name.as_str() == "PATH" || cfg!(windows) && name.eq_ignore_ascii_case("PATH")
    });
    let Some((_, path)) = path else {
        return Vec::new();
    };
    let folders: Vec<PathBuf> = std::env::split_paths(path)
        .map(|folder| node.dir.join(folder))
        .collect();
    names
        .iter()
        .flat_map(|name| programs::on_path(&folders, name))
        .collect()
}
