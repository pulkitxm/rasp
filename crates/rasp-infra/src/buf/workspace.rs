/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use super::config::{Config, Module, default, read, read_work};
use super::files::Files;
use super::names::quote;
use super::path::{ROOT, contains, extension, join, parent, relative};
use super::rules::Version;

const MAX_DIRS: usize = 200_000;
const MAX_DEPTH: usize = 40;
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
}

#[derive(Debug, Clone)]
pub(super) struct Found {
    pub(super) external: String,
    pub(super) module: usize,
}

struct Walk<'f, F> {
    files: &'f F,
    left: usize,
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
            if let Some((path, config)) = config {
                if config.version == Version::V2 {
                    if work.is_some() {
                        return Err(both(dir));
                    }
                    if covers(dir, &config, input) {
                        place(&mut modules, dir, &config);
                        configs.push((path, config));
                        return Self::new(files, input, modules, configs);
                    }
                } else if nearest.is_none() {
                    nearest = Some((dir, path, config));
                }
            }
            if let Some(dirs) = work {
                if dir == input || dirs.iter().any(|inner| contains(&join(dir, inner), input)) {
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
        }
        match nearest {
            Some((dir, path, config)) => {
                if dir != input {
                    return Err(inside(input, dir));
                }
                place(&mut modules, dir, &config);
                configs.push((path, config));
            }
            None => {
                let config = default()?;
                place(&mut modules, input, &config);
            }
        }
        Self::new(files, input, modules, configs)
    }

    pub(super) fn empty(&self, target: usize) -> String {
        let name = self.modules.get(target).map(describe).unwrap_or_default();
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
        let mut walk = Walk {
            files,
            left: MAX_DIRS,
        };
        let mut found: BTreeMap<String, Found> = BTreeMap::new();
        for (at, placed) in modules.iter().enumerate() {
            let mut own = Vec::new();
            for root in &placed.module.roots {
                let base = join(&placed.dir, &root.path);
                let starts = if root.includes.is_empty() {
                    vec![ROOT.to_owned()]
                } else {
                    root.includes.clone()
                };
                for start in starts {
                    walk.dir(&base, &start, &root.excludes, 0, &mut own)?;
                }
            }
            for (path, external) in own {
                let new = Found {
                    external,
                    module: at,
                };
                if let Some(old) = found.insert(path.clone(), new) {
                    let names: BTreeSet<String> = [old.module, at]
                        .iter()
                        .filter_map(|at| modules.get(*at))
                        .map(describe)
                        .collect();
                    let names: Vec<String> = names.into_iter().collect();
                    return Err(format!(
                        "{path} is contained in multiple modules:\n  {}",
                        names.join("\n  ")
                    ));
                }
            }
        }
        Ok(Self {
            modules,
            targets,
            configs,
            files: found,
        })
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
        || config.modules.iter().any(|module| {
            let module = join(dir, &module.dir);
            contains(&module, input) || contains(input, &module)
        })
}

fn place(modules: &mut Vec<Placed>, dir: &str, config: &Config) {
    modules.extend(config.modules.iter().map(|module| Placed {
        dir: join(dir, &module.dir),
        module: module.clone(),
    }));
}

impl<F: Files> Walk<'_, F> {
    fn dir(
        &mut self,
        base: &str,
        dir: &str,
        excludes: &[String],
        depth: usize,
        output: &mut Vec<(String, String)>,
    ) -> Result<(), String> {
        let external = join(base, dir);
        if depth > MAX_DEPTH || self.left == 0 {
            return Err(format!("{external}: too many directories to search"));
        }
        self.left -= 1;
        let entries = self
            .files
            .list(&external)
            .map_err(|error| failed(&external, &error))?;
        for entry in entries {
            let path = join(dir, &entry.name);
            if excludes.iter().any(|exclude| contains(exclude, &path)) {
                continue;
            }
            if entry.is_dir {
                if entry.name != ".git" {
                    self.dir(base, &path, excludes, depth + 1, output)?;
                }
            } else if extension(&entry.name) == ".proto" {
                let external = join(base, &path);
                output.push((path, external));
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Survey {
    whole: Vec<String>,
    modules: Vec<String>,
    protos: BTreeSet<String>,
}

pub(super) fn inputs(files: &impl Files) -> Result<Vec<String>, String> {
    let mut survey = Survey::default();
    let mut waiting = vec![(ROOT.to_owned(), 0)];
    let mut left = MAX_DIRS;
    while let Some((dir, depth)) = waiting.pop() {
        if left == 0 {
            return Err(format!("{dir}: too many directories to search"));
        }
        left -= 1;
        let entries = files.list(&dir).map_err(|error| failed(&dir, &error))?;
        let has = |names: [&str; 2]| {
            entries
                .iter()
                .any(|entry| !entry.is_dir && names.contains(&entry.name.as_str()))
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
        for entry in entries {
            if entry.is_dir {
                if depth < MAX_DEPTH && !entry.name.starts_with('.') && entry.name != "node_modules" {
                    waiting.push((join(&dir, &entry.name), depth + 1));
                }
            } else if extension(&entry.name) == ".proto" {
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
        return Ok(if protos.is_empty() {
            Vec::new()
        } else {
            vec![ROOT.to_owned()]
        });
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
    Ok(output)
}
