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
use crate::engine::{self, Layout, WalkEntry, Walked};
use crate::look;
use crate::survey::{Entry, Surveys};

#[derive(Debug, Default)]
pub(crate) struct Excluded {
    pub(crate) globs: Vec<String>,
    pub(crate) unreadable: Vec<Unreadable>,
    pub(crate) walked: Option<Walked>,
}

pub(crate) fn excluded(
    homes: &config::Tree,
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
    let layout = Layout::of(root);
    let is_whole = targets.is_empty() || targets.iter().any(|target| target == root);
    let whole = is_whole.then_some(&layout);
    let (mut excluded, kept) = listed(
        homes,
        (root, config),
        targets,
        only_files,
        nested_configs,
        whole,
    )?;
    if !config.files.vendored && (targets.is_empty() || !only_files) {
        excluded.globs.extend(vendored(root, targets, &kept));
    }
    if is_whole && !kept.is_empty() {
        excluded.walked = Some(Walked {
            entries: kept,
            nested: layout.is_nested(),
        });
    }
    Ok(excluded)
}

const YARN_RELEASES: &str = "**/.yarn/releases";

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
        unreadable_configs(&files(), entered, (root, targets, false), &GlobSet::empty())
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
            .map(Unreadable::glob)
            .chain(vendored.iter().map(|name| (*name).to_owned()))
            .chain((!config.files.vendored).then(|| YARN_RELEASES.to_owned()))
            .collect(),
        unreadable,
        walked: None,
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
        .chain([YARN_RELEASES.to_owned()])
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
    homes: &config::Tree,
    (root, config): (&Path, &Config),
    targets: &[PathBuf],
    only_files: bool,
    nested_configs: bool,
    whole: Option<&Layout<'_>>,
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
    let left_out = config::globset(&config.files.exclude)?;
    let above = dirs.iter().any(|dir| dir.join(".raspignore").is_file());
    if config.files.exclude.is_empty() && !above && only_files {
        let excluded = Excluded {
            globs: Vec::new(),
            unreadable: if nested_configs {
                let above = (root, targets, true);
                unreadable_configs(&std::iter::empty(), |_| true, above, &left_out)
            } else {
                Vec::new()
            },
            walked: None,
        };
        return Ok((excluded, Vec::new()));
    }
    let start = [root.to_path_buf()];
    let vendored = config.files.vendored;
    let kept = whole.map_or_else(
        || engine::walk_with(&start, targets, true, true, vendored),
        |layout| engine::walk_all(&start, targets, vendored, layout),
    );
    let unreadable = if nested_configs {
        let paths = kept.iter().map(|entry| entry.path.as_path());
        unreadable_configs(&paths, |_| true, (root, targets, only_files), &left_out)
    } else {
        Vec::new()
    };
    let mut out: Vec<String> = unreadable.iter().map(Unreadable::glob).collect();
    let raspignore = above || kept.iter().any(|entry| is_raspignore(&entry.path));
    if config.files.exclude.is_empty() && !raspignore {
        let excluded = Excluded {
            globs: out,
            unreadable,
            walked: None,
        };
        return Ok((excluded, kept));
    }
    let all = if raspignore {
        engine::walk_with(&start, targets, true, false, vendored)
    } else {
        Vec::new()
    };
    let tree = if raspignore { &all } else { &kept };
    let base = globset::escape(&dunce::simplified(root).to_string_lossy());
    let apart = roots_of_their_own(homes, root, &kept);
    for pattern in &config.files.exclude {
        let globs = config::exclude_globs(pattern);
        if apart.is_empty() && !config::has_anchored_star(pattern) && passable(&globs, root, tree)?
        {
            out.extend(globs.iter().map(|glob| format!("{base}/{glob}")));
        } else {
            let matcher = config::globset(std::slice::from_ref(pattern))?;
            out.extend(
                tree.iter()
                    .filter(|entry| !entry.is_dir && relevant(&entry.path))
                    .filter(|entry| !apart.iter().any(|dir| entry.path.starts_with(dir)))
                    .filter(|entry| matcher.is_match(engine::relative(root, &entry.path)))
                    .map(|entry| literal(&entry.path)),
            );
        }
    }
    if raspignore {
        let folders: Vec<PathBuf> = targets
            .iter()
            .filter(|target| *target != root && target.is_dir())
            .cloned()
            .collect();
        let vendored = config.files.vendored;
        let below = engine::walk_with(&folders, &[], true, true, vendored);
        let paths: HashSet<&Path> = kept
            .iter()
            .chain(&below)
            .map(|entry| entry.path.as_path())
            .collect();
        let gone = dropped(root, &folders, &all, &paths);
        out.extend(gone.iter().map(|path| literal(path)));
    }
    let excluded = Excluded {
        globs: out,
        unreadable,
        walked: None,
    };
    Ok((excluded, kept))
}

fn roots_of_their_own<'a>(
    homes: &config::Tree,
    root: &Path,
    kept: &'a [WalkEntry],
) -> Vec<&'a Path> {
    kept.iter()
        .filter(|entry| {
            !entry.is_dir
                && entry
                    .path
                    .file_name()
                    .is_some_and(|name| config::FILE_NAMES.iter().any(|own| name == *own))
        })
        .filter_map(|entry| entry.path.parent())
        .filter(|dir| *dir != root && homes.home(dir).is_ok_and(|home| home.base == *dir))
        .collect()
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

    pub(crate) fn glob(&self) -> String {
        literal(&self.dir)
    }

    pub(crate) fn cause(&self, root: &Path) -> String {
        format!(
            "ruff cannot read {}: {}",
            engine::relative(root, &self.config),
            self.reason.lines().next().unwrap_or_default(),
        )
    }

    pub(crate) fn message(&self, root: &Path, undone: &str) -> String {
        format!(
            "the Python files under {} were not {undone}, because {}",
            engine::relative(root, &self.dir),
            self.cause(root),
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
    let found = ruff::once_let_go(dir, || settings_toml(dir))?;
    if found.is_none()
        && let Some((_, error)) = ruff::dead_config(dir)
    {
        return Err(error.into());
    }
    Ok(found)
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
    let configured = look::of_each(&folders, |dir| {
        ruff::may_configure(dir) || ruff::dead_config(dir).is_some()
    });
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
    (root, targets, only_files): (&Path, &'p [PathBuf], bool),
    left_out: &GlobSet,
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
                ruff::once_let_go(&config, || {
                    resolve_scoped_settings(&config, &Plain, origin, None)
                })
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
                .find(|path| path.is_file() || path.is_symlink())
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
        let is_kept =
            |path: &&Path| left_out.is_empty() || !left_out.is_match(engine::relative(root, path));
        config.holds_python = targets
            .iter()
            .map(PathBuf::as_path)
            .any(|path| covers(&path))
            || paths
                .clone()
                .filter(covers)
                .filter(is_kept)
                .any(&mut entered);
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

fn dropped(
    root: &Path,
    named: &[PathBuf],
    all: &[WalkEntry],
    kept: &HashSet<&Path>,
) -> Vec<PathBuf> {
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
    let gone = |dir: &Path| {
        dropped_below.contains_key(dir)
            && !kept_below.contains_key(dir)
            && !named.iter().any(|folder| folder.starts_with(dir))
    };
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::excluded;
    use crate::config::{Config, Tree};
    use crate::engine::{Request, flattened, select_groups};
    use crate::survey::Surveys;

    #[test]
    fn a_walk_of_the_whole_project_is_used_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        for name in ["a.py", "b.py", "sub/c.py"] {
            std::fs::write(root.join(name), "x = 1\n").unwrap();
        }
        let mut config = Config::default();
        config.files.exclude = vec!["b.py".to_owned()];
        let whole = excluded(
            &Tree::single(&root, Config::default()).unwrap(),
            &root,
            &config,
            std::slice::from_ref(&root),
            true,
            &Surveys::default(),
        )
        .unwrap();
        let part = excluded(
            &Tree::single(&root, Config::default()).unwrap(),
            &root,
            &config,
            &[root.join("sub")],
            true,
            &Surveys::default(),
        )
        .unwrap();
        assert!(part.walked.is_none());
        std::fs::write(root.join("later.py"), "x = 1\n").unwrap();
        let tree = Tree::single(&root, config).unwrap();
        let files = |paths: &[&str]| {
            let request = Request {
                root: &root,
                tree: &tree,
                paths: paths.iter().map(|path| root.join(path)).collect(),
                only: None,
                fix: false,
                rule_filter: Vec::new(),
                walked: whole.walked.as_ref(),
            };
            flattened(select_groups(&request).unwrap())
        };
        let all = [root.join("a.py"), root.join("sub/c.py")];
        assert_eq!(files(&[]), all);
        assert_eq!(files(&[""]), all);
        assert_eq!(files(&["sub"]), [root.join("sub/c.py")]);
        assert_eq!(files(&["later.py"]), [root.join("later.py")]);
    }

    #[test]
    fn a_walk_that_is_used_again_knows_the_configs_of_subfolders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        for name in ["a.py", "sub/b.py", "sub/c.py"] {
            std::fs::write(root.join(name), "x = 1\n").unwrap();
        }
        let nested = "[files]\nexclude = [\"b.py\"]\n";
        std::fs::write(root.join("sub/rasp.toml"), nested).unwrap();
        let mut config = Config::default();
        config.files.exclude = vec!["gone.py".to_owned()];
        let tree = Tree::new(&root, None).unwrap();
        let whole = excluded(
            &tree,
            &root,
            &config,
            std::slice::from_ref(&root),
            true,
            &Surveys::default(),
        )
        .unwrap();
        let request = Request {
            root: &root,
            tree: &tree,
            paths: Vec::new(),
            only: None,
            fix: false,
            rule_filter: Vec::new(),
            walked: whole.walked.as_ref(),
        };
        assert!(request.walked.is_some());
        let files = flattened(select_groups(&request).unwrap());
        let names: Vec<_> = files
            .iter()
            .map(|file| file.strip_prefix(&root).unwrap())
            .collect();
        assert_eq!(names, ["a.py", "sub/c.py", "sub/rasp.toml"].map(Path::new));
    }
}
