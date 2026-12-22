/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod check;
mod comments;
mod compile;
mod config;
mod features;
mod files;
mod lines;
mod link;
mod locate;
mod names;
mod option;
mod path;
mod rules;
mod suppress;
mod unit;
mod verify;
mod version;
mod wkt;
mod workspace;
mod yaml;

use std::collections::{BTreeSet, HashMap};

use check::Checker;
use compile::{Compiled, Compiler};
pub use files::{Disk, Entry, Files, Memory};
pub use lines::Range;
use link::{Linked, Program, Target};
use unit::Unit;
use workspace::Workspace;

use crate::proto::tree::File;

pub const COMPILE: &str = "COMPILE";

const DESCRIPTOR: &str = "google/protobuf/descriptor.proto";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub path: String,
    pub range: Range,
    pub rule: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Notice {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub notices: Vec<Notice>,
    pub files: usize,
}

struct Source {
    path: String,
    external: String,
    text: String,
    local: Option<usize>,
    unread: bool,
}

struct Loader<'f, F> {
    files: &'f F,
    workspace: &'f Workspace,
    sources: Vec<Source>,
    known: HashMap<String, usize>,
    notices: Vec<Notice>,
}

impl<F: Files> Loader<'_, F> {
    fn load(&mut self, path: &str) -> Option<usize> {
        if let Some(at) = self.known.get(path) {
            return Some(*at);
        }
        let source = if let Some(found) = self.workspace.files.get(path) {
            let external = &found.external;
            let text = match self.files.read(external) {
                Ok(Some(bytes)) => {
                    String::from_utf8(bytes).map_err(|_| "it is not valid UTF-8".to_owned())
                }
                Ok(None) => Err("it is not there any more".to_owned()),
                Err(error) => Err(error.to_string()),
            };
            let unread = text.is_err();
            if let Err(error) = &text {
                self.notices.push(Notice {
                    path: external.clone(),
                    message: format!("This file was not checked: {error}."),
                });
            }
            Source {
                path: path.to_owned(),
                external: external.clone(),
                text: text.unwrap_or_default(),
                local: Some(found.module),
                unread,
            }
        } else {
            Source {
                path: path.to_owned(),
                external: path.to_owned(),
                text: wkt::find(path)?.to_owned(),
                local: None,
                unread: false,
            }
        };
        let at = self.sources.len();
        self.sources.push(source);
        self.known.insert(path.to_owned(), at);
        Some(at)
    }

    fn all(&mut self) {
        let workspace = self.workspace;
        for (path, found) in &workspace.files {
            if workspace.targets.contains(&found.module) {
                self.load(path);
            }
        }
        self.load(DESCRIPTOR);
        let mut next = 0;
        while let Some(source) = self.sources.get(next) {
            next += 1;
            for import in compile::quick_imports(&source.text) {
                self.load(&compile::import_key(&import));
            }
        }
    }
}

fn names(list: &[&str]) -> String {
    list.join(", ")
}

fn config_notices(workspace: &Workspace, notices: &mut Vec<Notice>) -> bool {
    let local: BTreeSet<&str> = workspace
        .modules
        .iter()
        .map(|placed| placed.module.name.as_str())
        .collect();
    let mut unknown = false;
    for (path, config) in &workspace.configs {
        let mut add = |message: String| {
            notices.push(Notice {
                path: path.clone(),
                message,
            });
        };
        let missing: Vec<&str> = config
            .deps
            .iter()
            .map(String::as_str)
            .filter(|dep| {
                let name = dep.split(':').next().unwrap_or(dep);
                !local.contains(name)
            })
            .collect();
        if !missing.is_empty() {
            unknown = true;
            let list = names(&missing);
            add(format!(
                "These dependencies are not downloaded, so names that come from them are not checked: {list}."
            ));
        }
        if config.plugins > 0 {
            add("The check plugins of this file are not run.".to_owned());
        }
        if config.policies > 0 {
            add("The policies of this file are not checked.".to_owned());
        }
    }
    unknown
}

pub fn inputs(files: &impl Files) -> Result<Vec<String>, String> {
    workspace::inputs(files)
}

pub fn lint(files: &impl Files, input: &str) -> Result<Report, String> {
    let input = path::normalize(input)?;
    let workspace = Workspace::find(files, &input)?;
    let mut notices = Vec::new();
    let unknown = config_notices(&workspace, &mut notices);
    let mut loader = Loader {
        files,
        workspace: &workspace,
        sources: Vec::new(),
        known: HashMap::new(),
        notices,
    };
    loader.all();
    let Loader {
        sources,
        known,
        mut notices,
        ..
    } = loader;
    let mut parsed = Vec::with_capacity(sources.len());
    let mut broken = Vec::with_capacity(sources.len());
    for source in &sources {
        let file = crate::proto::parse(&source.text);
        broken.push(source.unread || file.is_err());
        if let Err(error) = &file {
            notices.push(Notice {
                path: source.external.clone(),
                message: format!("This file was not checked: {error}."),
            });
        }
        parsed.push(file.or_else(|_| crate::proto::parse("")));
    }
    let files: Vec<File<'_>> = parsed
        .into_iter()
        .collect::<Result<_, _>>()
        .map_err(|error| error.to_string())?;
    let units: Vec<Unit<'_>> = sources
        .iter()
        .zip(&files)
        .map(|(source, file)| Unit::new(&source.path, file))
        .collect();
    let compiled = Compiled {
        known: &known,
        broken: &broken,
        unknown,
    };
    let targets: Vec<Vec<Target>> = units.iter().map(|unit| compiled.targets(unit)).collect();
    let program = Program::new(units, targets);
    let links: Vec<Option<Linked<'_>>> =
        (0..program.units.len()).map(|at| program.link(at)).collect();
    let mut findings = BTreeSet::new();
    let mut checked = 0;
    let mut compiler = Compiler {
        program: &program,
        links: &links,
        broken: &broken,
        issues: HashMap::new(),
    };
    let external = |at: usize| {
        sources
            .get(at)
            .map(|source| source.external.clone())
            .unwrap_or_default()
    };
    for target in &workspace.targets {
        let local: Vec<usize> = workspace
            .files
            .iter()
            .filter(|(_, found)| found.module == *target)
            .filter_map(|(path, _)| known.get(path).copied())
            .collect();
        if local.is_empty() {
            return Err(workspace.empty(*target));
        }
        checked += local.len();
        let errors = compiler.errors(&local);
        if !errors.is_empty() {
            findings = errors
                .into_iter()
                .map(|(at, range, message)| Finding {
                    path: external(at),
                    range,
                    rule: COMPILE,
                    message,
                })
                .collect();
            break;
        }
        let lint = workspace
            .modules
            .get(*target)
            .and_then(|placed| placed.module.lint.as_ref());
        if let Some(lint) = lint {
            let local: Vec<usize> = local
                .into_iter()
                .filter(|at| broken.get(*at) == Some(&false))
                .collect();
            for hit in Checker::new(&program, &links, &local, lint).run() {
                findings.insert(Finding {
                    path: external(hit.unit),
                    range: hit.range,
                    rule: hit.rule,
                    message: hit.message,
                });
            }
        }
    }
    let mut findings: Vec<Finding> = findings.into_iter().collect();
    findings.sort_by(|left, right| left.order().cmp(&right.order()));
    Ok(Report {
        findings,
        notices,
        files: checked,
    })
}

impl Finding {
    fn order(&self) -> (&str, [usize; 2], &str, &str, [usize; 2]) {
        let range = &self.range;
        (
            &self.path,
            [range.start_line, range.start_column],
            self.rule,
            &self.message,
            [range.end_line, range.end_column],
        )
    }
}
