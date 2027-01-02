use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;
use globset::{Glob, GlobSetBuilder};
use twox_hash::XxHash3_128;

use super::around;
use super::cache;
use super::config::Step;
use super::graph::Node;
use super::machine::JAVA_HOME;
use super::programs::{self, Names};
use super::{Loaded, commit_of, commits_of_range, up_to_repository};
use crate::script::ScriptKind;

const FAMILIES: [&str; 15] = [
    "ASDF_",
    "BUNDLE_",
    "GEM_",
    "HADOLINT_",
    "KTLINT_",
    "LC_",
    "LYCHEE_",
    "MAGO_",
    "RBENV_",
    "RUBOCOP_",
    "RUBY",
    "RUFF_",
    "SHELLCHECK_",
    "SWIFTLINT_",
    "TFLINT_",
];
const VARIABLES: [&str; 42] = [
    "CARGO_HOME",
    "CLASSPATH",
    "CPATH",
    "CPLUS_INCLUDE_PATH",
    "C_INCLUDE_PATH",
    "INCLUDE",
    "JAVA_TOOL_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "LANG",
    "LANGUAGE",
    "NODE_OPTIONS",
    "NODE_PATH",
    "OBJC_INCLUDE_PATH",
    "OPENJ9_JAVA_OPTIONS",
    "OXLINT_TSGOLINT_PATH",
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
    "RASP_TOOLS_DIR",
    "RASP_TOOLS_MIRROR",
    "RUSTUP_HOME",
    "SDKROOT",
    "VIRTUAL_ENV",
    "_JAVA_OPTIONS",
];
pub(super) const SIGN: &str = "drizzle.config.";
const HOME_CONFIGS: [&str; 26] = [
    ".cargo/config",
    ".cargo/config.toml",
    ".hadolint.yaml",
    ".rubocop.yml",
    ".rustfmt.toml",
    ".shellcheckrc",
    "AppData/Roaming/go/env",
    "Library/Application Support/go/env",
    "Library/Application Support/rustfmt/.rustfmt.toml",
    "Library/Application Support/rustfmt/rustfmt.toml",
    "mago.json",
    "mago.toml",
    "mago.yaml",
    "mago.yml",
    "rustfmt.toml",
    ".config/go/env",
    ".config/hadolint.yaml",
    ".config/mago.json",
    ".config/mago.toml",
    ".config/mago.yaml",
    ".config/mago.yml",
    ".config/rubocop/config.yml",
    ".config/ruff/ruff.toml",
    ".config/rustfmt/.rustfmt.toml",
    ".config/rustfmt/rustfmt.toml",
    ".config/shellcheckrc",
];

fn variables() -> &'static str {
    static FOUND: OnceLock<String> = OnceLock::new();
    FOUND.get_or_init(read_variables)
}

fn is_a_credential(name: &str) -> bool {
    name.starts_with("GEM_HOST_")
        || name.strip_prefix("BUNDLE_").is_some_and(|setting| {
            setting.contains("__")
                && !["BUILD__", "LOCAL__", "MIRROR__"]
                    .iter()
                    .any(|start| setting.starts_with(start))
        })
}

fn is_read_by_a_tool(name: &OsStr) -> bool {
    let text = name.to_string_lossy();
    VARIABLES.contains(&&*text)
        || FAMILIES.iter().any(|family| text.starts_with(family)) && !is_a_credential(&text)
}

fn clock_of(step: Step, files: &[String]) -> Option<OsString> {
    let reads_it = step == Step::Lint
        && files
            .iter()
            .any(|file| crate::tools::cfamily::is_c_family(file));
    reads_it.then(|| std::env::var_os("SOURCE_DATE_EPOCH"))?
}

fn read_variables() -> String {
    let mut found: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(name, _)| is_read_by_a_tool(name))
        .collect();
    found.sort_unstable();
    format!("{found:?}")
}

fn programs_of(step: Step, dir: &Path, files: &[String]) -> Names {
    let names: &[&str] = match step {
        Step::Audit => &["node", "npm", programs::BROWSERS],
        Step::Fmt => &["node"],
        Step::Lint => &[],
        _ => return Names::new(),
    };
    let mut programs: BTreeSet<&str> = names.iter().copied().collect();
    for file in files {
        let name = file.rsplit('/').next().unwrap_or(file);
        programs.extend(crate::tools::programs_for(name));
        if step == Step::Lint && crate::oxlint::is_lintable(Path::new(name)) {
            programs.extend(["bun", "deno", "node"]);
        }
        programs.extend(match crate::script::of_file(&dir.join(file)) {
            Some(ScriptKind::Ruby) => crate::tools::programs_for("a.rb"),
            Some(ScriptKind::JavaScript) if step == Step::Lint => &["bun", "deno", "node"],
            _ => &[],
        });
    }
    programs.into_iter().map(ToOwned::to_owned).collect()
}

fn tools(step: Step, loaded: &Loaded, dir: &Path, files: &[String]) -> String {
    let around = &loaded.around;
    let mut programs = programs_of(step, dir, files);
    let mut seen = Vec::new();
    if has_signs(step) {
        let named = VARIABLES
            .iter()
            .filter(|name| name.starts_with("RASP_"))
            .filter_map(|name| Some(PathBuf::from(std::env::var_os(name)?)));
        for file in named {
            if file.parent() == Some(Path::new("")) {
                _ = programs.insert(file.to_string_lossy().into_owned());
            }
            if file.is_file() {
                programs::add_file(around, &mut seen, &file);
            }
        }
    }
    let tools = programs::tools(around, programs);
    if tools.contains_key("java")
        && let Some(home) = std::env::var_os(JAVA_HOME)
    {
        seen.extend(home.as_encoded_bytes());
        seen.push(0);
    }
    for tool in tools.values() {
        seen.extend(&tool.seen);
    }
    format!("{:032x}", XxHash3_128::oneshot(&seen))
}

fn moved_from_home(name: &str) -> Option<PathBuf> {
    let (folder, file) = name.split_once('/')?;
    let variable = match folder {
        ".cargo" => "CARGO_HOME",
        ".config" => "XDG_CONFIG_HOME",
        _ => return None,
    };
    Some(PathBuf::from(std::env::var_os(variable)?).join(file))
}

fn at_home() -> Vec<(String, PathBuf)> {
    let home = std::env::home_dir();
    let known = HOME_CONFIGS.iter().flat_map(|name| {
        let moved = moved_from_home(name).map(|path| (format!("moved/{name}"), path));
        let usual = home.as_ref().map(|home| home.join(name));
        moved
            .into_iter()
            .chain(usual.map(|path| (format!("~/{name}"), path)))
    });
    let of_go = std::env::var_os("GOENV").map(PathBuf::from);
    let of_go = of_go.map(|path| ("GOENV".to_owned(), path));
    let of_shfmt = rasp_shell::user_file();
    let of_shfmt = of_shfmt.map(|path| ("~/shfmt/editorconfig".to_owned(), path));
    known
        .chain(of_go)
        .chain(of_shfmt)
        .filter(|(_, path)| path.is_file())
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

fn folders_above<'a>(node: &'a Node, loaded: &'a Loaded) -> impl Iterator<Item = &'a Path> {
    let top = up_to_repository(&loaded.root)
        .last()
        .filter(|top| top.join(".git").exists())
        .unwrap_or(&loaded.root);
    let above = node.dir.ancestors().skip(1);
    above.take_while(move |dir| dir.starts_with(top))
}

fn above(
    node: &Node,
    step: Step,
    loaded: &Loaded,
    files: &[String],
) -> Result<Vec<(String, PathBuf)>> {
    let is_sign = |path: &Path| {
        let name = path.file_name().map(OsStr::as_encoded_bytes);
        name.is_some_and(|name| name.starts_with(SIGN.as_bytes()))
    };
    let mut found = Vec::new();
    for dir in folders_above(node, loaded) {
        found.extend(loaded.around.files_in(dir)?.iter().cloned());
    }
    Ok(found
        .into_iter()
        .filter(|path| !has_signs(step) || !is_sign(path))
        .filter(|path| around::may_hold_settings_of(path, step, files))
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
        .flat_map(rasp_write::folder_if_allowed)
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

pub(super) const fn looks_at_the_project(step: Step) -> bool {
    reads_the_project(step) || matches!(step, Step::Spell)
}

fn named_in_configs(loaded: &Loaded) -> Vec<(String, PathBuf)> {
    let configs = loaded.configs.iter();
    let named = configs.flat_map(|(config, _)| {
        let named = around::named_in(config).into_iter();
        named.chain(around::named_by_config(config))
    });
    let named: BTreeSet<PathBuf> = named.collect();
    named
        .into_iter()
        .map(|path| (crate::engine::relative(&loaded.root, &path), path))
        .collect()
}

fn named_by_settings(
    node: &Node,
    loaded: &Loaded,
    files: &[String],
) -> Result<Vec<(String, PathBuf)>> {
    let own = files.iter().map(|file| node.dir.join(file)).collect();
    let named = around::named_by_settings(own).into_iter();
    let mut named: BTreeSet<PathBuf> = named.collect();
    for folder in folders_above(node, loaded) {
        let above = loaded.around.named_in_settings_of(folder)?;
        named.extend(above.iter().cloned());
    }
    Ok(named
        .into_iter()
        .map(|path| (crate::engine::relative(&loaded.root, &path), path))
        .collect())
}

fn files_beside(
    node: &Node,
    step: Step,
    loaded: &Loaded,
    files_of_step: &[String],
) -> Result<Vec<(String, PathBuf)>> {
    let mut files = at_home();
    files.extend(configs(node, loaded)?);
    if node.spec.inputs.is_none() {
        files.extend(named_in_configs(loaded));
        if has_signs(step) {
            files.extend(named_by_settings(node, loaded, files_of_step)?);
        }
        if step == Step::Env {
            files.extend(environment_files(node, loaded)?);
        }
    }
    Ok(files)
}

pub(super) fn files_around(
    node: &Node,
    step: Step,
    loaded: &Loaded,
    files: &[String],
) -> Result<Vec<(String, PathBuf)>> {
    let mut found = files_beside(node, step, loaded, files)?;
    if node.spec.inputs.is_none() {
        found.extend(above(node, step, loaded, files)?);
    }
    Ok(found)
}

pub(super) fn surroundings(
    node: &Node,
    step: Step,
    loaded: &Loaded,
    files: &[String],
) -> Result<Vec<String>> {
    let mut parts = vec![
        variables().to_owned(),
        tools(step, loaded, &node.dir, files),
    ];
    parts.push(cache::hash_files(&files_beside(
        node, step, loaded, files,
    )?)?);
    if node.spec.inputs.is_none() {
        if around::reads_settings_alone(step, files) {
            for folder in folders_above(node, loaded) {
                parts.push(loaded.around.settings_in(folder)?);
            }
        } else {
            parts.push(cache::hash_files(&above(node, step, loaded, files)?)?);
        }
    }
    parts.extend(clock_of(step, files).map(|clock| format!("{clock:?}")));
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
    Ok(parts)
}
