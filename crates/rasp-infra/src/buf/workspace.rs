/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io;

use super::Notice;
use super::config::{Config, Module, Root, default, read, read_work};
use super::files::Files;
use super::names::quote;
use super::path::{ROOT, contains, extension, join, parent, relative};
use super::rules::Version;
use super::walk::Walk;
use crate::limit;

const CONFIGS: [&str; 2] = ["buf.yaml", "buf.mod"];
const WORK_CONFIGS: [&str; 2] = ["buf.work.yaml", "buf.work"];

#[derive(Debug)]
pub(super) struct Placed {
    pub(super) dir: String,
    pub(super) module: Module,
}

#[derive(Debug)]
pub(super) struct Workspace {
    pub(super) modules: Vec<Placed>,
    pub(super) targets: Vec<usize>,
    pub(super) configs: Vec<(String, Config)>,
    pub(super) files: BTreeMap<String, Found>,
    pub(super) notices: Vec<Notice>,
    partial: BTreeSet<usize>,
    pub(super) is_guessed: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Found {
    pub(super) external: String,
    pub(super) real: String,
    pub(super) module: usize,
}

struct Proto {
    path: String,
    external: String,
    real: String,
    linked: bool,
}

pub(super) struct Hidden {
    pub(super) external: String,
    pub(super) real: String,
    pub(super) bytes: io::Result<Vec<u8>>,
    pub(super) is_borrowed: bool,
}

fn failed(path: &str, error: &io::Error) -> String {
    format!("{path}: {error}")
}

fn read_text(files: &impl Files, path: &str) -> Result<Option<String>, String> {
    let bytes = files.read(path).map_err(|error| failed(path, &error))?;
    bytes
        .map(|bytes| String::from_utf8(bytes).map_err(|_| format!("{path}: is not valid UTF-8")))
        .transpose()
}

fn first_text(
    files: &impl Files,
    dir: &str,
    names: [&str; 2],
) -> Result<Option<(String, String)>, String> {
    for name in names {
        let path = join(dir, name);
        if let Some(text) = read_text(files, &path)? {
            return Ok(Some((path, text)));
        }
    }
    Ok(None)
}

fn config_at(files: &impl Files, dir: &str) -> Result<Option<(String, Config)>, String> {
    let Some((path, text)) = first_text(files, dir, CONFIGS)? else {
        return Ok(None);
    };
    let config = read(&text).map_err(|error| format!("decode {path}: {error}"))?;
    Ok(Some((path, config)))
}

fn work_at(files: &impl Files, dir: &str) -> Result<Option<Vec<String>>, String> {
    let Some((path, text)) = first_text(files, dir, WORK_CONFIGS)? else {
        return Ok(None);
    };
    read_work(&text)
        .map(Some)
        .map_err(|error| format!("decode {path}: {error}"))
}

fn ancestors(dir: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(dir), |dir| (*dir != ROOT).then(|| parent(dir)))
}

fn both(dir: &str) -> String {
    format!("cannot have a buf.work.yaml and buf.yaml in the same directory \"{dir}\"")
}

impl Workspace {
    pub(super) fn find(files: &impl Files, input: &str) -> Result<Self, String> {
        let mut modules = Vec::new();
        let mut configs = Vec::new();
        let mut nearest = None;
        for dir in ancestors(input) {
            let config = config_at(files, dir)?;
            let work = work_at(files, dir)?;
            if config.is_some() && work.is_some() {
                return Err(both(dir));
            }
            if let Some((path, config)) = config {
                if config.version == Version::V2 {
                    if covers(dir, &config, input) {
                        place(&mut modules, dir, &config);
                        configs.push((path, config));
                        return Self::new(files, input, modules, configs);
                    }
                } else if nearest.is_none() {
                    nearest = Some((dir, path, config));
                }
            }
            if let Some(dirs) = work
                && (dir == input || dirs.iter().any(|inner| contains(&join(dir, inner), input)))
            {
                for inner in &dirs {
                    let dir = join(dir, inner);
                    let (path, config) = config_at(files, &dir)?
                        .map_or_else(|| Ok((dir.clone(), default()?)), Ok::<_, String>)?;
                    if config.version == Version::V2 {
                        return Err(format!(
                            "buf.yaml at {inner} did not have version v1beta1 or v1"
                        ));
                    }
                    place(&mut modules, &dir, &config);
                    configs.push((path, config));
                }
                return Self::new(files, input, modules, configs);
            }
        }
        if let Some((dir, path, config)) = nearest {
            if dir != input {
                return Err(inside(input, dir));
            }
            place(&mut modules, dir, &config);
            configs.push((path, config));
        } else {
            let config = default()?;
            place(&mut modules, input, &config);
            let workspace = Self::new(files, input, modules, configs)?;
            return Ok(Self {
                is_guessed: true,
                ..workspace
            });
        }
        Self::new(files, input, modules, configs)
    }

    pub(super) fn empty(&self, target: usize) -> String {
        let name = self.modules.get(target).map_or_default(describe);
        format!("Module \"{name}\" had no .proto files")
    }

    fn new(
        files: &impl Files,
        input: &str,
        modules: Vec<Placed>,
        configs: Vec<(String, Config)>,
    ) -> Result<Self, String> {
        let mut targets: Vec<usize> = (0..modules.len()).collect();
        targets.retain(|at| {
            modules
                .get(*at)
                .is_some_and(|module| contains(input, &module.dir))
        });
        if targets.is_empty() {
            let outer = modules.iter().find(|module| contains(&module.dir, input));
            return Err(outer.map_or_else(
                || format!("no module found for input \"{input}\""),
                |module| inside(input, &module.dir),
            ));
        }
        targets.sort_by_key(|at| {
            modules.get(*at).map(|placed| {
                if placed.module.name.is_empty() {
                    placed.dir.clone()
                } else {
                    placed.module.name.clone()
                }
            })
        });
        let mut notices = Vec::new();
        let mut partial = BTreeSet::new();
        let mut found: Vec<Vec<Proto>> = Vec::new();
        for (at, placed) in modules.iter().enumerate() {
            let mut walk = Walk::new(files);
            found.push(placed.protos(&mut walk));
            if walk.partial {
                partial.insert(at);
            }
            notices.append(&mut walk.notices);
        }
        let mut kept: BTreeMap<String, Found> = BTreeMap::new();
        for (at, proto) in once(&targets, found) {
            let Some(proto) = proto else {
                partial.insert(at);
                continue;
            };
            let new = Found {
                external: proto.external,
                real: proto.real,
                module: at,
            };
            if let Some(old) = kept.insert(proto.path.clone(), new) {
                let names: BTreeSet<String> = [old.module, at]
                    .iter()
                    .filter_map(|at| modules.get(*at))
                    .map(describe)
                    .collect();
                let names: Vec<String> = names.into_iter().collect();
                return Err(format!(
                    "{} is contained in multiple modules:\n  {}",
                    proto.path,
                    names.join("\n  ")
                ));
            }
        }
        Ok(Self {
            modules,
            targets,
            configs,
            files: kept,
            notices,
            partial,
            is_guessed: false,
        })
    }

    pub(super) fn dir(&self, module: usize) -> String {
        let placed = self.modules.get(module);
        placed.map_or_default(|placed| placed.dir.clone())
    }

    pub(super) fn is_partial(&self, module: usize) -> bool {
        self.partial.contains(&module)
    }

    pub(super) fn hidden(&self, files: &impl Files, path: &str) -> Option<Hidden> {
        if extension(path) != ".proto" || path.starts_with('/') || path.starts_with("../") {
            return None;
        }
        let roots = self.modules.iter().flat_map(|placed| {
            let roots = placed.module.roots.iter();
            roots
                .filter(|root| root.holds(path))
                .map(|root| join(&placed.dir, &root.path))
        });
        for base in roots {
            let external = join(&base, path);
            let bytes = match files.read(&external) {
                Ok(None) => continue,
                Ok(Some(bytes)) => Ok(bytes),
                Err(error) => Err(error),
            };
            let real = files.real(&external).unwrap_or_else(|_| external.clone());
            if real != external && real.eq_ignore_ascii_case(&external) {
                continue;
            }
            return Some(Hidden {
                external,
                real,
                bytes,
                is_borrowed: false,
            });
        }
        let external = files.elsewhere(path)?;
        let bytes = files.read(&external).transpose()?;
        let real = files.real(&external).unwrap_or_else(|_| external.clone());
        Some(Hidden {
            external,
            real,
            bytes,
            is_borrowed: true,
        })
    }
}

fn once(targets: &[usize], found: Vec<Vec<Proto>>) -> Vec<(usize, Option<Proto>)> {
    let mut seen: HashSet<String> = HashSet::new();
    for proto in found.iter().flatten().filter(|proto| !proto.linked) {
        seen.insert(proto.real.clone());
    }
    let mut all: Vec<(usize, Proto)> = Vec::new();
    for (at, protos) in found.into_iter().enumerate() {
        all.extend(protos.into_iter().map(|proto| (at, proto)));
    }
    all.sort_by_cached_key(|(at, proto)| (!targets.contains(at), *at, proto.path.clone()));
    let mut output = Vec::with_capacity(all.len());
    for (at, proto) in all {
        let is_new = !proto.linked || seen.insert(proto.real.clone());
        output.push((at, is_new.then_some(proto)));
    }
    output
}

impl Root {
    fn holds(&self, path: &str) -> bool {
        let inside = |dirs: &[String]| dirs.iter().any(|dir| contains(dir, path));
        (self.includes.is_empty() || inside(&self.includes)) && !inside(&self.excludes)
    }
}

impl Placed {
    fn protos(&self, walk: &mut Walk<'_, impl Files>) -> Vec<Proto> {
        let mut output = Vec::new();
        for root in &self.module.roots {
            let base = join(&self.dir, &root.path);
            if root.includes.is_empty() {
                walk.start(&base);
            }
            for start in &root.includes {
                walk.start(&join(&base, start));
            }
            while let Some((_, found)) = walk.next() {
                for found in found {
                    let Some(path) = relative(&base, &found.path) else {
                        continue;
                    };
                    if root.excludes.iter().any(|exclude| contains(exclude, path)) {
                        continue;
                    }
                    if found.entry.is_dir {
                        walk.enter(found);
                    } else if extension(&found.entry.name) == ".proto" {
                        output.push(Proto {
                            path: path.to_owned(),
                            external: found.path,
                            real: found.real,
                            linked: found.linked,
                        });
                    }
                }
            }
        }
        output
    }
}

fn listed(label: &str, dir: &str, paths: &[String]) -> String {
    let paths: Vec<String> = paths.iter().map(|path| quote(&join(dir, path))).collect();
    match paths.as_slice() {
        [] => String::new(),
        [path] => format!(", {label}: {path}"),
        paths => format!(", {label}: [{}]", paths.join(", ")),
    }
}

fn describe(placed: &Placed) -> String {
    let mut output = format!("path: {}", quote(&placed.dir));
    if let Some(root) = placed.module.roots.iter().find(|root| root.path == ROOT) {
        output.push_str(&listed("includes", &placed.dir, &root.includes));
        output.push_str(&listed("excludes", &placed.dir, &root.excludes));
    }
    output
}

fn inside(input: &str, module: &str) -> String {
    format!(
        "failed to build input \"{input}\" because it is contained by module at path \"{module}\" specified in your configuration, you must provide the workspace or module as the input"
    )
}

fn covers(dir: &str, config: &Config, input: &str) -> bool {
    dir == input
        || config
            .modules
            .iter()
            .any(|module| contains(input, &join(dir, &module.dir)) || holds(dir, module, input))
}

fn holds(dir: &str, module: &Module, input: &str) -> bool {
    module.roots.iter().any(|root| {
        relative(&join(&join(dir, &module.dir), &root.path), input).is_some_and(|path| {
            root.holds(path) || root.includes.iter().any(|include| contains(path, include))
        })
    })
}

#[derive(Debug, Default)]
struct Settled {
    has_file: bool,
    modules: Option<(Version, Vec<Module>)>,
    work: Vec<String>,
}

#[derive(Debug)]
pub struct Inputs<'f, F> {
    files: &'f F,
    known: HashMap<String, Settled>,
}

impl<'f, F: Files> Inputs<'f, F> {
    pub fn new(files: &'f F) -> Self {
        Self {
            files,
            known: HashMap::new(),
        }
    }

    fn settled(&mut self, dir: &str) -> &Settled {
        self.known.entry(dir.to_owned()).or_insert_with(|| {
            limit::at(&join(dir, "buf.yaml"));
            let config = config_at(self.files, dir);
            let work = work_at(self.files, dir);
            Settled {
                has_file: !matches!((&config, &work), (Ok(None), Ok(None))),
                modules: config
                    .ok()
                    .flatten()
                    .map(|(_, config)| (config.version, config.modules)),
                work: work.ok().flatten().unwrap_or_default(),
            }
        })
    }

    pub fn of(&mut self, dir: &str) -> Option<String> {
        let own = ancestors(dir).find(|dir| self.settled(dir).has_file)?;
        let is_old =
            matches!(&self.settled(own).modules, Some((version, _)) if *version != Version::V2);
        if is_old {
            for outer in ancestors(own).skip(1) {
                let member = |inner: &String| join(outer, inner) == own;
                let outside = self.settled(outer);
                if let Some((Version::V2, modules)) = &outside.modules {
                    if modules.iter().any(|module| member(&module.dir)) {
                        break;
                    }
                    if modules.iter().any(|module| holds(outer, module, own)) {
                        return Some(outer.to_owned());
                    }
                }
                if outside.work.iter().any(member) {
                    break;
                }
                let holds = |inner: &String| contains(&join(outer, inner), own);
                if outside.work.iter().any(holds) {
                    return Some(outer.to_owned());
                }
            }
        }
        Some(own.to_owned())
    }
}

fn place(modules: &mut Vec<Placed>, dir: &str, config: &Config) {
    modules.extend(config.modules.iter().map(|module| Placed {
        dir: join(dir, &module.dir),
        module: module.clone(),
    }));
}

#[derive(Default)]
struct Survey {
    whole: Vec<String>,
    modules: Vec<String>,
    protos: BTreeSet<String>,
}

pub(super) fn inputs(files: &impl Files) -> Vec<String> {
    let mut survey = Survey::default();
    let mut walk = Walk::new(files);
    walk.start(ROOT);
    while let Some((dir, found)) = walk.next() {
        let has = |names: [&str; 2]| {
            found
                .iter()
                .any(|found| !found.entry.is_dir && names.contains(&found.entry.name.as_str()))
        };
        if has(WORK_CONFIGS) {
            survey.whole.push(dir.clone());
        } else if has(CONFIGS) {
            let v2 = config_at(files, &dir)
                .is_ok_and(|found| found.is_some_and(|(_, found)| found.version == Version::V2));
            if v2 {
                survey.whole.push(dir.clone());
            } else {
                survey.modules.push(dir.clone());
            }
        }
        for found in found {
            if found.entry.is_dir {
                if !found.entry.name.starts_with('.') {
                    walk.enter(found);
                }
            } else if extension(&found.entry.name) == ".proto" {
                survey.protos.insert(dir.clone());
            }
        }
    }
    let Survey {
        whole,
        modules,
        protos,
    } = survey;
    if whole.is_empty() && modules.is_empty() {
        return if protos.is_empty() {
            Vec::new()
        } else {
            vec![ROOT.to_owned()]
        };
    }
    let mut output: Vec<String> = modules
        .into_iter()
        .filter(|dir| {
            !whole
                .iter()
                .any(|outer| relative(outer, dir).is_some_and(|rest| rest != ROOT))
        })
        .collect();
    output.extend(whole);
    output.sort();
    output.dedup();
    output
}
