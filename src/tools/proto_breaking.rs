use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, anyhow};
use rasp_infra::buf::{self, Disk, Inputs, Memory};

use super::infra::{note, within};
use super::lint_cache::Linted;
use super::proto::{Module, NAME, found, has_build_file, is_proto, modules, shown, shown_folder};
use super::proto::{unread as lost, visible};
use super::proto_base::{Base, Repository, names_a_folder, state, wanted_files};
use super::proto_roots::Roots;
use super::{Found, Plans};
use crate::child::Limits;
use crate::config::{Home, Tree};
use crate::engine::relative;

const ENGINE: &str = "buf breaking";

pub(crate) struct Chosen {
    pub(crate) targets: Vec<PathBuf>,
    pub(crate) deleted: Option<HashSet<PathBuf>>,
}

impl Chosen {
    fn has_deleted(&self) -> bool {
        self.deleted.as_ref().is_none_or(|files| {
            let mut files = files.iter();
            files.any(|file| file.to_str().is_some_and(is_proto))
        })
    }

    fn holds(&self, file: &Path) -> bool {
        let is_deleted = |files: &HashSet<PathBuf>| files.contains(file);
        self.targets.iter().any(|target| file.starts_with(target))
            && self.deleted.as_ref().is_none_or(is_deleted)
    }
}

type Homes = BTreeMap<PathBuf, (Arc<Home>, BTreeSet<PathBuf>)>;

fn homes<'f>(
    tree: &Tree,
    targets: &[PathBuf],
    files: impl IntoIterator<Item = &'f PathBuf>,
) -> Result<Homes> {
    let mut homes = BTreeMap::new();
    let mut add = |home: Arc<Home>, file: Option<&PathBuf>| {
        if home.config.lint.protobuf.against().is_none() {
            return;
        }
        let place = homes.entry(home.key().to_path_buf());
        let (_, files): &mut (Arc<Home>, BTreeSet<PathBuf>) =
            place.or_insert_with(|| (home, BTreeSet::new()));
        files.extend(file.cloned());
    };
    for file in files {
        if file.to_str().is_some_and(is_proto) {
            let dir = file.parent().unwrap_or(file);
            add(tree.home(dir)?, Some(file));
        }
    }
    for target in targets.iter().filter(|target| target.is_dir()) {
        add(tree.home(target)?, None);
        for home in tree.homes() {
            if home.key().starts_with(target) {
                add(home, None);
            }
        }
    }
    Ok(homes)
}

pub(crate) fn is_on(tree: &Tree, targets: &[PathBuf], files: &[PathBuf]) -> Result<bool> {
    Ok(!homes(tree, targets, files)?.is_empty())
}

fn place_of(root: &Path, home: &Home, against: &str) -> PathBuf {
    if names_a_folder(against) {
        return home.sets_in_lint("protobuf", "against").to_path_buf();
    }
    let base = &home.base;
    let mut below_root = base.ancestors().take_while(|dir| *dir != root);
    let is_part_of_root =
        base.starts_with(root) && !below_root.any(|dir| dir.join(".git").exists());
    if is_part_of_root { root } else { base }.to_path_buf()
}

fn compared(root: &Path, dir: &Path, files: &[String]) -> Result<Homes> {
    let tree = Tree::new(root, None)?;
    let files: Vec<PathBuf> = files
        .iter()
        .map(|file| dir.join(file))
        .filter(|file| is_a_config(file))
        .map(|file| file.with_file_name(".proto"))
        .collect();
    homes(&tree, &[dir.to_path_buf()], &files)
}

pub(crate) fn compared_files(root: &Path, dir: &Path, files: &[String]) -> Result<Vec<PathBuf>> {
    let homes = compared(root, dir, files)?.into_values();
    let folders = homes.filter_map(|(home, _)| {
        let against = home.config.lint.protobuf.against()?;
        names_a_folder(against).then(|| place_of(root, &home, against).join(against))
    });
    let files = folders.flat_map(|folder| wanted_files(&folder).unwrap_or_default());
    Ok(files.map(|(_, file)| file).collect())
}

pub(crate) fn states(root: &Path, dir: &Path, files: &[String]) -> Result<Vec<Compared>> {
    let homes = compared(root, dir, files)?;
    let states = homes.into_values().filter_map(|(home, _)| {
        let against = home.config.lint.protobuf.against()?;
        let place = place_of(root, &home, against);
        let state = state(&place, against, Repository::of(&place, root));
        Some(Compared {
            base: home.base.clone(),
            against: against.to_owned(),
            state: state.unwrap_or_else(|error| format!("{error:#}")),
        })
    });
    Ok(states.collect())
}

#[derive(Debug)]
pub(crate) struct Compared {
    pub(crate) base: PathBuf,
    pub(crate) against: String,
    pub(crate) state: String,
}

fn is_a_config(file: &Path) -> bool {
    let name = file.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| crate::config::FILE_NAMES.contains(&name))
}

pub(super) fn lint(plans: &Plans<'_>, files: &[PathBuf], chosen: &Chosen) -> Result<Vec<Linted>> {
    let mut groups: BTreeMap<(PathBuf, String), BTreeSet<PathBuf>> = BTreeMap::new();
    for (home, files) in homes(plans.tree, &chosen.targets, files)?.into_values() {
        let Some(against) = home.config.lint.protobuf.against() else {
            continue;
        };
        if plans.of(&home)?.is_off_everywhere(&["buf"])
            || (files.is_empty() && !chosen.has_deleted())
        {
            continue;
        }
        let place = place_of(plans.root, &home, against);
        let group = groups.entry((place, against.to_owned())).or_default();
        group.extend(files);
    }
    let groups = groups.into_iter().map(|((place, against), files)| {
        let group = Group {
            root: plans.root,
            shown_against: shown_against(plans.root, &against),
            place: &place,
            against: &against,
            chosen,
        };
        group.lint(plans, &files)
    });
    groups.collect()
}

fn shown_against(root: &Path, against: &str) -> String {
    if names_a_folder(against) {
        let shown = relative(root, Path::new(against));
        if shown.is_empty() {
            ".".to_owned()
        } else {
            shown
        }
    } else {
        against.to_owned()
    }
}

#[derive(Default)]
struct Files {
    here: BTreeSet<String>,
    gone: BTreeSet<String>,
}

type Modules = BTreeMap<Module, Files>;

struct Group<'g> {
    root: &'g Path,
    place: &'g Path,
    against: &'g str,
    shown_against: String,
    chosen: &'g Chosen,
}

impl Group<'_> {
    fn lost(&self, folder: &Path, reason: &str) -> super::FileFailure {
        let against = &self.shown_against;
        lost(
            shown_folder(self.root, folder),
            format!("it cannot be compared with `{against}`: {reason}"),
        )
    }

    fn crashed(&self, folder: &Path) -> super::FileFailure {
        rasp_crash::tell(ENGINE, folder);
        let reason = rasp_crash::left_out(ENGINE, folder).unwrap_or_default();
        self.lost(folder, &reason)
    }

    fn is_chosen(&self, path: &str) -> bool {
        self.chosen.holds(&self.place.join(path))
    }

    fn lint(&self, plans: &Plans<'_>, files: &BTreeSet<PathBuf>) -> Result<Linted> {
        let mut linted = Linted::default();
        let repository = Repository::of(self.place, self.root);
        rasp_write::pause_at("comparing");
        let base = Base::read(self.place, self.against, repository);
        rasp_write::pause_at("compared");
        let mut base = match base {
            Ok(base) => base,
            Err(error) => {
                linted
                    .failed
                    .push(self.lost(self.place, &format!("{error:#}")));
                return Ok(linted);
            }
        };
        if !base.has_protos() {
            note(format!(
                "`{}` has no .proto files in this folder, so no change is reported",
                self.shown_against
            ));
            return Ok(linted);
        }
        base.keep_gone(|path| self.is_linted(plans, &self.place.join(path)));
        let limits = Limits::per_file(1);
        let Some(working) = rasp_crash::working(ENGINE, self.place) else {
            linted.failed.push(self.crashed(self.place));
            return Ok(linted);
        };
        let split = || {
            let modules = self.modules(files, &base);
            let shown = shown(
                self.place,
                modules.iter().map(|(module, files)| (module, &files.here)),
            );
            (modules, Arc::new(shown))
        };
        let (modules, shown) = match within(NAME, limits, split) {
            Ok(split) => split,
            Err(over) => {
                linted
                    .failed
                    .push(self.lost(&self.place.join(over.path), &over.reason));
                return Ok(linted);
            }
        };
        drop(working);
        let owners: HashMap<&str, &Module> = modules
            .iter()
            .flat_map(|(module, files)| {
                let paths = files.here.iter().chain(&files.gone);
                paths.map(move |path| (path.as_str(), module))
            })
            .collect();
        let runs = super::run_bounded(modules.keys().collect(), super::cores(), |module| {
            let _working = rasp_crash::working(ENGINE, &module.dir)?;
            let input = match relative(self.place, &module.dir) {
                input if input.is_empty() => ".".to_owned(),
                input => input,
            };
            let disk = visible(self.place, &shown);
            Some(within(NAME, limits, || {
                buf::changes(&disk, &base.files(&shown), &input)
            }))
        });
        let mut reports = Vec::new();
        for (module, run) in modules.keys().zip(runs) {
            let failure = match run.map_err(|_| anyhow!("the Protocol Buffers linter panicked"))? {
                None => self.crashed(&module.dir),
                Some(Ok(Ok(report))) => {
                    reports.push((module, report));
                    continue;
                }
                Some(Ok(Err(reason))) => {
                    let hint = if module.configured {
                        ""
                    } else {
                        ". A buf.yaml tells where its imports start"
                    };
                    self.lost(&module.dir, &format!("{reason}{hint}"))
                }
                Some(Err(over)) => self.lost(&self.place.join(over.path), &over.reason),
            };
            linted.failed.push(failure);
        }
        let key = |found: &Found| {
            let place = (found.path.clone(), found.line, found.column);
            (place, found.rule.clone(), found.message.clone())
        };
        let mut from_users = Vec::new();
        for (module, report) in reports {
            for (found, owner) in self.changes(&owners, report) {
                if owner == module {
                    linted.found.push(found);
                } else {
                    from_users.push(found);
                }
            }
        }
        let mut seen: HashSet<_> = linted.found.iter().map(key).collect();
        from_users.retain(|found| seen.insert(key(found)));
        linted.found.append(&mut from_users);
        Ok(linted)
    }

    fn is_linted(&self, plans: &Plans<'_>, file: &Path) -> bool {
        let Ok(home) = plans.tree.home(file.parent().unwrap_or(file)) else {
            return false;
        };
        let is_vendored = || {
            let folders = file.ancestors().skip(1);
            let mut folders = folders.take_while(|dir| *dir != self.place);
            folders.any(crate::engine::is_not_linted)
        };
        home.config.lint.protobuf.against() == Some(self.against)
            && (home.config.files.vendored || !is_vendored())
            && !crate::engine::is_left_out(self.place, file, |builder| {
                _ = builder.hidden(false);
            })
    }

    fn modules(&self, files: &BTreeSet<PathBuf>, base: &Base) -> Modules {
        let roots = Roots::new(self.place);
        let mut output: Modules = modules(self.place, &roots, files)
            .into_iter()
            .map(|(module, here)| {
                let gone = BTreeSet::new();
                (module, Files { here, gone })
            })
            .collect();
        let disk = Disk::new(self.place);
        let mut inputs = Inputs::new(&disk);
        let mut old_inputs = Inputs::new(base.all());
        for path in base.gone().iter().filter(|path| self.is_chosen(path)) {
            let folder = path.rsplit_once('/').map_or(".", |(folder, _)| folder);
            let around = || {
                let file = self.place.join(path);
                let around = output.keys().filter(|module| file.starts_with(&module.dir));
                around.max_by_key(|module| module.dir.components().count())
            };
            let module = match (inputs.of(folder), around()) {
                (Some(input), _) => self.module(&input),
                (None, Some(module)) => module.clone(),
                (None, None) => self.old_module(path, folder, base, &mut old_inputs),
            };
            _ = output.entry(module).or_default().gone.insert(path.clone());
        }
        output
    }

    fn module(&self, input: &str) -> Module {
        Module {
            dir: match input {
                "." => self.place.to_path_buf(),
                input => self.place.join(input),
            },
            configured: true,
            build_adds_imports: false,
        }
    }

    fn old_module(
        &self,
        path: &str,
        folder: &str,
        base: &Base,
        inputs: &mut Inputs<'_, Memory>,
    ) -> Module {
        if let Some(input) = inputs.of(folder) {
            return self.module(&input);
        }
        let file = self.place.join(path);
        let source = super::proto_names::read(&base.text(path));
        let dir = file.parent().unwrap_or(self.place);
        let below_package = source.package().and_then(|package| {
            let folders: PathBuf = package.split('.').collect();
            dir.ends_with(&folders)
                .then(|| dir.ancestors().nth(folders.components().count()))?
        });
        let resolved = |folder: &&Path| {
            let imports = source.imports.iter();
            imports
                .filter(|import| base.has(&relative(self.place, &folder.join(&import.name))))
                .count()
        };
        let folders = [Some(dir), Some(self.place), below_package];
        let folders = folders.into_iter().flatten();
        let source_folder = folders
            .filter(|folder| folder.starts_with(self.place))
            .max_by_key(resolved);
        Module {
            dir: source_folder.unwrap_or(self.place).to_path_buf(),
            configured: false,
            build_adds_imports: has_build_file(self.place, &file),
        }
    }

    fn changes<'m>(
        &self,
        owners: &HashMap<&str, &'m Module>,
        report: buf::Report,
    ) -> Vec<(Found, &'m Module)> {
        let shown = |path: &str| relative(self.root, &self.place.join(path));
        for notice in &report.notices {
            note(format!("{}: {}", shown(&notice.path), notice.message));
        }
        if let [config, ..] = &report.plugins[..] {
            note(format!(
                "the plugins and policies in {} were not asked for changes since `{}`",
                shown(config),
                self.shown_against
            ));
        }
        let (mut output, mut elsewhere) = (Vec::new(), Vec::new());
        for mut finding in report.findings {
            let mut path = std::mem::take(&mut finding.path);
            if path.is_empty() {
                path = std::mem::take(&mut finding.against);
            }
            let found = found(shown(&path), finding);
            match owners.get(path.as_str()) {
                Some(owner) => output.push((found, *owner)),
                None => elsewhere.push(found),
            }
        }
        if let [first, ..] = &elsewhere[..] {
            note(format!(
                "{} since `{}` that break others are in files that were not chosen, the first in {}:{} ({})",
                crate::style::plural(elsewhere.len(), "change"),
                self.shown_against,
                first.path,
                first.line,
                first.rule
            ));
        }
        output
    }
}
