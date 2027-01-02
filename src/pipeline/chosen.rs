use std::path::{Path, PathBuf};

use super::around::Around;
use super::graph::Node;
use super::programs::{self, Names, Tools};
use super::started::Started;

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

fn add_if_there(around: &Around, all: &mut Vec<u8>, path: &Path) {
    if path.is_file() {
        programs::add_file(around, all, path);
    }
}

pub(super) fn add_settings(around: &Around, node: &Node, tools: &Tools, all: &mut Vec<u8>) {
    let has_a_tool = tools
        .iter()
        .any(|(name, tool)| !SHELLS.contains(&name.as_str()) && !tool.seen.is_empty());
    let wanted = ABOVE
        .iter()
        .filter(|(tool, _)| tools.contains_key(*tool))
        .flat_map(|(_, files)| files.iter())
        .chain(ABOVE_FOR_ALL.iter().filter(|_| has_a_tool));
    let wanted: Vec<&str> = wanted.copied().collect();
    let above = node.dir.ancestors().skip(1);
    for folder in above.take_while(|_| !wanted.is_empty()) {
        for file in &wanted {
            add_if_there(around, all, &folder.join(file));
        }
    }
    for (tool, variable, usual, files) in AT_HOME {
        if !tools.contains_key(tool) {
            continue;
        }
        let home =
            crate::variables::path(variable).or_else(|| Some(std::env::home_dir()?.join(usual)));
        for file in files {
            if let Some(home) = &home {
                add_if_there(around, all, &home.join(file));
            }
        }
    }
}

pub(super) fn add_programs_of_the_task(
    around: &Around,
    node: &Node,
    names: &Names,
    all: &mut Vec<u8>,
) {
    let path = node.spec.env.iter().find(|(name, _)| {
        name.as_str() == "PATH" || cfg!(windows) && name.eq_ignore_ascii_case("PATH")
    });
    let Some((_, path)) = path else {
        return;
    };
    let folders: Vec<PathBuf> = std::env::split_paths(path)
        .map(|folder| node.dir.join(folder))
        .collect();
    for name in names {
        for path in programs::on_path(&folders, name) {
            let mut started = Started::default();
            started.add(around, &path);
            all.extend(started.seen);
        }
    }
}
