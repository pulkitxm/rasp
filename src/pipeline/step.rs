use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;
use globset::{Glob, GlobSetBuilder};

use super::cache;
use super::config::Step;
use super::graph::Node;
use super::{Loaded, commit_of, commits_of_range, up_to_repository};

const FAMILIES: [&str; 11] = [
    "BUNDLE_",
    "HADOLINT_",
    "KTLINT_",
    "LC_",
    "LYCHEE_",
    "MAGO_",
    "RUBOCOP_",
    "RUFF_",
    "SHELLCHECK_",
    "SWIFTLINT_",
    "TFLINT_",
];
const VARIABLES: [&str; 25] = [
    "JAVA_HOME",
    "LANG",
    "RASP_ACTIONLINT",
    "RASP_BUF",
    "RASP_CARGO",
    "RASP_CHECKSTYLE",
    "RASP_CLANG_TIDY",
    "RASP_DART",
    "RASP_GO",
    "RASP_GOOGLE_JAVA_FORMAT",
    "RASP_GOOGLE_JAVA_FORMAT_JAR",
    "RASP_HADOLINT",
    "RASP_JAVA",
    "RASP_KTLINT",
    "RASP_LYCHEE",
    "RASP_MAGO",
    "RASP_OFFLINE",
    "RASP_PMD",
    "RASP_RUBOCOP",
    "RASP_SHELLCHECK",
    "RASP_SHFMT",
    "RASP_TERRAFORM",
    "RASP_TFLINT",
    "RUSTUP_HOME",
    "VIRTUAL_ENV",
];
const TOOLS: [&str; 11] = [
    "bundle",
    "cargo",
    "clang-tidy",
    "dart",
    "go",
    "java",
    "node",
    "php",
    "ruby",
    "rustc",
    "swift",
];
pub(super) const SIGN: &str = "drizzle.config.";
const HOME_CONFIGS: [&str; 6] = [
    ".hadolint.yaml",
    ".rubocop.yml",
    ".shellcheckrc",
    ".config/hadolint.yaml",
    ".config/ruff/ruff.toml",
    ".config/shellcheckrc",
];

fn variables() -> &'static str {
    static FOUND: OnceLock<String> = OnceLock::new();
    FOUND.get_or_init(read_variables)
}

fn read_variables() -> String {
    let mut found: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(name, _)| {
            let bytes = name.as_encoded_bytes();
            VARIABLES.iter().any(|known| name == known)
                || FAMILIES
                    .iter()
                    .any(|family| bytes.starts_with(family.as_bytes()))
        })
        .collect();
    found.sort_unstable();
    format!("{found:?}")
}

fn stamp(path: &Path) -> Option<String> {
    let real = path.canonicalize().ok()?;
    let meta = real.metadata().ok()?;
    Some(format!(
        "{} {} {:?}",
        real.display(),
        meta.len(),
        meta.modified().ok()
    ))
}

fn tools() -> &'static str {
    static FOUND: OnceLock<String> = OnceLock::new();
    FOUND.get_or_init(|| {
        let rustup = std::env::var_os("RUSTUP_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(std::env::home_dir()?.join(".rustup")));
        TOOLS
            .iter()
            .filter_map(|name| crate::child::on_path(name))
            .chain(
                rustup.iter().flat_map(|home| {
                    ["settings.toml", "update-hashes"].map(|name| home.join(name))
                }),
            )
            .filter_map(|path| stamp(&path))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn at_home() -> Vec<(String, PathBuf)> {
    let shared = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let home = std::env::home_dir();
    HOME_CONFIGS
        .iter()
        .filter_map(|name| {
            let moved = name.strip_prefix(".config/").zip(shared.as_ref());
            let path = moved
                .map(|(rest, shared)| shared.join(rest))
                .or_else(|| Some(home.as_ref()?.join(name)))?;
            path.is_file().then(|| ((*name).to_owned(), path))
        })
        .collect()
}

fn values(args: &[String]) -> impl Iterator<Item = &str> {
    args.iter().filter_map(|arg| {
        if arg.starts_with('-') {
            arg.split_once('=').map(|(_, value)| value)
        } else {
            Some(arg.as_str())
        }
    })
}

fn compares(args: &[String]) -> bool {
    ["--changed", "--affected"]
        .iter()
        .any(|flag| args.iter().any(|arg| arg.split('=').next() == Some(*flag)))
}

pub(super) fn is_outside_the_files(node: &Node) -> bool {
    let args = &node.spec.args;
    args.iter()
        .any(|arg| matches!(arg.as_str(), "--staged" | "--process" | "--online"))
}

pub(super) fn named(node: &Node) -> Vec<String> {
    values(&node.spec.args)
        .filter(|value| node.dir.join(value).exists())
        .map(globset::escape)
        .collect()
}

pub(super) const fn has_signs(step: Step) -> bool {
    matches!(step, Step::Lint | Step::Fmt)
}

fn above(node: &Node, step: Step, loaded: &Loaded) -> Result<Vec<(String, PathBuf)>> {
    let is_sign = |path: &Path| {
        let name = path.file_name().map(std::ffi::OsStr::as_encoded_bytes);
        name.is_some_and(|name| name.starts_with(SIGN.as_bytes()))
    };
    let top = up_to_repository(&loaded.root)
        .last()
        .filter(|top| top.join(".git").exists())
        .unwrap_or(&loaded.root);
    let folders = node.dir.ancestors().skip(1);
    let folders = folders.take_while(|dir| dir.starts_with(top));
    let files: Vec<Vec<PathBuf>> = folders.map(cache::files_in).collect::<Result<_>>()?;
    Ok(files
        .into_iter()
        .flatten()
        .filter(|path| !has_signs(step) || !is_sign(path))
        .map(|path| (crate::engine::relative(&loaded.root, &path), path))
        .collect())
}

fn environment_files(node: &Node, loaded: &Loaded) -> Result<Vec<(String, PathBuf)>> {
    let config = &loaded.config.env;
    let mut globs = GlobSetBuilder::new();
    for pattern in config.files.iter().flatten() {
        _ = globs.add(Glob::new(pattern.trim_start_matches("./"))?);
    }
    let globs = globs.build()?;
    let mut found: Vec<PathBuf> = node
        .dir
        .ancestors()
        .take_while(|dir| dir.starts_with(&loaded.root))
        .flat_map(rasp_write::own_folder)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(".env"))
        .map(|entry| entry.path())
        .collect();
    if !globs.is_empty() {
        found.extend(
            cache::every_file(&loaded.root)?
                .into_iter()
                .filter(|(name, _)| globs.is_match(name))
                .map(|(_, path)| path),
        );
    }
    let named = config.schema.iter().chain(&config.example);
    found.extend(named.map(|name| loaded.root.join(name)));
    found.retain(|path| path.is_file());
    found.sort();
    found.dedup();
    Ok(found
        .into_iter()
        .map(|path| (crate::engine::relative(&loaded.root, &path), path))
        .collect())
}

fn configs(node: &Node, loaded: &Loaded) -> Result<Vec<(String, PathBuf)>> {
    let repository = node
        .dir
        .ancestors()
        .position(|at| at.join(".git").exists())
        .unwrap_or(usize::MAX);
    let below = if node.spec.inputs.is_some() {
        cache::folders(&node.dir)?
    } else {
        Vec::new()
    };
    let above = node.dir.ancestors().map(Path::to_path_buf).enumerate();
    Ok(above
        .chain(below.into_iter().map(|folder| (0, folder)))
        .flat_map(|(up, folder)| {
            let has_config = up <= repository && folder != loaded.root;
            let configs = crate::config::FILE_NAMES.iter().filter(move |_| has_config);
            let names = configs.copied().chain([crate::engine::RASPIGNORE]);
            names.map(|name| folder.join(name)).collect::<Vec<_>>()
        })
        .filter(|path| path.is_file())
        .map(|path| (crate::engine::relative(&loaded.root, &path), path))
        .collect())
}

pub(super) const fn reads_the_project(step: Step) -> bool {
    matches!(step, Step::Check | Step::Lint | Step::Schema)
}

pub(super) fn files_around(
    node: &Node,
    step: Step,
    loaded: &Loaded,
) -> Result<Vec<(String, PathBuf)>> {
    let mut found = at_home();
    found.extend(configs(node, loaded)?);
    if node.spec.inputs.is_none() {
        found.extend(above(node, step, loaded)?);
        if step == Step::Env {
            found.extend(environment_files(node, loaded)?);
        }
    }
    Ok(found)
}

pub(super) fn surroundings(node: &Node, step: Step, loaded: &Loaded) -> Result<Vec<String>> {
    let mut parts = vec![variables().to_owned(), tools().to_owned()];
    parts.push(cache::hash_files(&at_home())?);
    if compares(&node.spec.args) {
        parts.extend(
            std::iter::once("HEAD")
                .chain(values(&node.spec.args))
                .map(|name| {
                    commit_of(&loaded.root, name)
                        .or_else(|| commits_of_range(&loaded.root, name))
                        .unwrap_or_else(|| name.to_owned())
                }),
        );
    }
    parts.push(cache::hash_files(&configs(node, loaded)?)?);
    if node.spec.inputs.is_none() {
        parts.push(cache::hash_files(&above(node, step, loaded)?)?);
        if step == Step::Env {
            parts.push(cache::hash_files(&environment_files(node, loaded)?)?);
        }
    }
    Ok(parts)
}
