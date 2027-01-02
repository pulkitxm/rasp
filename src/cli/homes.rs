use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use rustc_hash::FxHashSet;

use super::{Prepared, Scan, Setup, named};
use crate::{config, engine, look, python};

pub(super) struct Folders<'a> {
    root: &'a Path,
    last: PathBuf,
    typed: PathBuf,
    seen: FxHashSet<OsString>,
}

impl<'a> Folders<'a> {
    pub(super) fn below(root: &'a Path) -> Self {
        Self {
            root,
            last: PathBuf::new(),
            typed: PathBuf::new(),
            seen: FxHashSet::default(),
        }
    }

    pub(super) fn nests(&self, dir: &Path) -> bool {
        dir != self.root && dir.starts_with(self.root)
    }

    fn holds_a_config(&mut self, folder: &Path) -> bool {
        for dir in folder.ancestors() {
            if !self.nests(dir) || !self.seen.insert(dir.as_os_str().to_owned()) {
                return false;
            }
            if config::has_file(dir) {
                return true;
            }
        }
        false
    }

    pub(super) fn hold_a_config_above(&mut self, path: &Path) -> bool {
        let Some(parent) = path.parent() else {
            return false;
        };
        if parent.as_os_str() == self.last.as_os_str() {
            return false;
        }
        parent.clone_into(&mut self.last);
        self.holds_a_config(parent)
    }

    pub(super) fn may_differ_for_any<'p>(
        &mut self,
        targets: &[PathBuf],
        mut only: impl Iterator<Item = &'p Path>,
    ) -> bool {
        targets.iter().any(|target| self.may_differ_for(target))
            || only.any(|path| !path.starts_with(self.root) || self.hold_a_config_above(path))
    }

    pub(super) fn may_differ_for(&mut self, target: &Path) -> bool {
        let is_real_file = look::is_real_file(target);
        let is_dir = !is_real_file
            && match std::fs::symlink_metadata(target) {
                Ok(meta) if !meta.is_symlink() => meta.is_dir(),
                _ => return true,
            };
        let Some(folder) = (if is_dir {
            Some(target)
        } else {
            target.parent()
        }) else {
            return true;
        };
        if folder.as_os_str() == self.typed.as_os_str() {
            return false;
        }
        folder.clone_into(&mut self.typed);
        !folder.starts_with(self.root)
            || !is_real_file && folder.canonicalize().map_or(true, |real| real != folder)
            || self.holds_a_config(folder)
    }
}

struct RuffHome {
    home: Arc<config::Home>,
    typed: bool,
    files: Vec<PathBuf>,
}

enum Homes {
    One,
    Alike(Vec<PathBuf>),
    Several(Vec<RuffHome>),
}

impl Homes {
    fn asked(&self) -> Option<Vec<PathBuf>> {
        match self {
            Self::One => Some(Vec::new()),
            Self::Alike(folders) => Some(folders.clone()),
            Self::Several(_) => None,
        }
    }
}

struct Split {
    runs: Option<Vec<python::Invocation>>,
    asked: Option<Vec<PathBuf>>,
}

fn one_home(tree: &config::Tree, root: &Path, cwd: &Path, files: &[PathBuf]) -> Result<bool> {
    let at_root = tree.home(root)?;
    let mut canonical = crate::canonical::Canonical::default();
    let mut last = PathBuf::new();
    for file in files {
        let given = cwd.join(file);
        let Ok(path) = canonical.path(&given) else {
            return Ok(false);
        };
        if path != given {
            return Ok(false);
        }
        let dir = path.parent().unwrap_or(root);
        if dir.as_os_str() == last.as_os_str() {
            continue;
        }
        dir.clone_into(&mut last);
        if !Arc::ptr_eq(&tree.home(dir)?, &at_root) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn ruff_homes(
    tree: &config::Tree,
    root: &Path,
    files: &[PathBuf],
    named: &[PathBuf],
) -> Result<Homes> {
    if files.is_empty() {
        return Ok(Homes::One);
    }
    let cwd = crate::canonical::working_folder()?;
    if one_home(tree, root, &cwd, files)? {
        return Ok(Homes::One);
    }
    let simple = dunce::simplified(root);
    let mut canonical = crate::canonical::Canonical::default();
    let mut absolute = |file: &PathBuf| {
        let path: PathBuf = cwd.join(file).components().collect();
        let path = canonical.path(&path).unwrap_or(path);
        match path.strip_prefix(simple) {
            Ok(rel) if simple != root => root.join(rel),
            _ => path,
        }
    };
    let named: HashSet<PathBuf> = named
        .iter()
        .map(|file| absolute(&engine::without_parents(&cwd.join(file))))
        .collect();
    let mut given: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    for file in files {
        given.entry(absolute(file)).or_default().push(file.clone());
    }
    let at_root = python::settings(&tree.home(root)?.config);
    let mut keyed: BTreeMap<(Vec<String>, bool), RuffHome> = BTreeMap::new();
    let mut kept = 0;
    let mut is_respelled = false;
    for group in tree.partition(given.keys().cloned().collect())? {
        let settings = python::settings(&group.home.config);
        let guarded = python::sets_excludes(&group.home.config);
        for path in &group.files {
            let named = named.contains(path);
            if !named && group.home.excludes(path) {
                continue;
            }
            let typed = named && guarded;
            let run = keyed
                .entry((settings.clone(), typed))
                .or_insert_with(|| RuffHome {
                    home: Arc::clone(&group.home),
                    typed,
                    files: Vec::new(),
                });
            for file in given.get(path).into_iter().flatten() {
                let below_root = guarded.then(|| spelled_below(root, file)).flatten();
                is_respelled |= below_root.is_some();
                run.files.push(below_root.unwrap_or_else(|| file.clone()));
                kept += 1;
            }
        }
    }
    if !is_respelled
        && kept == files.len()
        && keyed.keys().all(|(settings, _)| *settings == at_root)
    {
        let folders: BTreeSet<&Path> = given.keys().filter_map(|path| path.parent()).collect();
        return Ok(Homes::Alike(
            folders.into_iter().map(Path::to_path_buf).collect(),
        ));
    }
    for run in keyed.values_mut() {
        run.files.sort();
    }
    Ok(Homes::Several(keyed.into_values().collect()))
}

fn spelled_below(root: &Path, file: &Path) -> Option<PathBuf> {
    if file.starts_with(dunce::simplified(root)) {
        return None;
    }
    let below = crate::canonical::inside(root, file.to_path_buf());
    let below = dunce::simplified(&below);
    (below != file).then(|| below.to_path_buf())
}

pub(super) fn ruff_runs(
    mode: python::Mode,
    invocation: python::Invocation,
    files: &[PathBuf],
    prepared: &Prepared,
) -> Result<(Vec<python::Invocation>, Option<Vec<PathBuf>>)> {
    let split = split(mode, &invocation, files, prepared)?;
    let runs = split.runs.unwrap_or_else(|| vec![invocation]);
    Ok((runs, split.asked))
}

pub(super) fn formats_apart(
    args: &[OsString],
    files: &[PathBuf],
    prepared: &Prepared,
    asked: &mut Option<Vec<PathBuf>>,
) -> Result<Option<Vec<python::Invocation>>> {
    let before = asked.take();
    let cwd = crate::canonical::working_folder()?;
    if one_home(&prepared.tree, &prepared.root, &cwd, files)? {
        *asked = before;
        return Ok(None);
    }
    let mode = python::Mode::Format;
    let invocation = python::parse(mode, args, &prepared.overrides)?;
    let split = split(mode, &invocation, files, prepared)?;
    *asked = before.zip(split.asked).map(|(mut folders, more)| {
        folders.extend(more);
        folders
    });
    Ok(split.runs)
}

fn split(
    mode: python::Mode,
    invocation: &python::Invocation,
    files: &[PathBuf],
    prepared: &Prepared,
) -> Result<Split> {
    if invocation.stdin || invocation.range.is_some() || invocation.one_config {
        return Ok(Split {
            runs: None,
            asked: Homes::One.asked(),
        });
    }
    let forced = python::forces_excludes(invocation);
    let named = if forced { &[] } else { prepared.typed() };
    let homes = ruff_homes(&prepared.tree, &prepared.root, files, named)?;
    let asked = homes.asked();
    let Homes::Several(mut homes) = homes else {
        return Ok(Split { runs: None, asked });
    };
    let options = python::without_files(mode, invocation);
    if !forced {
        typed_folders(mode, &options, &mut homes, prepared)?;
    }
    if homes.is_empty() && mode == python::Mode::Check {
        let mut args = options;
        force_excludes(&mut args);
        args.extend(["--exclude".into(), "*".into()]);
        args.extend(named.iter().map(|path| path.as_os_str().to_owned()));
        let nothing = python::parse(mode, &args, &prepared.overrides)?;
        return Ok(Split {
            runs: Some(vec![nothing]),
            asked,
        });
    }
    let runs = homes
        .into_iter()
        .map(|RuffHome { home, typed, files }| {
            let mut args = options.clone();
            if !typed && !forced && python::sets_excludes(&home.config) {
                force_excludes(&mut args);
            }
            args.extend(files.iter().map(|file| file.as_os_str().to_owned()));
            let overrides = home_overrides(&home, &prepared.root);
            parse_for(mode, &args, &overrides, &home)
        })
        .collect::<Result<Vec<_>>>()?;
    if runs.iter().any(python::Invocation::may_write) {
        python::rehearse(with_names_of_other_runs(&runs)?);
    }
    Ok(Split {
        runs: Some(runs),
        asked,
    })
}

fn with_names_of_other_runs(runs: &[python::Invocation]) -> Result<Vec<python::Invocation>> {
    let run_of: HashMap<&Path, usize> = runs
        .iter()
        .enumerate()
        .flat_map(|(run, invocation)| invocation.files.iter().map(move |file| (&**file, run)))
        .collect();
    let shared: HashSet<&Path> = rasp_write::names_of_linked(run_of.keys().copied())
        .into_iter()
        .filter(|names| {
            let mut runs = names.iter().map(|name| run_of.get(name));
            let first = runs.next();
            runs.any(|run| Some(run) != first)
        })
        .flatten()
        .collect();
    let is_shared = |file: &&PathBuf| shared.contains(file.as_path());
    runs.iter()
        .filter(|run| run.files.iter().any(|file| is_shared(&file)))
        .map(|run| {
            let options = run.user_args.len() - run.files.len();
            let mut args: Vec<OsString> = run.user_args.iter().take(options).cloned().collect();
            let files = run.files.iter().filter(is_shared);
            args.extend(files.map(|file| file.as_os_str().to_owned()));
            Ok(run.with_args(&args)?)
        })
        .collect()
}

fn force_excludes(args: &mut Vec<OsString>) {
    args.retain(|arg| arg != "--no-force-exclude" && arg != "--force-exclude");
    args.insert(0, "--force-exclude".into());
}

fn parse_for(
    mode: python::Mode,
    args: &[OsString],
    overrides: &[String],
    home: &config::Home,
) -> Result<python::Invocation> {
    python::parse(mode, args, overrides).map_err(|error| {
        let reason = error.to_string();
        let reason = reason.trim_start_matches("error: ").trim_end();
        anyhow::anyhow!("invalid [lint.python] in {}: {reason}", home.shown_file())
    })
}

fn typed_folders(
    mode: python::Mode,
    options: &[OsString],
    homes: &mut Vec<RuffHome>,
    prepared: &Prepared,
) -> Result<()> {
    let folders: Vec<&PathBuf> = prepared
        .typed()
        .iter()
        .filter(|path| path.is_dir())
        .collect();
    if folders.is_empty() {
        return Ok(());
    }
    let mut lifted = Vec::new();
    for run in &mut *homes {
        if run.typed || !python::sets_excludes(&run.home.config) {
            continue;
        }
        let overrides = home_overrides(&run.home, &prepared.root);
        for folder in &folders {
            let resolve = |force: bool| -> Result<Vec<PathBuf>> {
                let mut args = options.to_vec();
                if force {
                    force_excludes(&mut args);
                }
                args.push(dunce::simplified(folder).as_os_str().to_owned());
                python::resolved(mode, &parse_for(mode, &args, &overrides, &run.home)?)
            };
            if !run.files.iter().any(|file| below(folder, file)) || !resolve(true)?.is_empty() {
                continue;
            }
            let real = |file: &PathBuf| file.canonicalize().unwrap_or_else(|_| file.clone());
            let kept: HashSet<PathBuf> = resolve(false)?.iter().map(real).collect();
            let (inside, outside) = std::mem::take(&mut run.files)
                .into_iter()
                .partition(|file| below(folder, file));
            run.files = outside;
            let inside: Vec<PathBuf> = inside;
            let files: Vec<PathBuf> = inside
                .into_iter()
                .filter(|file| kept.contains(&real(file)))
                .collect();
            if !files.is_empty() {
                lifted.push(RuffHome {
                    home: Arc::clone(&run.home),
                    typed: true,
                    files,
                });
            }
        }
    }
    homes.append(&mut lifted);
    homes.retain(|run| !run.files.is_empty());
    Ok(())
}

fn below(folder: &Path, file: &Path) -> bool {
    file.starts_with(folder)
        || std::path::absolute(file).is_ok_and(|file| {
            file.starts_with(folder)
                || file
                    .canonicalize()
                    .is_ok_and(|file| file.starts_with(folder))
        })
}

fn home_overrides(home: &config::Home, root: &Path) -> Vec<String> {
    let mut overrides = python::settings(&home.config);
    overrides.extend(python::cache_dir(&home.config, root));
    overrides
}

pub(super) fn blocks_by_home(
    prepared: &Prepared,
    blocks: &mut python::Blocks,
) -> Result<Option<Vec<PathBuf>>> {
    let homes = ruff_homes(&prepared.tree, &prepared.root, &blocks.files(), &[])?;
    let asked = homes.asked();
    let Homes::Several(homes) = homes else {
        return Ok(asked);
    };
    let mode = python::Mode::Format;
    let invocation = python::parse(mode, &prepared.ruff_args, &prepared.overrides)?;
    let options = python::without_files(mode, &invocation);
    for RuffHome { home, files, .. } in homes {
        let mut args = options.clone();
        args.extend(files.into_iter().map(PathBuf::into_os_string));
        blocks.extend(python::blocks(
            &args,
            &home_overrides(&home, &prepared.root),
        )?);
    }
    Ok(asked)
}

pub(super) fn stdin_blocks(prepared: &Prepared, path: &Path) -> Result<python::Blocks> {
    let full = crate::canonical::working_folder()?.join(path);
    let home = folder_of(&full).and_then(|dir| prepared.tree.home(&dir).ok());
    let args = &prepared.ruff_args;
    let blocks = python::blocks_for(path, args, &prepared.overrides);
    Ok(match home {
        Some(home) if !Arc::ptr_eq(&home, &prepared.home) && !blocks.files().is_empty() => {
            python::blocks_for(path, args, &home_overrides(&home, &prepared.root))
        }
        _ => blocks,
    })
}

pub(super) fn splits(
    setup: &Setup,
    found: &Scan,
    ruff: Option<&python::Invocation>,
) -> Result<bool> {
    let files = ruff
        .filter(|_| found.nested)
        .map_or_else(Vec::new, ruff_files);
    let named = ruff
        .filter(|_| !setup.extras.scoped())
        .map_or(&[][..], |invocation| &invocation.files);
    let homes = ruff_homes(&setup.tree, &setup.root, &files, named)?;
    Ok(matches!(homes, Homes::Several(_)))
}

pub(super) fn ruff_files(invocation: &python::Invocation) -> Vec<PathBuf> {
    if invocation.stdin || invocation.one_config {
        return Vec::new();
    }
    python::resolved(python::Mode::Check, invocation).unwrap_or_default()
}

pub(super) fn subject(rest: &[OsString], cwd: &Path) -> Option<PathBuf> {
    const STDIN: &str = "--stdin-filename";
    let mut args = rest.iter();
    let mut path = None;
    while let Some(arg) = args.next() {
        let text = arg.to_str().unwrap_or_default();
        if text == STDIN {
            path = args.next().map(PathBuf::from);
        } else if let Some(value) = text.strip_prefix(STDIN).and_then(|t| t.strip_prefix('=')) {
            path = Some(PathBuf::from(value));
        } else if text == "--range" || text.starts_with("--range=") {
            path = path.or_else(|| named(rest, cwd).pop());
        }
    }
    path.map(|path| cwd.join(path))
}

pub(super) fn folder_of(file: &Path) -> Option<PathBuf> {
    let dir = engine::without_parents(file).parent()?.to_path_buf();
    Some(dir.canonicalize().unwrap_or(dir))
}
