use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tempfile::TempDir;

use super::graph::Node;
use crate::cache::removal;
use crate::diagnostic::Diagnostic;
use crate::output::hex;

pub(crate) const DIR: &str = ".rasp/cache";

#[derive(Debug, Clone)]
pub(crate) struct Cache {
    pub(crate) dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Record {
    pub(crate) key: String,
    pub(crate) id: String,
    pub(crate) duration_ms: u128,
    pub(crate) log: String,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) outputs: Vec<String>,
    #[serde(default)]
    pub(crate) skipped: bool,
    pub(crate) folder: Option<String>,
}

#[derive(Debug)]
struct Patterns {
    include: GlobSet,
    exclude: GlobSet,
}

impl Patterns {
    fn new(patterns: &[String]) -> Result<Self> {
        let mut include = GlobSetBuilder::new();
        let mut exclude = GlobSetBuilder::new();
        for pattern in patterns {
            let (target, raw) = pattern
                .strip_prefix('!')
                .map_or((&mut include, pattern.as_str()), |rest| {
                    (&mut exclude, rest)
                });
            let raw = raw.trim_start_matches("./");
            _ = target.add(
                Glob::new(raw)
                    .with_context(|| format!("bad glob `{pattern}` in task inputs or outputs"))?,
            );
            if !raw.contains('*') && !raw.ends_with('/') {
                _ = target.add(Glob::new(&format!("{raw}/**"))?);
            }
        }
        Ok(Self {
            include: include.build()?,
            exclude: exclude.build()?,
        })
    }

    fn matches(&self, relative: &str) -> bool {
        self.include.is_match(relative) && !self.exclude.is_match(relative)
    }
}

fn walk(dir: &Path, honor_ignore: bool) -> Vec<(String, PathBuf)> {
    let mut files: Vec<(String, PathBuf)> = ignore::WalkBuilder::new(dir)
        .hidden(false)
        .standard_filters(honor_ignore)
        .hidden(false)
        .filter_entry(|entry| {
            let name = entry.file_name();
            !(entry.depth() > 0
                && entry.file_type().is_some_and(|t| t.is_dir())
                && (name == ".git" || name == ".rasp"))
        })
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|t| !t.is_dir()))
        .filter_map(|entry| {
            let relative = entry.path().strip_prefix(dir).ok()?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            Some((relative, entry.path().to_path_buf()))
        })
        .collect();
    files.sort();
    files
}

pub(crate) fn hash_inputs(
    dir: &Path,
    inputs: &[String],
    outputs: &[String],
) -> Result<(String, Vec<String>)> {
    let include = Patterns::new(inputs)?;
    let produced = Patterns::new(outputs)?;
    let files: Vec<(String, PathBuf)> = walk(dir, true)
        .into_iter()
        .filter(|(relative, _)| include.matches(relative))
        .filter(|(relative, _)| outputs.is_empty() || !produced.matches(relative))
        .collect();
    let digests: Vec<Result<(String, String)>> = files
        .par_iter()
        .map(|(relative, path)| {
            let read =
                || std::fs::read(path).with_context(|| format!("cannot read {}", path.display()));
            let bytes = match std::fs::read_link(path) {
                Ok(target) => {
                    let mut bytes = format!("symlink {}\0", target.to_string_lossy()).into_bytes();
                    if std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
                        bytes.extend(read()?);
                    }
                    bytes
                }
                Err(_) => read()?,
            };
            Ok((relative.clone(), hex(&Sha256::digest(&bytes))))
        })
        .collect();
    let mut hasher = Sha256::new();
    for digest in digests {
        let (relative, content) = digest?;
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        hasher.update(content.as_bytes());
        hasher.update([0]);
    }
    let names = files.into_iter().map(|(relative, _)| relative).collect();
    Ok((hex(&hasher.finalize()), names))
}

#[derive(Debug)]
pub(crate) struct KeyParts<'a> {
    pub(crate) node: &'a Node,
    pub(crate) dep_keys: Vec<String>,
    pub(crate) inputs: String,
    pub(crate) config: String,
    pub(crate) extra: Vec<String>,
}

const TOOLCHAIN: [&str; 20] = [
    "CARGO_ENCODED_RUSTFLAGS",
    "CGO_ENABLED",
    "CLIPPY_CONF_DIR",
    "GO111MODULE",
    "GOAMD64",
    "GOARCH",
    "GOARM",
    "GOARM64",
    "GOENV",
    "GOEXPERIMENT",
    "GOFLAGS",
    "GOOS",
    "GOTOOLCHAIN",
    "GOWORK",
    "RUSTC",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_WRAPPER",
    "RUSTFLAGS",
    "RUSTUP_TOOLCHAIN",
    crate::strict::VARIABLE,
];

fn is_cargo_setting(name: &str) -> bool {
    const WITHOUT_EFFECT: [&str; 3] = [
        "CARGO_BUILD_JOBS",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_TARGET_DIR",
    ];
    ["CARGO_BUILD_", "CARGO_PROFILE_", "CARGO_TARGET_"]
        .iter()
        .any(|start| name.starts_with(start))
        && !WITHOUT_EFFECT.contains(&name)
}

pub(crate) fn key(parts: &KeyParts<'_>) -> Result<String> {
    let mut hasher = Sha256::new();
    let spec = serde_json::to_string(&parts.node.spec)?;
    let mut env: BTreeMap<&str, String> = BTreeMap::new();
    for name in &parts.node.spec.pass_env {
        drop(env.insert(name, std::env::var(name).unwrap_or_default()));
    }
    for name in TOOLCHAIN {
        if let Ok(value) = std::env::var(name) {
            drop(env.insert(name, value));
        }
    }
    let settings: BTreeMap<String, String> = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .filter(|(name, _)| is_cargo_setting(name))
        .collect();
    for (name, value) in &settings {
        drop(env.insert(name, value.clone()));
    }
    for item in [
        env!("CARGO_PKG_VERSION"),
        parts.node.id.as_str(),
        spec.as_str(),
        parts.inputs.as_str(),
        parts.config.as_str(),
        serde_json::to_string(&env)?.as_str(),
    ] {
        hasher.update(item.as_bytes());
        hasher.update([0]);
    }
    let mut deps = parts.dep_keys.clone();
    deps.sort();
    for item in deps.iter().chain(&parts.extra) {
        hasher.update(item.as_bytes());
        hasher.update([0]);
    }
    Ok(hex(&hasher.finalize()))
}

impl Cache {
    pub(crate) fn new(root: &Path) -> Self {
        let dir = crate::cache::configured_dir(root).unwrap_or_else(|| root.join(DIR));
        Self { dir }
    }

    fn record_path(&self, key: &str) -> PathBuf {
        self.dir.join("runs").join(format!("{key}.json"))
    }

    fn outputs_dir(&self, key: &str) -> PathBuf {
        self.dir.join("outputs").join(key)
    }

    fn remove_replaced(&self, record: &Record, replaced: Option<&str>) {
        let Ok(entries) = std::fs::read_dir(self.outputs_dir(&record.key)) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let (name, path) = (entry.file_name(), entry.path());
            let used = record.folder.as_deref().is_some_and(|used| name == used);
            let old = replaced.is_some_and(|replaced| name == replaced)
                || crate::cache::older_than(&path, crate::cache::KEEP_UNFINISHED);
            if old && !used {
                drop(std::fs::remove_dir_all(path));
            }
        }
    }

    pub(crate) fn load(&self, key: &str) -> Option<Record> {
        let text = crate::cache::read_shared(&self.record_path(key)).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn prepare(&self) -> Result<()> {
        std::fs::create_dir_all(self.dir.join("runs"))
            .with_context(|| format!("cannot create {}", self.dir.display()))?;
        let ignore = self.dir.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n")?;
        }
        Ok(())
    }

    fn copy_outputs(&self, node: &Node, record: &mut Record) -> Result<Option<TempDir>> {
        if node.spec.outputs.is_empty() {
            return Ok(None);
        }
        let produced = Patterns::new(&node.spec.outputs)?;
        let all = self.outputs_dir(&record.key);
        std::fs::create_dir_all(&all)?;
        let target = crate::cache::readable_by_all(0o777).tempdir_in(&all)?;
        let cache = dunce::canonicalize(&self.dir)?;
        for (relative, path) in walk(&dunce::canonicalize(&node.dir)?, false) {
            if !produced.matches(&relative) || path.starts_with(&cache) {
                continue;
            }
            let destination = target.path().join(&relative);
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            _ = std::fs::copy(&path, &destination)
                .with_context(|| format!("cannot cache output {}", path.display()))?;
            record.outputs.push(relative);
        }
        let name = target.path().file_name().map(OsStr::to_string_lossy);
        record.folder = name.map(Cow::into_owned);
        Ok(Some(target))
    }

    pub(crate) fn store(&self, node: &Node, record: &mut Record) -> Result<()> {
        let replaced = self.load(&record.key).and_then(|replaced| replaced.folder);
        let stored = self.store_new(node, record, replaced.as_deref());
        let changed = stored.as_ref().map_or_else(
            |_| std::fs::remove_file(self.record_path(&record.key)).is_ok(),
            |changed| *changed,
        );
        if changed {
            self.remove_replaced(record, replaced.as_deref());
        }
        stored.map(drop)
    }

    fn store_new(&self, node: &Node, record: &mut Record, replaced: Option<&str>) -> Result<bool> {
        self.prepare()?;
        let folder = self.copy_outputs(node, record)?;
        let path = self.record_path(&record.key);
        let dir = self.dir.join("runs");
        let changed = crate::cache::write_shared(&dir, &path, &serde_json::to_vec(record)?)?;
        if changed {
            drop(folder.map(TempDir::keep));
        } else if folder.is_some() {
            let kept = self.load(&record.key).and_then(|kept| kept.folder);
            anyhow::ensure!(
                kept.as_deref() != replaced,
                "cannot replace {}",
                path.display()
            );
        }
        Ok(changed)
    }

    pub(crate) fn restore(&self, node: &Node, record: &Record) -> Result<usize> {
        let source = self.outputs_dir(&record.key);
        let source = source.join(record.folder.as_deref().unwrap_or_default());
        let mut restored = 0;
        for relative in &record.outputs {
            let cached = source.join(relative);
            let destination = node.dir.join(relative);
            let bytes = std::fs::read(&cached).with_context(|| {
                format!(
                    "cached output {} is missing; rerun with --force",
                    cached.display()
                )
            })?;
            if std::fs::read(&destination).ok().as_deref() == Some(bytes.as_slice()) {
                continue;
            }
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            crate::write::replace(&destination, &bytes)?;
            restored += 1;
        }
        Ok(restored)
    }

    pub(crate) fn clean(&self) -> Result<bool> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Ok(false);
        };
        let paths = entries
            .map(|entry| Ok(entry?.path()))
            .collect::<Result<Vec<_>>>()?;
        let kept = [
            crate::cache::RESULTS,
            crate::cache::CARGO_TARGET,
            crate::cache::RUFF_CACHE,
        ];
        let mut removed = false;
        for path in paths {
            if (removal::is_aside(&path) && path.is_dir())
                || kept.iter().any(|kept| path.ends_with(kept))
            {
                continue;
            }
            if path.is_dir() {
                removal::folder(&path, removal::PATIENTLY)
            } else {
                removal::file(&path)
            }
            .with_context(|| format!("cannot remove {}", path.display()))?;
            removed = true;
        }
        drop(std::fs::remove_dir(&self.dir));
        Ok(removed)
    }
}
