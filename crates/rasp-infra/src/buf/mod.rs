/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod cel;
mod check;
mod comments;
mod compile;
mod config;
mod eval;
mod features;
mod files;
mod lines;
mod link;
mod load;
mod locate;
mod names;
mod option;
mod path;
mod pattern;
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
use eval::{Evaluated, evaluate};
pub use files::{Disk, Entry, Files, Memory};
pub use lines::Range;
use link::{Linked, Program, Target};
use load::{Loader, slots};
use rules::known_rules;
use unit::Unit;
use workspace::Workspace;

pub const COMPILE: &str = "COMPILE";
pub const MISSING_IMPORT: &str = "imported file does not exist";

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
    let slots = slots(&workspace);
    let mut loader = Loader::new(files, &slots, notices);
    loader.all()?;
    let Loader {
        known,
        parsed,
        mut notices,
        ..
    } = loader;
    let broken: Vec<bool> = parsed.iter().map(|parsed| parsed.broken).collect();
    let units: Vec<Unit<'_>> = parsed
        .iter()
        .map(|parsed| Unit::new(&parsed.slot.path, &parsed.file))
        .collect();
    let resolver = Compiled {
        known: &known,
        broken: &broken,
        unknown,
    };
    let targets: Vec<Vec<Target>> = units.iter().map(|unit| resolver.targets(unit)).collect();
    let program = Program::new(units, targets);
    let links: Vec<Option<Linked<'_>>> = (0..program.units.len())
        .map(|at| program.link(at))
        .collect();
    let evaluated: Vec<Option<Evaluated>> = (0..program.units.len())
        .map(|at| evaluate(&program, &links, at))
        .collect();
    let mut findings = BTreeSet::new();
    let mut checked = 0;
    let mut unchecked = BTreeSet::new();
    let mut compiler = Compiler {
        program: &program,
        links: &links,
        evaluated: &evaluated,
        broken: &broken,
        issues: HashMap::new(),
    };
    let external = |at: usize| {
        parsed
            .get(at)
            .map_or_default(|parsed| parsed.slot.external.clone())
    };
    let locals: Vec<Vec<usize>> = workspace
        .targets
        .iter()
        .map(|target| {
            let own = workspace.files.iter();
            own.filter(|(_, found)| found.module == *target)
                .filter_map(|(path, _)| known.get(path).copied())
                .collect()
        })
        .collect();
    for (target, local) in workspace.targets.iter().zip(&locals) {
        if local.is_empty() {
            return Err(workspace.empty(*target));
        }
        checked += local.len();
        let errors = compiler.errors(local);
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
    }
    let modules = || {
        let targets = workspace.targets.iter();
        targets.filter_map(|target| Some(&workspace.modules.get(*target)?.module))
    };
    if findings.is_empty() {
        for (module, local) in modules().zip(locals) {
            let Some(lint) = &module.lint else {
                continue;
            };
            let rules = lint.rules.as_ref().map_err(Clone::clone)?;
            if !lint.lenient {
                for other in modules() {
                    known_rules(lint.version, &other.uses)?;
                }
            }
            let local: Vec<usize> = local
                .into_iter()
                .filter(|at| broken.get(*at) == Some(&false))
                .collect();
            let outcome = Checker::new(&program, &links, &local, lint, rules).run(&evaluated);
            if let Some(message) = outcome.failure {
                return Err(format!("Failed with code unknown: {message}"));
            }
            unchecked.extend(outcome.unchecked);
            for hit in outcome.hits {
                findings.insert(Finding {
                    path: external(hit.unit),
                    range: hit.range,
                    rule: hit.rule,
                    message: hit.message,
                });
            }
        }
    }
    notices.extend(unchecked.into_iter().map(|at| Notice {
        path: external(at),
        message: "Some CEL expressions or example values of the protovalidate rules in this file were not checked.".to_owned(),
    }));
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
