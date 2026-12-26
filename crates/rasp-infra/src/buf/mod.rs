/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod breaking;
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
mod table;
mod unit;
mod verify;
mod version;
mod walk;
mod wkt;
mod workspace;
mod yaml;

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, VecDeque};

use crate::limit;
use breaking::{Compared, Side, compare, removed};
use check::Scope;
use compile::{Compiled, Compiler};
use eval::{Evaluated, evaluate};
pub use files::{Disk, Entry, Files, Memory};
pub use lines::Range;
use link::{Linked, Program, Target};
use load::{Extra, Loader, Parsed, slots};
pub use rules::has_rule;
use rules::known_rules;
use unit::Unit;
pub use workspace::Inputs;
use workspace::Workspace;

pub const COMPILE: &str = "COMPILE";
pub const MISSING_IMPORT: &str = "imported file does not exist";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub path: String,
    pub range: Range,
    pub rule: &'static str,
    pub message: String,
    pub against: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Notice {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Unchecked {
    pub path: String,
    pub cause: String,
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub notices: Vec<Notice>,
    pub files: usize,
    pub checked: BTreeSet<String>,
    pub unchecked: Vec<Unchecked>,
    pub plugins: Vec<String>,
}

fn names(list: &[&str]) -> String {
    list.join(", ")
}

fn config_notices(
    workspace: &Workspace,
    notices: &mut Vec<Notice>,
    plugins: &mut Vec<String>,
) -> bool {
    let local: BTreeSet<&str> = workspace
        .modules
        .iter()
        .map(|placed| placed.module.name.as_str())
        .collect();
    let mut unknown = false;
    for (path, config) in &workspace.configs {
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
            notices.push(Notice {
                path: path.clone(),
                message: format!(
                    "These dependencies are not downloaded, so names that come from them are not checked: {list}."
                ),
            });
        }
        if config.plugins > 0 || config.policies > 0 {
            plugins.push(path.clone());
        }
    }
    unknown
}

#[must_use]
pub fn brings(import: &str) -> bool {
    wkt::FILES.iter().any(|(path, _)| *path == import)
}

#[must_use]
pub fn inputs(files: &impl Files) -> Vec<String> {
    workspace::inputs(files)
}

pub fn lint(files: &impl Files, input: &str) -> Result<Report, String> {
    Ok(compiled(files, input, linted)?)
}

fn linted(mut run: Run<'_, '_>) -> Result<Report, Stop> {
    run.lint()?;
    Ok(run.finish())
}

pub fn breaking(
    files: &impl Files,
    input: &str,
    old_files: &impl Files,
    old_input: &str,
) -> Result<Report, String> {
    Ok(compiled(files, input, |new| {
        new.against(old_files, old_input)
    })?)
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub lint: Result<Report, String>,
    pub breaking: Result<Report, String>,
}

pub fn lint_against(files: &impl Files, old_files: &impl Files, input: &str) -> Outcome {
    let both = compiled(files, input, |run| {
        let breaking = match run.against(old_files, input) {
            Err(Stop::Empty(_)) => Ok(Report::default()),
            other => other.map_err(Into::into),
        };
        Ok(Outcome {
            lint: linted(run).map_err(Into::into),
            breaking,
        })
    });
    both.unwrap_or_else(|stop| {
        let breaking = match &stop {
            Stop::Empty(_) => deleted(old_files, input),
            Stop::Error(_) => Err(stop.clone()),
        };
        Outcome {
            lint: Err(stop.into()),
            breaking: match breaking {
                Err(Stop::Empty(_)) => Ok(Report::default()),
                other => other.map_err(Into::into),
            },
        }
    })
}

#[derive(Debug, Clone)]
enum Stop {
    Empty(String),
    Error(String),
}

impl From<String> for Stop {
    fn from(message: String) -> Self {
        Self::Error(message)
    }
}

impl From<Stop> for String {
    fn from(stop: Stop) -> Self {
        match stop {
            Stop::Empty(message) | Stop::Error(message) => message,
        }
    }
}

fn deleted(files: &impl Files, input: &str) -> Result<Report, Stop> {
    compiled(files, input, |old| {
        old.compiles("the old files do not compile: ")?;
        old.all_deleted()
    })
}

fn compiled<T>(
    files: &impl Files,
    input: &str,
    work: impl FnOnce(Run<'_, '_>) -> Result<T, Stop>,
) -> Result<T, Stop> {
    let input = path::normalize(input)?;
    let mut workspace = Workspace::find(files, &input)?;
    let mut notices = Vec::new();
    let mut plugins = Vec::new();
    let unknown = config_notices(&workspace, &mut notices, &mut plugins);
    notices.append(&mut workspace.notices);
    let (slots, extra) = (slots(&workspace), Extra::default());
    let mut loader = Loader::new(files, &workspace, &slots, &extra);
    loader.all(&slots)?;
    let Loader { known, parsed, .. } = loader;
    let mut broken: Vec<Option<(Range, String)>> =
        parsed.iter().map(|parsed| parsed.broken.clone()).collect();
    let externals: Vec<&str> = parsed
        .iter()
        .map(|parsed| parsed.slot.external.as_str())
        .collect();
    let bytes = parsed
        .iter()
        .map(|parsed| parsed.file.tokens.source().len());
    let bytes = bytes.sum();
    let units = limit::spread(
        bytes,
        &parsed,
        |parsed| &parsed.slot.external,
        |_, parsed| Unit::new(&parsed.slot.path, &parsed.file),
    );
    for (unit, broken) in units.iter().zip(&mut broken) {
        if unit.has_long_names() && broken.is_none() {
            let message = "the names in this file are too long";
            *broken = Some((Range::FILE, message.to_owned()));
        }
    }
    let resolver = Compiled {
        known: &known,
        broken: &broken,
        unknown,
    };
    let needs: Vec<Vec<usize>> = units.iter().map(|unit| resolver.needs(unit)).collect();
    let targets: Vec<Vec<Target>> = units.iter().map(|unit| resolver.targets(unit)).collect();
    let program = Program::new(units, targets, bytes);
    let links = limit::spread(
        bytes,
        &externals,
        |path| path,
        |at, _| program.link(at).filter(|_| !limit::look()),
    );
    let evaluated = limit::spread(
        bytes,
        &externals,
        |path| path,
        |at, _| evaluate(&program, &links, at).filter(|_| !limit::look()),
    );
    let mut run = Run {
        workspace: &workspace,
        parsed: &parsed,
        program: &program,
        links: &links,
        evaluated: &evaluated,
        externals: &externals,
        locals: Vec::new(),
        errors: BTreeSet::new(),
        causes: Vec::new(),
        findings: BTreeSet::new(),
        report: Report {
            notices,
            plugins,
            ..Report::default()
        },
    };
    run.compile(&known, &broken)?;
    run.causes = causes(&needs, &run.errors);
    let output = work(run);
    limit::discard(bytes, evaluated);
    limit::discard(bytes, links);
    limit::discard(bytes, program.units);
    limit::discard(bytes, parsed);
    output
}

type CompileError = (usize, Range, String);

struct Run<'r, 'a> {
    workspace: &'r Workspace,
    parsed: &'r [Parsed<'a>],
    program: &'r Program<'a>,
    links: &'r [Option<Linked<'a>>],
    evaluated: &'r [Option<Evaluated>],
    externals: &'r [&'r str],
    locals: Vec<Vec<usize>>,
    errors: BTreeSet<CompileError>,
    causes: Vec<Option<Cause>>,
    findings: BTreeSet<Finding>,
    report: Report,
}

impl Run<'_, '_> {
    fn external(&self, at: usize) -> String {
        let parsed = self.parsed.get(at);
        parsed.map_or_default(|parsed| parsed.slot.external.clone())
    }

    fn compile(
        &mut self,
        known: &HashMap<String, usize>,
        broken: &[Option<(Range, String)>],
    ) -> Result<(), Stop> {
        let mut compiler = Compiler {
            program: self.program,
            links: self.links,
            evaluated: self.evaluated,
            broken,
            externals: self.externals,
            issues: HashMap::new(),
        };
        let mut empty = Vec::new();
        for target in &self.workspace.targets {
            let own = self.workspace.files.iter();
            let local: Vec<usize> = own
                .filter(|(_, found)| found.module == *target)
                .filter_map(|(path, _)| known.get(path).copied())
                .collect();
            if local.is_empty() && !self.workspace.is_partial(*target) {
                empty.push(*target);
            }
            self.report.files += local.len();
            let checked: Vec<String> = local.iter().map(|at| self.external(*at)).collect();
            self.report.checked.extend(checked);
            self.errors.append(&mut compiler.errors(&local));
            self.locals.push(local);
        }
        for target in &empty {
            let message = self.workspace.empty(*target);
            if empty.len() == self.workspace.targets.len() {
                return Err(Stop::Empty(message));
            }
            self.report.notices.push(Notice {
                path: self.workspace.dir(*target),
                message: format!("{message}."),
            });
        }
        Ok(())
    }

    fn lint(&mut self) -> Result<(), String> {
        for (at, range, message) in std::mem::take(&mut self.errors) {
            let parsed = self.parsed.get(at);
            if parsed.is_some_and(|parsed| !parsed.slot.is_hidden) {
                self.findings.insert(Finding {
                    path: self.external(at),
                    range,
                    rule: COMPILE,
                    message,
                    against: String::new(),
                });
            }
        }
        let causes = std::mem::take(&mut self.causes);
        self.rules(&causes)
    }

    fn rules(&mut self, causes: &[Option<Cause>]) -> Result<(), String> {
        let workspace = self.workspace;
        let modules = || {
            let targets = workspace.targets.iter();
            targets.filter_map(|target| Some(&workspace.modules.get(*target)?.module))
        };
        let mut unsure = BTreeSet::new();
        for (module, local) in modules().zip(std::mem::take(&mut self.locals)) {
            for at in &local {
                if let Some(Some((cause, line, message))) = causes.get(*at)
                    && cause != at
                {
                    self.uncheck(*at, *cause, *line, message.clone());
                }
            }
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
                .filter(|at| causes.get(*at) == Some(&None))
                .collect();
            let set = local.iter().copied().collect();
            let scope = Scope {
                program: self.program,
                lint,
                externals: self.externals,
                rules,
                links: self.links,
                order: &local,
                local: &set,
            };
            let outcome = scope.run(self.evaluated);
            for (at, (line, message)) in outcome.faults {
                self.uncheck(at, at, line, message);
            }
            unsure.extend(outcome.unchecked);
            for hit in outcome.hits {
                self.findings.insert(Finding {
                    path: self.external(hit.unit),
                    range: hit.range,
                    rule: hit.rule,
                    message: hit.message,
                    against: String::new(),
                });
            }
        }
        for at in unsure {
            let path = self.external(at);
            self.report.notices.push(Notice {
                path,
                message: "Some CEL expressions or example values of the protovalidate rules in this file were not checked.".to_owned(),
            });
        }
        Ok(())
    }

    fn side(&self) -> Side<'_> {
        Side::new(
            self.workspace,
            self.program,
            self.links,
            self.evaluated,
            self.externals,
        )
    }

    fn compared<'t>(&'t self, side: &'t Side<'t>) -> Compared<'t, 't> {
        let targets = self.workspace.targets.iter().zip(&self.locals);
        Compared {
            side,
            targets: targets
                .filter(|(_, local)| !local.is_empty())
                .map(|(module, local)| breaking::Target {
                    module: *module,
                    local,
                })
                .collect(),
        }
    }

    fn compiles(&self, side: &str) -> Result<(), Stop> {
        let Some((at, range, message)) = self.errors.first() else {
            return Ok(());
        };
        let (path, line) = (self.external(*at), range.start_line);
        Err(Stop::Error(format!("{side}{path}:{line}: {message}")))
    }

    fn all_deleted(&self) -> Result<Report, Stop> {
        let program = Program::new(Vec::new(), Vec::new(), 0);
        let new = Side::new(self.workspace, &program, &[], &[], &[]);
        let old = self.side();
        let mut report = self.report.clone();
        report.findings = sorted(removed(&new, &self.compared(&old))?);
        Ok(report)
    }

    fn against(&self, old_files: &impl Files, old_input: &str) -> Result<Report, Stop> {
        self.compiles("")?;
        let is_read = Cell::new(false);
        let result = compiled(old_files, old_input, |old| {
            is_read.set(true);
            old.compiles("the old files do not compile: ")?;
            let (side, old_side) = (self.side(), old.side());
            let (new_images, old_images) = (self.compared(&side), old.compared(&old_side));
            if new_images.targets.is_empty() {
                return old.all_deleted();
            }
            let mut report = self.report.clone();
            for notice in &old.report.notices {
                if !report.notices.contains(notice) {
                    report.notices.push(notice.clone());
                }
            }
            if !old_images.targets.is_empty() {
                report.findings = sorted(compare(new_images, &old_images)?);
            }
            Ok(report)
        });
        result.map_err(|stop| match stop {
            Stop::Error(message) if !is_read.get() => {
                Stop::Error(format!("the old files cannot be read: {message}"))
            }
            stop => stop,
        })
    }

    fn uncheck(&mut self, at: usize, cause: usize, line: usize, message: String) {
        self.report.unchecked.push(Unchecked {
            path: self.external(at),
            cause: self.external(cause),
            line,
            message,
        });
    }

    fn finish(mut self) -> Report {
        self.report.unchecked.sort();
        self.report.findings = sorted(self.findings);
        self.report
    }
}

fn sorted(findings: BTreeSet<Finding>) -> Vec<Finding> {
    let mut output: Vec<Finding> = findings.into_iter().collect();
    output.sort_by(|left, right| left.order().cmp(&right.order()));
    output.dedup_by(|left, right| left.order() == right.order());
    output
}

type Cause = (usize, usize, String);

fn causes(needs: &[Vec<usize>], errors: &BTreeSet<CompileError>) -> Vec<Option<Cause>> {
    let mut causes: Vec<Option<Cause>> = vec![None; needs.len()];
    let mut waiting = VecDeque::new();
    for (at, range, message) in errors {
        if let Some(cause @ None) = causes.get_mut(*at) {
            *cause = Some((*at, range.start_line, message.clone()));
            waiting.push_back(*at);
        }
    }
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); needs.len()];
    for (user, needed) in needs.iter().enumerate() {
        for at in needed {
            if let Some(users) = users.get_mut(*at) {
                users.push(user);
            }
        }
    }
    while let Some(at) = waiting.pop_front() {
        let cause = causes.get(at).cloned().flatten();
        for user in users.get(at).into_iter().flatten() {
            if let Some(known @ None) = causes.get_mut(*user) {
                known.clone_from(&cause);
                waiting.push_back(*user);
            }
        }
    }
    causes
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
