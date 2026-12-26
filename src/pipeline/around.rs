use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use sha2::{Digest as _, Sha256};

use super::config::Step;
use super::graph::Node;
use crate::output::hex;

const READ_TOGETHER: [&[&str]; 4] = [
    &[".tf", ".tofu", ".tf.json", ".tofu.json", ".tfvars", ".hcl"],
    &[".proto", "buf.yaml", "buf.mod", "buf.work.yaml"],
    &[".sh", ".bash", ".ksh", ".dash", ".bats"],
    &[
        ".c", ".h", ".cc", ".hh", ".cpp", ".hpp", ".cxx", ".hxx", ".c++", ".h++", ".inl", ".ipp",
        ".tpp",
    ],
];

const SCRIPTS_AND_PAGES: [&str; 11] = [
    "js", "cjs", "mjs", "jsx", "ts", "cts", "mts", "tsx", "md", "mdx", "markdown",
];

const SCRIPTS_WITH_SETTINGS: [&str; 4] = [
    ".prettierrc.",
    "prettier.config.",
    "oxlint.config.",
    "oxfmt.config.",
];

fn may_hold_settings(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let extension = path.extension().unwrap_or_default();
    !SCRIPTS_AND_PAGES.iter().any(|other| extension == *other)
        || SCRIPTS_WITH_SETTINGS
            .iter()
            .any(|start| name.starts_with(start))
}

pub(super) fn top(root: &Path) -> PathBuf {
    let repository = root.ancestors().find(|dir| dir.join(".git").exists());
    repository.unwrap_or(root).to_path_buf()
}

pub(super) fn applies(node: &Node, top: &Path) -> bool {
    node.spec.step.is_some()
        && node.spec.run.is_none()
        && node.spec.inputs.is_none()
        && node.dir != top
        && node.dir.starts_with(top)
}

pub(super) fn others(node: &Node, files: &[String]) -> Vec<String> {
    if node.spec.step != Some(Step::Lint) {
        return Vec::new();
    }
    READ_TOGETHER
        .iter()
        .filter(|kind| {
            files
                .iter()
                .any(|file| kind.iter().any(|end| file.ends_with(end)))
        })
        .flat_map(|kind| kind.iter().map(|end| format!("**/*{end}")))
        .collect()
}

fn named(value: &toml::Value, root: &Path, files: &mut Vec<PathBuf>) {
    match value {
        toml::Value::String(name) => {
            files.extend(Some(root.join(name)).filter(|path| path.is_file()));
        }
        toml::Value::Array(values) => {
            for value in values {
                named(value, root, files);
            }
        }
        toml::Value::Table(values) => {
            for value in values.values() {
                named(value, root, files);
            }
        }
        _ => {}
    }
}

fn add(hasher: &mut Sha256, top: &Path, mut files: Vec<PathBuf>) -> Result<()> {
    files.sort();
    for path in files {
        let content = match super::cache::digest(&path) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(anyhow::Error::new(error))
                    .with_context(|| format!("cannot read {}", path.display()));
            }
        };
        hasher.update(crate::engine::relative(top, &path).as_bytes());
        hasher.update([0]);
        hasher.update(content.as_bytes());
        hasher.update([0]);
    }
    Ok(())
}

pub(super) fn above(top: &Path, dir: &Path, root: &Path, config: &str) -> Result<String> {
    let mut hasher = Sha256::new();
    let mut configs = Vec::new();
    if let Ok(config) = config.parse::<toml::Table>() {
        for (_, value) in config.iter().filter(|(name, _)| *name != "tasks") {
            named(value, root, &mut configs);
        }
    }
    add(&mut hasher, top, configs)?;
    let folders = dir.ancestors().skip(1);
    for folder in folders.take_while(|folder| folder.starts_with(top)) {
        let files = ignore::WalkBuilder::new(folder)
            .hidden(false)
            .ignore(false)
            .max_depth(Some(1))
            .build()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_some_and(|kind| !kind.is_dir()))
            .map(ignore::DirEntry::into_path)
            .filter(|path| may_hold_settings(path) && path.is_file());
        add(&mut hasher, top, files.collect())?;
    }
    Ok(hex(&hasher.finalize()))
}
