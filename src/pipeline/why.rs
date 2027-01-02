use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use super::cache::Reads;
use super::graph::Node;
use super::machine::{self, Wanted};
use super::notes::{self, Change, Difference, Differences, End, INSIDE, LastRun, Notes, Part};
use super::programs;
use super::secrets::Secrets;
use super::{BASE, Keyring, beyond, inputs_for, place_of, relative_dir, step, step_of};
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
    #[serde(skip_serializing_if = "Option::is_none")]
    count: Option<usize>,
    text: String,
    #[serde(skip)]
    is_expected: bool,
}

const FIRST: &str = "first";
const NEVER: &str = "never";
const MORE: &str = "more";
const ELSEWHERE: &str = "elsewhere";
const MOST_REASONS: usize = 50;
const CHOOSE_FILES: [&str; 9] = [
    "inputs", "outputs", "args", "cache", "folder", "cwd", "setup", "exclude", "include",
];
const IGNORE_FILES: [&str; 2] = [".gitignore", ".git/info/exclude"];
const NOT_COMPARED: &str = "an input changed, but rasp cannot say which";
const REST_NOT_COMPARED: &str = "rasp cannot say what else changed";
const ANOTHER_KEY: &str = "the last run was on another machine, or its key is gone";
const NO_KEY: &str = "it could keep no key at the last run";

impl Reason {
    fn new(kind: &'static str, text: impl Into<String>) -> Self {
        Self {
            kind,
            name: None,
            change: None,
            place: None,
            count: None,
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

#[derive(Debug, Default)]
pub(super) struct Told {
    elsewhere: bool,
}

pub(super) fn say_once(reasons: &mut [Reason], told: &mut Told) {
    if let Some(first) = reasons.first_mut()
        && first.kind == ELSEWHERE
    {
        first.is_expected = std::mem::replace(&mut told.elsewhere, true);
    }
}

pub(super) fn in_short(reasons: &[Reason]) -> Option<String> {
    let (first, others) = reasons.split_first()?;
    if first.is_expected {
        return None;
    }
    let place = first.place.as_ref().map(|place| format!(" ({place})"));
    let others: usize = others
        .iter()
        .filter(|other| other.kind != ELSEWHERE)
        .map(|other| other.count.unwrap_or(1))
        .sum();
    let more = (others > 0).then(|| format!(", and {others} more"));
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
        Change::Counted => "counted",
        Change::LeftOut => "left-out",
    }
}

const fn said(change: Change) -> &'static str {
    match change {
        Change::Changed => "changed",
        Change::New => "is new",
        Change::Gone => "is gone",
        Change::Counted => "counts now",
        Change::LeftOut => "does not count any more",
    }
}

const fn counts(change: Change) -> &'static str {
    match change {
        Change::Changed => "changed",
        Change::New | Change::Counted => "counts now",
        Change::Gone | Change::LeftOut => "does not count any more",
    }
}

pub(super) struct Question<'a> {
    pub(super) ring: Keyring<'a>,
    pub(super) node: &'a Node,
    pub(super) keys: &'a [Option<String>],
    pub(super) unread: Option<&'a str>,
    pub(super) is_told: bool,
    pub(super) last: Option<LastRun>,
}

impl Question<'_> {
    pub(super) fn answer(&self, key: Option<&str>, notes: &Notes) -> Vec<Reason> {
        let mut reasons = key.map_or_else(
            || vec![self.never()],
            |key| self.since_the_last_run(key, notes),
        );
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

    fn since_the_last_run(&self, key: &str, notes: &Notes) -> Vec<Reason> {
        let spec = &self.node.spec;
        if spec.setup && (spec.creates.is_empty() || spec.inputs.is_none()) {
            let text = "a setup task without `inputs` and `creates` runs each time it is needed";
            return vec![Reason::expected(NEVER, text)];
        }
        let Some(last) = &self.last else {
            return vec![Reason::new(FIRST, "rasp knows no earlier run of it")];
        };
        let rasp = env!("CARGO_PKG_VERSION");
        if last.rasp != rasp {
            let text = format!("rasp is {rasp} now, the last run used {}", last.rasp);
            return vec![Reason::new("rasp", text)];
        }
        let Differences {
            found,
            sees_only_names,
            had_no_key,
        } = self.differences(last, notes);
        let was_limited = found
            .iter()
            .any(|found| found.part == Part::Compared && found.name == BASE);
        let finder = Finder::new(self, notes);
        let named = found.iter().take(MOST_REASONS);
        let mut reasons: Vec<Reason> = named.map(|found| finder.reason(found)).collect();
        let more = found.len().saturating_sub(MOST_REASONS);
        if more > 0 {
            reasons.push(Reason {
                count: Some(more),
                ..Reason::new(MORE, format!("{more} more inputs changed"))
            });
        }
        if sees_only_names && last.key != key && !was_limited {
            let text = if reasons.is_empty() {
                NOT_COMPARED
            } else {
                REST_NOT_COMPARED
            };
            let why = if had_no_key { NO_KEY } else { ANOTHER_KEY };
            reasons.push(Reason::new(ELSEWHERE, format!("{text}, because {why}")));
        }
        if !reasons.is_empty() {
            return reasons;
        }
        if last.key != key {
            return vec![Reason::new(
                "other",
                "an input changed that rasp cannot name",
            )];
        }
        let read = self.changed_beyond_the_inputs(key);
        if last.end == End::Kept && !read.is_empty() {
            return read;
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

    fn changed_beyond_the_inputs(&self, key: &str) -> Vec<Reason> {
        let Some(record) = self.ring.cache.load(key) else {
            return Vec::new();
        };
        let (root, dir) = (&self.ring.loaded.root, &self.node.dir);
        let changed = beyond::changed(dir, &record.beyond).take(MOST_REASONS);
        let reasons = changed.map(|name| {
            let change = if dir.join(&name).exists() {
                Change::Changed
            } else {
                Change::Gone
            };
            let path = notes::below(root, &relative_dir(root, dir), &name);
            let shown = place_of(root, &path);
            let text = format!("{shown} {}", said(change));
            let step = step_of(self.node).map(super::config::Step::description);
            Reason {
                name: Some(shown),
                change: Some(word(change)),
                place: step.map(|step| format!("`{step}` read it in the last run")),
                ..Reason::new("file", text)
            }
        });
        reasons.collect()
    }

    fn shown(&self, found: &Difference) -> String {
        if !found.part.is_of_files() || found.name.starts_with("~/") {
            return found.name.clone();
        }
        let root = &self.ring.loaded.root;
        let path = notes::below(root, &found.folder, &found.name);
        let shown = place_of(root, &path);
        match found.name.as_str() {
            "" if shown == "." => String::new(),
            name if name.is_empty() || name.ends_with('/') => shown + "/",
            _ => shown,
        }
    }

    fn may_count_now(&self, found: &[Difference], last: &LastRun) -> bool {
        let may_choose_files = |found: &Difference| {
            let mut parts = found.name.split(INSIDE);
            match found.part {
                Part::Task => CHOOSE_FILES.contains(&parts.next().unwrap_or_default()),
                Part::Settings => parts.any(|part| CHOOSE_FILES.contains(&part)),
                part => part.is_of_files() && found.name.ends_with(IGNORE_FILES[0]),
            }
        };
        found.iter().any(may_choose_files)
            || self.node.dir.ancestors().any(|folder| {
                let mut files = IGNORE_FILES.iter().map(|name| folder.join(name));
                files.any(|file| last.began_before(&file))
            })
    }

    fn made_by_a_changed_task(&self, found: &[Difference]) -> BTreeSet<String> {
        let root = &self.ring.loaded.root;
        let nodes = &self.ring.graph.nodes;
        let deps = self.node.deps.iter().filter_map(|dep| nodes.get(*dep));
        let is_changed = |dep: &&Node| {
            let mut tasks = found.iter().filter(|it| it.part == Part::Dependencies);
            tasks.any(|it| it.name == dep.id)
        };
        let made: Vec<(&Node, Reads)> = deps
            .filter(is_changed)
            .filter_map(|dep| Some((dep, Reads::new(&dep.spec.outputs, &[], false).ok()?)))
            .collect();
        let is_made = |found: &&Difference| {
            let path = notes::below(root, &found.folder, &found.name);
            made.iter().any(|(dep, outputs)| {
                let name = path.strip_prefix(&dep.dir).ok().and_then(Path::to_str);
                name.is_some_and(|name| outputs.file(name))
            })
        };
        let called = found.iter().filter(|found| found.part == Part::Called);
        called
            .filter(is_made)
            .map(|found| found.name.clone())
            .collect()
    }

    fn differences(&self, last: &LastRun, notes: &Notes) -> Differences {
        let mut compared = self.ring.loaded.store.differences(last, notes);
        let mut found = std::mem::take(&mut compared.found);
        let root = &self.ring.loaded.root;
        let may_count_now = self.may_count_now(&found, last);
        for found in &mut found {
            if !found.part.is_of_files() {
                continue;
            }
            let path = notes::below(root, &found.folder, &found.name);
            let is_there = || path.symlink_metadata().is_ok();
            let was_there = || match found.part {
                Part::Inputs | Part::Upstream | Part::Far => may_count_now,
                Part::Named => true,
                _ => last.began_after(&path),
            };
            found.change = match found.change {
                Change::LeftOut if !is_there() => Change::Gone,
                Change::Gone if !found.name.is_empty() && is_there() => Change::LeftOut,
                Change::New if was_there() => Change::Counted,
                change => change,
            };
        }
        let own = notes::inside_the_task(&self.node.task);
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
        let holds_settings = |table: &str| {
            let mut names = settings.iter();
            names.any(|name| {
                name.strip_prefix(table)
                    .is_some_and(|rest| table.contains(INSIDE) && rest.starts_with(INSIDE))
            })
        };
        let is_told_by_the_task = found.iter().any(|found| found.part == Part::Task);
        let changes_the_task = settings.iter().any(|name| is_own(name));
        let rank = |found: &Difference| match found.part {
            Part::Settings if is_own(&found.name) => 0,
            Part::Task => 0,
            Part::Inputs => 1,
            Part::Upstream | Part::Far | Part::Named | Part::Workspace => 2,
            Part::Settings => 3,
            Part::Around | Part::Project | Part::Names | Part::Called => 4,
            Part::Targets => 5,
            Part::PassedVariables | Part::Secrets => 6,
            Part::CompilerVariables | Part::Variables => 7,
            Part::Programs => 8,
            Part::Compared => 9,
            Part::Dependencies => 10,
        };
        found.sort_by_key(rank);
        let made = self.made_by_a_changed_task(&found);
        let mut seen = BTreeSet::new();
        found.retain(|found| match found.part {
            Part::Called if made.contains(&found.name) => false,
            Part::Settings if found.name.is_empty() => !is_told_by_the_task,
            Part::Settings if found.change != Change::Changed && holds_settings(&found.name) => {
                false
            }
            Part::Settings => found.name.contains(INSIDE) || !has_settings(&found.name),
            Part::Task => !changes_the_task,
            part if part.is_of_files() => {
                let shown = self.shown(found);
                !settings.contains(&shown) && seen.insert(shown)
            }
            Part::PassedVariables | Part::CompilerVariables | Part::Variables | Part::Secrets => {
                seen.insert(format!("${}", found.name))
            }
            Part::Targets => found.change == Change::Changed && seen.insert(found.name.clone()),
            Part::Compared => found.name != BASE || found.change != Change::New,
            _ => true,
        });
        Differences { found, ..compared }
    }
}

fn may_reach(pattern: &str, name: &str) -> bool {
    !name.starts_with("../") || pattern.contains("../")
}

struct Finder<'q, 'a> {
    question: &'q Question<'a>,
    notes: &'q Notes,
    patterns: Vec<(String, Reads)>,
}

impl<'q, 'a> Finder<'q, 'a> {
    fn new(question: &'q Question<'a>, notes: &'q Notes) -> Self {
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
        }
    }

    fn reason(&self, found: &Difference) -> Reason {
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
            | Part::Far
            | Part::Named
            | Part::Workspace
            | Part::Around
            | Part::Project
            | Part::Names
            | Part::Called => match name.as_str() {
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
            Part::Targets => ("file", format!("{name} was added or removed")),
            Part::Programs if name == programs::BROWSERS => {
                ("program", "the installed browsers changed".to_owned())
            }
            Part::Programs => (
                "program",
                format!("the program {name} {}", counts(found.change)),
            ),
            Part::Compared if name == BASE && is_of(Change::Gone) => {
                let text = "its last run was limited by `--affected`, this one is not";
                ("compared", text.to_owned())
            }
            Part::Compared => ("compared", format!("{name} {}", counts(found.change))),
            Part::Dependencies => (
                "task",
                match found.change {
                    Change::Changed => format!("the task {name}, which it depends on, changed"),
                    Change::New | Change::Counted => {
                        format!("it depends on the task {name} now")
                    }
                    Change::Gone | Change::LeftOut => {
                        format!("it does not depend on the task {name} any more")
                    }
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

    fn place(&self, found: &Difference) -> Option<String> {
        let spec = &self.question.node.spec;
        let name = found.name.as_str();
        if found.change == Change::Gone && matches!(found.part, Part::Named) {
            return None;
        }
        let is_left = matches!(found.change, Change::Gone | Change::LeftOut);
        Some(match found.part {
            Part::Settings | Part::Compared => return None,
            Part::Task => self.of_the_task("the settings"),
            Part::Inputs => return self.place_of_an_input(name, found.change),
            Part::Upstream if !name.is_empty() => "in a package it depends on".to_owned(),
            Part::Upstream if is_left => "it does not depend on this package any more".to_owned(),
            Part::Upstream => "it depends on this package".to_owned(),
            Part::Far if name.is_empty() && is_left => {
                "no manifest leads to it any more".to_owned()
            }
            Part::Far => self.named_in(&found.folder),
            Part::Named if is_left => "no manifest leads to it any more".to_owned(),
            Part::Named => self.named_in(name),
            Part::Workspace => "counts for every package of the workspace".to_owned(),
            Part::Around => self.step().map_or_else(
                || "chooses which programs run".to_owned(),
                |step| format!("`{step}` may read it"),
            ),
            Part::Called if is_left => return None,
            Part::Called if name.ends_with("package.json") => {
                "the command runs its `scripts`".to_owned()
            }
            Part::Called => "the command or a script of it names it".to_owned(),
            Part::Project => format!("`{}` reads it too", self.step()?),
            Part::Names => format!("`{}` looks at the name of every such file", self.step()?),
            Part::Targets => format!("`{}` checks links to it", self.step()?),
            Part::PassedVariables => self.of_the_task("`pass_env`"),
            Part::CompilerVariables if name == crate::strict::VARIABLE => {
                "it makes rasp strict".to_owned()
            }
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

    fn named_in(&self, place: &str) -> String {
        self.notes.namer_of(place).map_or_else(
            || "a manifest above its folder leads to it".to_owned(),
            |manifest| format!("{manifest} names it"),
        )
    }

    fn place_of_an_input(&self, name: &str, change: Change) -> Option<String> {
        let spec = &self.question.node.spec;
        let is_matched = |patterns: &[String]| {
            let patterns: Vec<String> = patterns
                .iter()
                .filter(|pattern| may_reach(pattern, name))
                .cloned()
                .collect();
            Reads::new(&patterns, &[], false).is_ok_and(|reads| reads.file(name))
        };
        if change == Change::LeftOut {
            return Some(match &spec.inputs {
                _ if is_matched(&spec.outputs) => self.of_the_task("`outputs`") + " hold it",
                Some(inputs) if !is_matched(inputs) => {
                    "nothing in ".to_owned() + &self.of_the_task("`inputs`") + " matches it"
                }
                _ => "an ignore file leaves it out".to_owned(),
            });
        }
        if spec.inputs.is_none() {
            return Some(match self.step() {
                Some(step) => format!("`{step}` reads every file of its folder"),
                None if spec.setup => "a setup task without `inputs` counts every file".to_owned(),
                None => self.of_the_task("`cache = true`") + " counts every file",
            });
        }
        let folder = name.strip_suffix('/');
        let patterns = self.patterns.iter();
        let mut patterns = patterns.filter(|(pattern, _)| may_reach(pattern, name));
        let pattern = patterns.find(|(_, reads)| {
            folder.map_or_else(|| reads.file(name), |folder| reads.may_be_below(folder))
        });
        match pattern {
            Some((pattern, _)) => Some(self.of_the_task(&format!("`{pattern}` in `inputs`"))),
            None if name.is_empty() => Some(self.of_the_task("`inputs`")),
            None if change == Change::Gone => None,
            None => Some(self.of_the_task("`args`")),
        }
    }

    fn place_of_a_variable(&self, name: &str) -> Option<String> {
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

    fn place_of_a_program(&self, name: &str) -> Option<String> {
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
            .map(|path| place_of(root, &path));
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

    fn file_that_names(&self, wanted: Wanted<'_>) -> Option<String> {
        let root = &self.question.ring.loaded.root;
        self.notes.contents().find_map(|(folder, content)| {
            let dir = notes::below(root, folder, "");
            let file = machine::file_that_names(&dir, content, wanted)?;
            Some(place_of(root, &dir.join(file)))
        })
    }
}
