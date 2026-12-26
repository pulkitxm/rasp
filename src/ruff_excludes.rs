use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use ruff_workspace::configuration::Configuration;
use ruff_workspace::pyproject::settings_toml;
use ruff_workspace::resolver::{
    ConfigurationOrigin, ConfigurationTransformer, resolve_scoped_settings,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::config::{self, Config};
use crate::engine::{self, WalkEntry};
use crate::look;
use crate::survey::{Entry, Surveys};

#[derive(Debug, Default)]
pub(crate) struct Excluded {
    pub(crate) globs: Vec<String>,
    pub(crate) unreadable: Vec<Unreadable>,
}

pub(crate) fn excluded(
    root: &Path,
    config: &Config,
    targets: &[PathBuf],
    nested_configs: bool,
    surveys: &Surveys,
) -> Result<Excluded> {
    if let Some(excluded) = surveyed(root, config, targets, nested_configs, surveys) {
        return Ok(excluded);
    }
    let only_files = targets.iter().all(|target| look::is_file(target));
    let (mut excluded, kept) = listed(root, config, targets, only_files, nested_configs)?;
    if !config.files.vendored && (targets.is_empty() || !only_files) {
        excluded.globs.extend(vendored(root, targets, &kept));
    }
    Ok(excluded)
}

fn is_raspignore(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == ".raspignore")
}

fn surveyed(
    root: &Path,
    config: &Config,
    targets: &[PathBuf],
    nested_configs: bool,
    surveys: &Surveys,
) -> Option<Excluded> {
    let above = || {
        root.ancestors()
            .any(|dir| dir.join(".raspignore").is_file())
    };
    if targets != [root] || !config.files.exclude.is_empty() || above() {
        return None;
    }
    let survey = surveys.of(targets, config.files.vendored);
    if survey.files().iter().any(|file| is_raspignore(file.path())) {
        return None;
    }
    let mut pruned: HashMap<&Path, bool> = HashMap::new();
    let mut entered = |path| {
        let mut above = Path::ancestors(path).skip(1).take_while(|dir| *dir != root);
        !above.any(|dir| {
            *pruned
                .entry(dir)
                .or_insert_with(|| engine::is_pruned_name(root, dir, config.files.vendored))
        })
    };
    let holds_package = survey
        .named_dirs()
        .iter()
        .map(Entry::path)
        .any(|dir| engine::has_vendored_name(dir) && dir != root && entered(dir));
    if !config.files.vendored && holds_package {
        return None;
    }
    let files = || survey.files().iter().map(Entry::path);
    let unreadable = if nested_configs && files().any(|file| nests_config(root, file)) {
        unreadable_configs(&files(), entered, root, targets, false)
    } else {
        Vec::new()
    };
    let vendored = if config.files.vendored {
        &[]
    } else {
        engine::VENDORED
    };
    Some(Excluded {
        globs: unreadable
            .iter()
            .map(|config| literal(&config.dir))
            .chain(vendored.iter().map(|name| (*name).to_owned()))
            .collect(),
        unreadable,
    })
}

fn nests_config(root: &Path, path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name == "pyproject.toml" || name == "ruff.toml" || name == ".ruff.toml")
        && path.parent() != Some(root)
}

fn vendored(root: &Path, targets: &[PathBuf], kept: &[WalkEntry]) -> Vec<String> {
    let packages: HashSet<&str> = kept
        .iter()
        .filter(|entry| entry.is_dir && root != entry.path)
        .filter_map(|entry| entry.path.file_name()?.to_str())
        .filter(|name| engine::VENDORED.contains(name))
        .collect();
    let mut out: Vec<String> = engine::VENDORED
        .iter()
        .filter(|name| !packages.contains(*name))
        .map(|name| (*name).to_owned())
        .collect();
    if !packages.is_empty() {
        out.extend(
            engine::walk_with(&[root.to_path_buf()], targets, true, true, true)
                .iter()
                .filter(|entry| entry.is_dir && engine::is_vendored(&entry.path))
                .filter(|entry| !targets.iter().any(|target| target.starts_with(&entry.path)))
                .map(|entry| literal(&entry.path)),
        );
    }
    out
}

fn parents<'a>(targets: impl Iterator<Item = &'a PathBuf>) -> Vec<&'a Path> {
    let mut parents: Vec<&Path> = targets.filter_map(|target| target.parent()).collect();
    parents.dedup_by(|a, b| a.as_os_str() == b.as_os_str());
    parents
}

fn listed(
    root: &Path,
    config: &Config,
    targets: &[PathBuf],
    only_files: bool,
    nested_configs: bool,
) -> Result<(Excluded, Vec<WalkEntry>)> {
    let may_be_python =
        |path: &&PathBuf| crate::python::is_python(path) || !crate::oxlint::is_lintable(path);
    let dirs: FxHashSet<&Path> = root
        .ancestors()
        .chain(
            parents(targets.iter().filter(may_be_python))
                .into_iter()
                .flat_map(Path::ancestors),
        )
        .collect();
    let above = dirs.iter().any(|dir| dir.join(".raspignore").is_file());
    if config.files.exclude.is_empty() && !above && only_files {
        let excluded = Excluded {
            globs: Vec::new(),
            unreadable: if nested_configs {
                unreadable_configs(&std::iter::empty(), |_| true, root, targets, true)
            } else {
                Vec::new()
            },
        };
        return Ok((excluded, Vec::new()));
    }
    let start = [root.to_path_buf()];
    let kept = engine::walk_with(&start, targets, true, true, config.files.vendored);
    let unreadable = if nested_configs {
        let paths = kept.iter().map(|entry| entry.path.as_path());
        unreadable_configs(&paths, |_| true, root, targets, only_files)
    } else {
        Vec::new()
    };
    let mut out: Vec<String> = unreadable
        .iter()
        .map(|config| literal(&config.dir))
        .collect();
    let raspignore = above || kept.iter().any(|entry| is_raspignore(&entry.path));
    if config.files.exclude.is_empty() && !raspignore {
        let excluded = Excluded {
            globs: out,
            unreadable,
        };
        return Ok((excluded, kept));
    }
    let all = if raspignore {
        engine::walk_with(&start, targets, true, false, config.files.vendored)
    } else {
        Vec::new()
    };
    let tree = if raspignore { &all } else { &kept };
    let base = globset::escape(&dunce::simplified(root).to_string_lossy());
    for pattern in &config.files.exclude {
        let globs = config::exclude_globs(pattern);
        if !config::has_anchored_star(pattern) && passable(&globs, root, tree)? {
            out.extend(globs.iter().map(|glob| format!("{base}/{glob}")));
        } else {
            let matcher = config::globset(std::slice::from_ref(pattern))?;
            out.extend(
                tree.iter()
                    .filter(|entry| !entry.is_dir && relevant(&entry.path))
                    .filter(|entry| matcher.is_match(engine::relative(root, &entry.path)))
                    .map(|entry| literal(&entry.path)),
            );
        }
    }
    if raspignore {
        let paths: HashSet<&Path> = kept.iter().map(|entry| entry.path.as_path()).collect();
        out.extend(dropped(root, &all, &paths).iter().map(|path| literal(path)));
    }
    let excluded = Excluded {
        globs: out,
        unreadable,
    };
    Ok((excluded, kept))
}

#[derive(Debug, Clone)]
pub(crate) struct Unreadable {
    dir: PathBuf,
    config: PathBuf,
    reason: String,
    pub(crate) holds_python: bool,
}

impl Unreadable {
    pub(crate) fn covers(&self, path: &Path) -> bool {
        path.starts_with(&self.dir)
    }

    pub(crate) fn message(&self, root: &Path, undone: &str) -> String {
        format!(
            "the Python files under {} were not {undone}, because ruff cannot read {}: {}",
            engine::relative(root, &self.dir),
            engine::relative(root, &self.config),
            self.reason.lines().next().unwrap_or_default(),
        )
    }
}

struct Plain;

impl ConfigurationTransformer for Plain {
    fn transform(&self, config: Configuration) -> Configuration {
        config
    }
}

fn config_in(dir: &Path) -> Result<Option<PathBuf>> {
    ruff::once_a_file_is_free(|| settings_toml(dir))
}

fn configured_dirs<'a>(
    root: &Path,
    targets: &'a [PathBuf],
    only_files: bool,
) -> FxHashSet<&'a Path> {
    let mut starts: Vec<&Path> = Vec::new();
    let mut last = None;
    for target in targets {
        let is_file = only_files || target.is_file();
        if is_file && !crate::python::is_python(target) {
            continue;
        }
        let start = target.ancestors().nth(usize::from(is_file));
        if last.replace(start.map(Path::as_os_str)) != Some(start.map(Path::as_os_str)) {
            starts.extend(start.filter(|_| target.starts_with(root)));
        }
    }
    let mut met = FxHashSet::default();
    let mut folders = Vec::new();
    for start in &starts {
        let below_root = start.ancestors().take_while(|dir| *dir != root);
        folders.extend(below_root.take_while(|dir| met.insert(*dir)));
    }
    let configured = look::of_each(&folders, |dir| ruff::may_configure(dir));
    let plain = folders.into_iter().zip(configured);
    let mut known: FxHashMap<&Path, bool> =
        plain.filter(|(_, is_configured)| !is_configured).collect();
    starts
        .into_iter()
        .filter_map(|start| {
            start
                .ancestors()
                .take_while(|dir| *dir != root)
                .find(|dir| {
                    *known
                        .entry(dir)
                        .or_insert_with(|| !matches!(config_in(dir), Ok(None)))
                })
        })
        .collect()
}

fn unreadable_configs<'p>(
    paths: &(impl Iterator<Item = &'p Path> + Clone),
    mut entered: impl FnMut(&'p Path) -> bool,
    root: &Path,
    targets: &'p [PathBuf],
    only_files: bool,
) -> Vec<Unreadable> {
    let configs: FxHashSet<&Path> = paths
        .clone()
        .filter(|path| nests_config(root, path) && entered(path))
        .filter_map(|path| path.parent())
        .chain(configured_dirs(root, targets, only_files))
        .collect();
    let unreadable = |dir: &Path| {
        let error = match config_in(dir) {
            Ok(None) => return None,
            Ok(Some(config)) => {
                let origin = ConfigurationOrigin::Ancestor;
                ruff::once_a_file_is_free(|| resolve_scoped_settings(&config, &Plain, origin, None))
                    .err()?
            }
            Err(error) => error,
        };
        Some(Unreadable {
            holds_python: false,
            dir: dir.to_path_buf(),
            config: ["ruff.toml", ".ruff.toml"]
                .iter()
                .map(|name| dir.join(name))
                .find(|path| path.is_file())
                .unwrap_or_else(|| dir.join("pyproject.toml")),
            reason: error.chain().last().map_or_default(ToString::to_string),
        })
    };
    let one_by_one = || configs.iter().copied().filter_map(unreadable).collect();
    let beside = || configs.par_iter().copied().filter_map(unreadable).collect();
    let mut found: Vec<Unreadable> = if configs.len() < 2 {
        one_by_one()
    } else {
        crate::fmt::on_large_stacks(beside).unwrap_or_else(|_| one_by_one())
    };
    for config in &mut found {
        let covers = |path: &&Path| config.covers(path) && crate::python::is_python(path);
        config.holds_python = targets
            .iter()
            .map(PathBuf::as_path)
            .any(|path| covers(&path))
            || paths.clone().filter(covers).any(&mut entered);
    }
    found.sort_by(|a, b| a.config.cmp(&b.config));
    found
}

fn literal(path: &Path) -> String {
    globset::escape(&dunce::simplified(path).to_string_lossy())
}

fn relevant(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name == "pyproject.toml")
        || path
            .extension()
            .is_some_and(|ext| matches!(ext.to_str(), Some("py" | "pyi" | "pyw" | "ipynb" | "md")))
}

fn passable(globs: &[String], root: &Path, tree: &[WalkEntry]) -> Result<bool> {
    let Some(first) = globs.first() else {
        return Ok(true);
    };
    if first
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Ok(false);
    }
    if first.ends_with('*') || globs.len() > 1 {
        return Ok(true);
    }
    let matcher = single(first)?;
    Ok(!tree
        .iter()
        .any(|entry| entry.is_dir && matcher.is_match(engine::relative(root, &entry.path))))
}

fn single(glob: &str) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    _ = builder.add(Glob::new(glob).with_context(|| format!("bad glob `{glob}`"))?);
    Ok(builder.build()?)
}

fn dropped(root: &Path, all: &[WalkEntry], kept: &HashSet<&Path>) -> Vec<PathBuf> {
    let mut kept_below: HashMap<&Path, usize> = HashMap::new();
    let mut dropped_below: HashMap<&Path, usize> = HashMap::new();
    let files: Vec<&Path> = all
        .iter()
        .filter(|entry| !entry.is_dir && relevant(&entry.path))
        .map(|entry| entry.path.as_path())
        .collect();
    for file in &files {
        let counts = if kept.contains(file) {
            &mut kept_below
        } else {
            &mut dropped_below
        };
        for dir in file.ancestors().skip(1).take_while(|dir| *dir != root) {
            *counts.entry(dir).or_default() += 1;
        }
    }
    let gone = |dir: &Path| dropped_below.contains_key(dir) && !kept_below.contains_key(dir);
    let mut out: Vec<PathBuf> = files
        .iter()
        .filter(|file| !kept.contains(*file))
        .map(|file| {
            file.ancestors()
                .skip(1)
                .take_while(|dir| gone(dir))
                .last()
                .unwrap_or(file)
                .to_path_buf()
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}
