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
mod guess;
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

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use crate::limit;
use check::Scope;
use compile::{Compiled, Compiler};
use eval::{Evaluated, evaluate};
pub use files::{Disk, Entry, Files, Memory};
use guess::{Attempt, Edge, Refused};
pub use guess::{EndingWith, Guess, Reason, Unresolved};
pub use lines::Range;
use link::{Linked, Program, Target};
use load::{Extra, Loader, Parsed, Slot, slots};
pub use rules::has_rule;
use rules::known_rules;
use unit::Unit;
pub use workspace::Inputs;
use workspace::Workspace;

pub const COMPILE: &str = "COMPILE";
const MISSING_IMPORT: &str = "imported file does not exist";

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
    pub unresolved: Vec<Unresolved>,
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
pub fn inputs(files: &impl Files) -> Vec<String> {
    workspace::inputs(files)
}

pub fn lint(files: &impl Files, input: &str) -> Result<Report, String> {
    let input = path::normalize(input)?;
    let mut workspace = Workspace::find(files, &input)?;
    let slots = slots(&workspace);
    let notices = std::mem::take(&mut workspace.notices);
    attempt(files, &workspace, &slots, notices, None).map(|attempt| attempt.report)
}

pub fn lint_guessing(files: &impl Files, input: &str, guess: &Guess<'_>) -> Result<Report, String> {
    let input = path::normalize(input)?;
    let mut workspace = Workspace::find(files, &input)?;
    let notices = std::mem::take(&mut workspace.notices);
    guess::lint(files, &workspace, notices, guess)
}

fn attempt(
    files: &impl Files,
    workspace: &Workspace,
    slots: &[Slot],
    mut found_notices: Vec<Notice>,
    guess: Option<(&Guess<'_>, &Refused)>,
) -> Result<Attempt, String> {
    let mut notices = Vec::new();
    let mut plugins = Vec::new();
    let unknown = config_notices(workspace, &mut notices, &mut plugins);
    notices.append(&mut found_notices);
    let extra = Extra::default();
    let mut loader = Loader::new(
        files,
        workspace,
        slots,
        &extra,
        guess.map(|(guess, _)| guess),
    );
    loader.all(slots)?;
    let Loader {
        known,
        parsed,
        borrowed,
        several,
        ..
    } = loader;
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
        guess,
        several: &several,
        borrowed: &borrowed,
    };
    let named = || units.iter().zip(&parsed);
    let needs: Vec<Vec<usize>> = named()
        .map(|(unit, parsed)| resolver.needs(unit, parsed.slot))
        .collect();
    let targets: Vec<Vec<Target>> = named()
        .map(|(unit, parsed)| resolver.targets(unit, parsed.slot))
        .collect();
    let unresolved: Vec<Unresolved> = named()
        .flat_map(|(unit, parsed)| resolver.unresolved(unit, parsed.slot))
        .collect();
    let edges: Vec<Vec<Edge>> = named()
        .map(|(unit, parsed)| resolver.edges(unit, parsed.slot))
        .collect();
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
        workspace,
        parsed: &parsed,
        program: &program,
        links: &links,
        evaluated: &evaluated,
        externals: &externals,
        locals: Vec::new(),
        findings: BTreeSet::new(),
        report: Report {
            notices,
            plugins,
            unresolved,
            ..Report::default()
        },
    };
    let errors = run.compile(&known, &broken, guess.is_some())?;
    let causes = causes(&needs, &errors);
    let blamed = blamed(&needs, &edges, &errors, &externals);
    let named_errors = blamed.keys().cloned().collect();
    run.add_errors(errors);
    run.rules(&causes)?;
    let report = run.finish();
    limit::discard(bytes, evaluated);
    limit::discard(bytes, links);
    limit::discard(bytes, program.units);
    limit::discard(bytes, parsed);
    let borrowed = edges
        .into_iter()
        .flatten()
        .filter_map(|edge| {
            let candidate = borrowed.get(&edge.1)?.clone();
            Some((edge, candidate))
        })
        .collect();
    Ok(Attempt {
        report,
        errors: named_errors,
        borrowed,
        blamed,
    })
}

fn blamed(
    needs: &[Vec<usize>],
    edges: &[Vec<Edge>],
    errors: &BTreeSet<CompileError>,
    externals: &[&str],
) -> BTreeMap<guess::Error, BTreeSet<Edge>> {
    let mut known: HashMap<usize, BTreeSet<Edge>> = HashMap::new();
    let is_sure = edges.iter().all(Vec::is_empty);
    let mut output = BTreeMap::new();
    for (at, range, message) in errors {
        let found = known.entry(*at).or_insert_with(|| {
            if is_sure {
                return BTreeSet::new();
            }
            let mut seen = BTreeSet::from([*at]);
            let mut waiting = vec![*at];
            let mut found = BTreeSet::new();
            while let Some(at) = waiting.pop() {
                if limit::step() {
                    break;
                }
                found.extend(edges.get(at).into_iter().flatten().cloned());
                let next = needs.get(at).into_iter().flatten();
                waiting.extend(next.filter(|next| seen.insert(**next)));
            }
            found
        });
        let path = externals.get(*at).map_or("", |path| path).to_owned();
        output.insert((path, *range, message.clone()), found.clone());
    }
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
        is_guessed: bool,
    ) -> Result<BTreeSet<CompileError>, String> {
        let mut compiler = Compiler {
            program: self.program,
            links: self.links,
            evaluated: self.evaluated,
            broken,
            is_guessed,
            externals: self.externals,
            issues: HashMap::new(),
        };
        let mut errors = BTreeSet::new();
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
            errors.append(&mut compiler.errors(&local));
            self.locals.push(local);
        }
        for target in &empty {
            let message = self.workspace.empty(*target);
            if empty.len() == self.workspace.targets.len() {
                return Err(message);
            }
            self.report.notices.push(Notice {
                path: self.workspace.dir(*target),
                message: format!("{message}."),
            });
        }
        Ok(errors)
    }

    fn add_errors(&mut self, errors: BTreeSet<CompileError>) {
        for (at, range, message) in errors {
            let parsed = self.parsed.get(at);
            if parsed.is_some_and(|parsed| !parsed.slot.is_hidden) {
                self.findings.insert(Finding {
                    path: self.external(at),
                    range,
                    rule: COMPILE,
                    message,
                });
            }
        }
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
        self.report.findings = self.findings.into_iter().collect();
        self.report
            .findings
            .sort_by(|left, right| left.order().cmp(&right.order()));
        self.report
    }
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
