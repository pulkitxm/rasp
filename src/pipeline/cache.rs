use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::graph::Node;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Terraform,
    Protobuf,
}

impl Kind {
    const fn starts(self) -> &'static [&'static str] {
        match self {
            Self::Terraform => &[".tf", ".tf.json", ".tfvars"],
            Self::Protobuf => &[".proto"],
        }
    }

    const fn others(self) -> &'static [&'static str] {
        match self {
            Self::Terraform => &[".hcl", ".tflint.json", ".tfvars.json"],
            Self::Protobuf => &[
                "buf.yaml",
                "buf.mod",
                "buf.work.yaml",
                ".gitignore",
                ".ignore",
            ],
        }
    }

    fn reads(self, path: &Path, config: &crate::config::Config) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        ends(path, self.starts())
            || ends(path, self.others())
            || (self == Self::Terraform
                && (rasp_infra::tflint::is_partial(&name)
                    || (crate::tools::terraform::finds_unused(config)
                        && rasp_infra::tflint::is_helper(&name))))
    }
}

const DOWNLOADED: &[&str] = &[
    ".git",
    ".rasp",
    ".terraform",
    ".terragrunt-cache",
    "node_modules",
];

#[derive(Debug, Default)]
pub(crate) struct Around {
    commits: HashMap<PathBuf, Option<Result<String, ()>>>,
    digests: HashMap<(PathBuf, Kind), String>,
}

impl Around {
    pub(crate) fn commit(&mut self, loaded: &crate::config::Loaded) -> Option<Result<String, ()>> {
        let options = &loaded.config.lint.protobuf;
        let read = || {
            let commit = crate::tools::proto::compared_commit(&loaded.root, options)?;
            Some(commit.map_err(|_| ()))
        };
        let known = self.commits.entry(loaded.root.clone());
        known.or_insert_with(read).clone()
    }

    pub(crate) fn digest(
        &mut self,
        loaded: &crate::config::Loaded,
        files: &[PathBuf],
    ) -> Option<String> {
        let mut digest = String::new();
        for kind in [Kind::Terraform, Kind::Protobuf] {
            if files.iter().any(|file| ends(file, kind.starts())) {
                let known = self.digests.entry((loaded.root.clone(), kind));
                digest.push_str(known.or_insert_with(|| digest_of(loaded, kind)));
            }
        }
        (!digest.is_empty()).then_some(digest)
    }
}

fn ends(path: &Path, names: &[&str]) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    names.iter().any(|end| name.ends_with(end))
}

pub(crate) fn config_digest(root: &Path) -> String {
    let mut hasher = Sha256::new();
    for name in crate::config::FILE_NAMES {
        hasher.update(Sha256::digest(
            std::fs::read(root.join(name)).unwrap_or_default(),
        ));
    }
    hex(&hasher.finalize())
}

fn digest_of(loaded: &crate::config::Loaded, kind: Kind) -> String {
    let crate::config::Loaded { config, root } = loaded;
    let own = crate::cache::dir_inside(root).map(|dir| root.join(dir));
    let is_kept = move |entry: &ignore::DirEntry| {
        let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
        let is_own = own.as_ref().is_some_and(|own| entry.path() == own);
        !is_dir || !(is_own || DOWNLOADED.iter().any(|name| entry.file_name() == *name))
    };
    let mut found: Vec<PathBuf> = ignore::WalkBuilder::new(root)
        .standard_filters(false)
        .filter_entry(is_kept)
        .build()
        .filter_map(Result::ok)
        .map(ignore::DirEntry::into_path)
        .filter(|path| kind.reads(path, config) && path.is_file())
        .collect();
    if kind == Kind::Terraform {
        found.extend(crate::tools::terraform::config_file(
            root,
            &config.lint.terraform,
        ));
    }
    found.sort();
    let mut hasher = Sha256::new();
    for path in found {
        hasher.update(crate::engine::relative(root, &path));
        hasher.update([0]);
        hasher.update(Sha256::digest(std::fs::read(&path).unwrap_or_default()));
    }
    hex(&hasher.finalize())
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
) -> Result<(String, Vec<PathBuf>)> {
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
    let files = files.into_iter().map(|(_, path)| path).collect();
    Ok((hex(&hasher.finalize()), files))
}

#[derive(Debug)]
pub(crate) struct KeyParts<'a> {
    pub(crate) node: &'a Node,
    pub(crate) dep_keys: Vec<String>,
    pub(crate) inputs: String,
    pub(crate) config: String,
    pub(crate) extra: Vec<String>,
}

pub(crate) fn key(parts: &KeyParts<'_>) -> Result<String> {
    let mut hasher = Sha256::new();
    let spec = serde_json::to_string(&parts.node.spec)?;
    let mut env: BTreeMap<&str, String> = BTreeMap::new();
    for name in &parts.node.spec.pass_env {
        drop(env.insert(name, std::env::var(name).unwrap_or_default()));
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

    pub(crate) fn load(&self, key: &str) -> Option<Record> {
        let text = std::fs::read_to_string(self.record_path(key)).ok()?;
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

    pub(crate) fn store(&self, node: &Node, record: &mut Record) -> Result<()> {
        self.prepare()?;
        if !node.spec.outputs.is_empty() {
            let produced = Patterns::new(&node.spec.outputs)?;
            let target = self.outputs_dir(&record.key);
            if target.exists() {
                std::fs::remove_dir_all(&target)?;
            }
            for (relative, path) in walk(&node.dir, false) {
                if !produced.matches(&relative) {
                    continue;
                }
                let destination = target.join(&relative);
                if let Some(parent) = destination.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                _ = std::fs::copy(&path, &destination)
                    .with_context(|| format!("cannot cache output {}", path.display()))?;
                record.outputs.push(relative);
            }
        }
        let path = self.record_path(&record.key);
        let staging = path.with_extension("json.tmp");
        std::fs::write(&staging, serde_json::to_vec(record)?)?;
        std::fs::rename(&staging, &path)?;
        Ok(())
    }

    pub(crate) fn restore(&self, node: &Node, record: &Record) -> Result<usize> {
        let source = self.outputs_dir(&record.key);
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
        let mut removed = false;
        for entry in entries {
            let path = entry?.path();
            if path
                .file_name()
                .is_some_and(|name| name == "results" || name == crate::cache::CARGO_TARGET)
            {
                continue;
            }
            if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            }
            .with_context(|| format!("cannot remove {}", path.display()))?;
            removed = true;
        }
        drop(std::fs::remove_dir(&self.dir));
        Ok(removed)
    }
}
