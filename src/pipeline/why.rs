use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;

use super::cache::{self, Content, Reads};
use super::graph::Node;
use super::machine::{self, Wanted};
use super::notes::{Change, Difference, End, INSIDE, LastRun, Notes, Part, inside_the_task};
use super::programs;
use super::secrets::Secrets;
use super::{Hashed, Hashes, Keyring, inputs_for, step, step_of};
use crate::style::visible_lines;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Reason {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    change: Option<&'static str>,
    #[serde(rename = "where", skip_serializing_if = "Option::is_none")]
    place: Option<String>,
    text: String,
    #[serde(skip)]
    is_expected: bool,
}

const FIRST: &str = "first";
const NEVER: &str = "never";

impl Reason {
    fn new(kind: &'static str, text: impl Into<String>) -> Self {
        Self {
            kind,
            name: None,
            change: None,
            place: None,
            text: text.into(),
            is_expected: false,
        }
    }

    fn expected(kind: &'static str, text: impl Into<String>) -> Self {
        Self {
            is_expected: true,
            ..Self::new(kind, text)
        }
    }

    pub(super) fn option(name: &str) -> Vec<Self> {
        vec![Self {
            name: Some(name.to_owned()),
            ..Self::expected("option", format!("`{name}` was given"))
        }]
    }

    fn hide(&mut self, secrets: &Secrets) {
        let texts = [
            Some(&mut self.text),
            self.name.as_mut(),
            self.place.as_mut(),
        ];
        for text in texts.into_iter().flatten() {
            secrets.hide(text);
        }
    }
}

pub(super) fn is_first(reasons: &[Reason]) -> bool {
    reasons.iter().any(|reason| reason.kind == FIRST)
}

pub(super) fn in_short(reasons: &[Reason]) -> Option<String> {
    let (first, others) = reasons.split_first()?;
    if first.is_expected {
        return None;
    }
    let place = first.place.as_ref().map(|place| format!(" ({place})"));
    let more = (!others.is_empty()).then(|| format!(", and {} more", others.len()));
    let text = format!(
        "{}{}{}",
        first.text,
        place.unwrap_or_default(),
        more.unwrap_or_default()
    );
    Some(visible_lines(&text).replace('\n', " "))
}

pub(super) fn line(reasons: &[Reason]) -> Option<String> {
    let start = match reasons.first()?.kind {
        FIRST | NEVER => "ran",
        _ => "ran again",
    };
    in_short(reasons).map(|text| format!("{start}: {text}"))
}

const fn word(change: Change) -> &'static str {
    match change {
        Change::Changed => "changed",
        Change::New => "new",
        Change::Gone => "gone",
    }
}

const fn said(change: Change) -> &'static str {
    match change {
        Change::Changed => "changed",
        Change::New => "is new",
        Change::Gone => "is gone",
    }
}

const fn counts(change: Change) -> &'static str {
    match change {
        Change::Changed => "changed",
        Change::New => "counts now",
        Change::Gone => "does not count any more",
    }
}

pub(super) struct Question<'a> {
    pub(super) ring: Keyring<'a>,
    pub(super) index: usize,
    pub(super) node: &'a Node,
    pub(super) keys: &'a [Option<String>],
    pub(super) hashes: &'a mut Hashes,
    pub(super) unread: Option<&'a str>,
    pub(super) is_told: bool,
    pub(super) last: Option<LastRun>,
}

impl Question<'_> {
    pub(super) fn answer(&mut self, key: Option<&str>, notes: &Notes) -> Vec<Reason> {
        let mut reasons = match key {
            Some(key) => self.since_the_last_run(key, notes),
            None => vec![self.never()],
        };
        for reason in &mut reasons {
            reason.hide(self.ring.secrets);
        }
        reasons
    }

    fn never(&self) -> Reason {
        let spec = &self.node.spec;
        if let Some(why) = self.unread {
            return Reason {
                is_expected: self.is_told,
                ..Reason::new(NEVER, why)
            };
        }
        let expected = if spec.cache == Some(false) {
            Some("`cache = false` keeps no result".to_owned())
        } else if spec.serves.is_some() {
            Some("a task that serves keeps no result".to_owned())
        } else if inputs_for(self.node).is_none() {
            Some("without `inputs` or `cache = true`, rasp keeps no result of it".to_owned())
        } else if step_of(self.node).is_some() && step::is_outside_the_files(self.node) {
            Some("its `args` read more than files, so rasp keeps no result of it".to_owned())
        } else {
            None
        };
        if let Some(text) = expected {
            return Reason::expected(NEVER, text);
        }
        let mut deps = self.node.deps.iter();
        let unkept = deps.find(|dep| self.keys.get(**dep).is_none_or(Option::is_none));
        let unkept = unkept.and_then(|dep| self.ring.graph.nodes.get(*dep));
        unkept.map_or_else(
            || Reason::expected(NEVER, "rasp cannot tell what it reads"),
            |dep| Reason {
                name: Some(dep.id.clone()),
                ..Reason::new(
                    NEVER,
                    format!("nothing is kept of {}, which it depends on", dep.id),
                )
            },
        )
    }

    fn since_the_last_run(&mut self, key: &str, notes: &Notes) -> Vec<Reason> {
        let spec = &self.node.spec;
        if spec.setup && (spec.creates.is_empty() || spec.inputs.is_none()) {
            let text = "a setup task without `inputs` and `creates` runs each time it is needed";
            return vec![Reason::expected(NEVER, text)];
        }
        let Some(last) = self.last.take() else {
            return vec![Reason::new(FIRST, "no earlier run is in the cache")];
        };
        let rasp = env!("CARGO_PKG_VERSION");
        if last.rasp != rasp {
            let text = format!("rasp is {rasp} now, the last run used {}", last.rasp);
            return vec![Reason::new("rasp", text)];
        }
        let found = self.differences(&last, notes);
        if !found.is_empty() {
            let mut finder = Finder::new(self, notes);
            return found.iter().map(|found| finder.reason(found)).collect();
        }
        if last.key != key {
            return vec![Reason::new(
                "other",
                "an input changed that rasp cannot name",
            )];
        }
        vec![match last.end {
            End::Failed => Reason::new("failed", "its last run failed"),
            End::FilesChanged => {
                Reason::new("unkept", "files it reads changed during its last run")
            }
            End::NotKept => Reason::new("unkept", "nothing was kept of its last run"),
            End::Kept if spec.setup => {
                Reason::new("result", "what it `creates` changed or is gone")
            }
            End::Kept => Reason::new("result", "its kept result is gone or cannot be used"),
        }]
    }

    fn contents(&mut self) -> Vec<(PathBuf, Arc<Content>)> {
        let node = self.node;
        let own = Hashed::of(node).and_then(|wanted| {
            let content = Arc::clone(self.hashes.get(&wanted)?);
            Some((wanted.dir, content))
        });
        let upstream = self
            .hashes
            .upstream(self.index, false, || Hashed::upstream(node));
        let upstream = upstream.unwrap_or_default().into_iter();
        let upstream = upstream.map(|(wanted, content)| (wanted.dir.clone(), content));
        own.into_iter().chain(upstream).collect()
    }

    fn shown(&self, found: &Difference) -> String {
        let name = &found.name;
        if found.part != Part::Inputs || name.is_empty() {
            return name.clone();
        }
        let folder = if name.ends_with('/') { "/" } else { "" };
        let path = self.node.dir.join(name);
        let shown = crate::engine::relative(&self.ring.loaded.root, &path);
        cache::plain(&shown) + folder
    }

    fn differences(&self, last: &LastRun, notes: &Notes) -> Vec<Difference> {
        let loaded = self.ring.loaded;
        let mut found = last.differences(notes);
        found.extend(last.differences_of_settings(
            self.ring.cache,
            &loaded.id_of_settings(),
            || loaded.settings().clone(),
        ));
        let own = inside_the_task(&self.node.task);
        let is_own = |name: &str| name.contains(&own);
        let settings: Vec<String> = found
            .iter()
            .filter(|found| found.part == Part::Settings)
            .map(|found| found.name.clone())
            .collect();
        let has_settings = |config: &str| {
            let mut names = settings.iter();
            names.any(|name| {
                name.split_once(INSIDE)
                    .is_some_and(|(file, _)| file == config)
            })
        };
        let is_told_by_the_task = found.iter().any(|found| found.part == Part::Task);
        let changes_the_task = settings.iter().any(|name| is_own(name));
        let rank = |found: &Difference| match found.part {
            Part::Settings if is_own(&found.name) => 0,
            Part::Task => 0,
            Part::Inputs => 1,
            Part::Upstream | Part::Workspace => 2,
            Part::Settings => 3,
            Part::Around | Part::Project | Part::Names => 4,
            Part::PassedVariables | Part::CompilerVariables | Part::Variables | Part::Secrets => 5,
            Part::Programs => 6,
            Part::Compared => 7,
            Part::Dependencies => 8,
        };
        found.sort_by_key(rank);
        let mut seen = BTreeSet::new();
        found.retain(|found| match found.part {
            Part::Settings if found.name.is_empty() => !is_told_by_the_task,
            Part::Settings => found.name.contains(INSIDE) || !has_settings(&found.name),
            Part::Task => !changes_the_task,
            Part::Inputs | Part::Upstream | Part::Workspace | Part::Around | Part::Project => {
                let shown = self.shown(found);
                !settings.contains(&shown) && seen.insert(shown)
            }
            Part::Names => seen.insert(found.name.clone()),
            Part::PassedVariables | Part::CompilerVariables | Part::Variables | Part::Secrets => {
                seen.insert(format!("${}", found.name))
            }
            Part::Programs | Part::Compared | Part::Dependencies => true,
        });
        found
    }
}

struct Finder<'q, 'a> {
    question: &'q mut Question<'a>,
    notes: &'q Notes,
    patterns: Vec<(String, Reads)>,
    contents: Option<Vec<(PathBuf, Arc<Content>)>>,
}

impl<'q, 'a> Finder<'q, 'a> {
    fn new(question: &'q mut Question<'a>, notes: &'q Notes) -> Self {
        let inputs = question.node.spec.inputs.iter().flatten();
        let patterns = inputs
            .filter(|input| !input.starts_with('!'))
            .filter_map(|input| {
                let reads = Reads::new(std::slice::from_ref(input), &[], false).ok()?;
                Some((input.clone(), reads))
            })
            .collect();
        Self {
            question,
            notes,
            patterns,
            contents: None,
        }
    }

    fn reason(&mut self, found: &Difference) -> Reason {
        let name = self.question.shown(found);
        let is_of = |change| found.change == change;
        let (kind, text) = match found.part {
            Part::Settings => {
                let (file, setting) = name.split_once(INSIDE).unwrap_or((&name, ""));
                let setting = setting.trim_end_matches(INSIDE).replace(INSIDE, ".");
                if file.is_empty() {
                    return Reason::new("setting", "the settings changed");
                }
                if setting.is_empty() && is_of(Change::Changed) {
                    let text = format!("the text of {file} changed, though no setting did");
                    return Reason {
                        name: Some(file.to_owned()),
                        change: Some(word(found.change)),
                        ..Reason::new("setting", text)
                    };
                }
                let text = if setting.is_empty() {
                    format!("{file} {}", said(found.change))
                } else {
                    format!("`{setting}` {}", said(found.change))
                };
                return Reason {
                    name: Some(setting).filter(|setting| !setting.is_empty()),
                    change: Some(word(found.change)),
                    place: Some(file.to_owned()),
                    ..Reason::new("setting", text)
                };
            }
            Part::Task => {
                let name = name.replace(INSIDE, ".");
                ("setting", format!("its `{name}` {}", said(found.change)))
            }
            Part::Inputs
            | Part::Upstream
            | Part::Workspace
            | Part::Around
            | Part::Project
            | Part::Names => match name.as_str() {
                "" => ("folder", "files in its folder changed".to_owned()),
                folder if folder.ends_with('/') && is_of(Change::Changed) => {
                    ("folder", format!("files in {folder} changed"))
                }
                folder if folder.ends_with('/') => {
                    ("folder", format!("{folder} {}", said(found.change)))
                }
                _ => ("file", format!("{name} {}", said(found.change))),
            },
            Part::PassedVariables | Part::CompilerVariables | Part::Variables | Part::Secrets => (
                "variable",
                format!("the variable {name} {}", counts(found.change)),
            ),
            Part::Programs if name == programs::BROWSERS => {
                ("program", "the installed browsers changed".to_owned())
            }
            Part::Programs => (
                "program",
                format!("the program {name} {}", counts(found.change)),
            ),
            Part::Compared => ("compared", format!("{name} {}", counts(found.change))),
            Part::Dependencies => (
                "task",
                match found.change {
                    Change::Changed => format!("the task {name}, which it depends on, changed"),
                    Change::New => format!("it depends on the task {name} now"),
                    Change::Gone => format!("it does not depend on the task {name} any more"),
                },
            ),
        };
        Reason {
            place: self.place(found),
            name: Some(name),
            change: Some(word(found.change)),
            ..Reason::new(kind, text)
        }
    }

    fn of_the_task(&self, field: &str) -> String {
        let task = &self.question.node.task;
        let file = self.question.ring.loaded.file_of_the_task(task);
        let file = file.map_or_default(|file| format!(" in {file}"));
        format!("{field} of {task}{file}")
    }

    fn step(&self) -> Option<&'static str> {
        step_of(self.question.node).map(super::config::Step::description)
    }

    fn place(&mut self, found: &Difference) -> Option<String> {
        let spec = &self.question.node.spec;
        let name = found.name.as_str();
        Some(match found.part {
            Part::Settings | Part::Compared => return None,
            Part::Task => self.of_the_task("the settings"),
            Part::Inputs => self.place_of_an_input(name),
            Part::Upstream => "in a package it depends on".to_owned(),
            Part::Workspace => "counts for every package of the workspace".to_owned(),
            Part::Around => self.step().map_or_else(
                || "chooses which programs run".to_owned(),
                |step| format!("`{step}` reads it as a setting"),
            ),
            Part::Project => format!("`{}` reads it too", self.step()?),
            Part::Names => format!("`{}` looks at every name of a Python file", self.step()?),
            Part::PassedVariables => self.of_the_task("`pass_env`"),
            Part::CompilerVariables => "compilers read it".to_owned(),
            Part::Secrets if spec.needs_env.iter().any(|needed| needed == name) => {
                self.of_the_task("`needs_env`")
            }
            Part::Secrets => self.of_the_task("`env_file`"),
            Part::Variables => return self.place_of_a_variable(name),
            Part::Programs => return self.place_of_a_program(name),
            Part::Dependencies if spec.deps.is_empty() => return None,
            Part::Dependencies => self.of_the_task("`deps`"),
        })
    }

    fn place_of_an_input(&self, name: &str) -> String {
        let spec = &self.question.node.spec;
        if spec.inputs.is_none() {
            return match self.step() {
                Some(step) => format!("`{step}` reads every file of its folder"),
                None if spec.setup => "a setup task without `inputs` counts every file".to_owned(),
                None => self.of_the_task("`cache = true`") + " counts every file",
            };
        }
        let folder = name.strip_suffix('/');
        let mut patterns = self.patterns.iter();
        let pattern = patterns.find(|(_, reads)| {
            folder.map_or_else(|| reads.file(name), |folder| reads.may_be_below(folder))
        });
        match pattern {
            Some((pattern, _)) => self.of_the_task(&format!("`{pattern}` in `inputs`")),
            None if name.is_empty() => self.of_the_task("`inputs`"),
            None => self.of_the_task("`args`"),
        }
    }

    fn place_of_a_variable(&mut self, name: &str) -> Option<String> {
        if let Some(step) = self.step() {
            return Some(format!("programs of `{step}` read it"));
        }
        if machine::is_in_the_task(self.question.node, name) {
            return Some(self.of_the_task("the command"));
        }
        if let Some(file) = self.file_that_names(Wanted::Variable(name)) {
            return Some(format!("{file} reads it"));
        }
        machine::is_read_by_tools(name).then(|| "many programs read it".to_owned())
    }

    fn place_of_a_program(&mut self, name: &str) -> Option<String> {
        if let Some(step) = self.step() {
            return Some(format!("`{step}` may start it"));
        }
        if machine::words(self.question.node).any(|word| word == name) {
            return Some(self.of_the_task("the command"));
        }
        let root = &self.question.ring.loaded.root;
        let wanted = Wanted::Program(name);
        let called = machine::called_files(self.question.node, root);
        let file = called
            .into_iter()
            .find(|path| machine::does_name(path, wanted))
            .map(|path| crate::engine::relative(root, &path));
        if let Some(file) = file.or_else(|| self.file_that_names(wanted)) {
            return Some(format!("{file} starts it"));
        }
        let known = self.notes.of(Part::Programs)?;
        let starter = programs::starters_of(name).into_iter();
        let starter = starter
            .filter(|starter| known.contains_key(starter))
            .min()?;
        Some(format!("{starter} starts it"))
    }

    fn file_that_names(&mut self, wanted: Wanted<'_>) -> Option<String> {
        let question = &mut *self.question;
        let contents = self.contents.get_or_insert_with(|| question.contents());
        let root = &self.question.ring.loaded.root;
        contents.iter().find_map(|(dir, content)| {
            let file = machine::file_that_names(dir, content, wanted)?;
            Some(crate::engine::relative(root, &dir.join(file)))
        })
    }
}
