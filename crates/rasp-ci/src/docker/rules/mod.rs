pub(super) mod catalog;
mod copying;
mod environment;
mod images;
mod labels;
mod languages;
mod options;
mod packages;
mod pipefail;
mod running;
mod structure;
mod values;

use super::ast::{Arguments, Dockerfile, Instruction, Kind, Run};
use super::config::Config;
use super::script::{self, Command};
use super::stage::Stage;

#[derive(Debug)]
pub(super) struct RunStep<'f> {
    pub(super) line: usize,
    pub(super) index: usize,
    pub(super) stage: Option<usize>,
    pub(super) triggered: bool,
    pub(super) run: &'f Run,
    pub(super) commands: script::Commands,
}

#[derive(Debug)]
pub(super) struct Sources<'f> {
    pub(super) file: &'f Dockerfile,
    pub(super) stages: &'f [Stage<'f>],
    pub(super) runs: &'f [RunStep<'f>],
    pub(super) config: &'f Config,
}

pub(super) type Reports = Vec<(&'static str, usize)>;

pub(super) fn run_steps<'f>(file: &'f Dockerfile, stages: &[Stage<'_>]) -> Vec<RunStep<'f>> {
    file.instructions
        .iter()
        .enumerate()
        .filter_map(|(index, instruction)| {
            let (run, triggered) = match &instruction.kind {
                Kind::Run(run) => (run, false),
                Kind::Onbuild(inner) => match inner.as_ref() {
                    Kind::Run(run) => (run, true),
                    _ => return None,
                },
                _ => return None,
            };
            Some(RunStep {
                line: instruction.line,
                index,
                stage: stages
                    .partition_point(|stage| stage.first < index)
                    .checked_sub(1),
                triggered,
                run,
                commands: script::commands(&run.arguments.joined()),
            })
        })
        .collect()
}

pub(super) fn check(sources: &Sources<'_>) -> Reports {
    let mut reports = Reports::new();
    images::check(sources, &mut reports);
    structure::check(sources, &mut reports);
    copying::check(sources, &mut reports);
    environment::check(sources, &mut reports);
    labels::check(sources, &mut reports);
    running::check(sources, &mut reports);
    packages::check(sources, &mut reports);
    languages::check(sources, &mut reports);
    reports
}

impl Sources<'_> {
    fn stage_of(&self, index: usize) -> Option<usize> {
        self.stages
            .partition_point(|stage| stage.first <= index)
            .checked_sub(1)
    }

    fn run_at(&self, index: usize) -> Option<&RunStep<'_>> {
        self.runs
            .binary_search_by_key(&index, |step| step.index)
            .ok()
            .and_then(|position| self.runs.get(position))
    }

    fn kept(&self, step: &RunStep<'_>) -> bool {
        step.stage
            .and_then(|stage| self.stages.get(stage))
            .map_or(self.stages.is_empty(), |stage| stage.used)
    }

    fn variables(&self, step: &RunStep<'_>) -> Vec<&str> {
        let mut known = Vec::new();
        if step.triggered {
            return known;
        }
        let before = self.file.instructions.iter().take(step.index);
        known.extend(before.filter_map(|instruction| match &instruction.kind {
            Kind::Arg(name) => Some(name.as_str()),
            _ => None,
        }));
        let mut end = step.index;
        let mut next = step.stage;
        while let Some(stage) = next.and_then(|stage| self.stages.get(stage)) {
            collect_names(
                self.file.instructions.get(stage.first..end.min(stage.end)),
                &mut known,
            );
            end = stage.end.max(end);
            next = stage.parent;
        }
        known
    }

    fn report_commands(
        &self,
        reports: &mut Reports,
        rule: &'static str,
        refuses: impl Fn(&Command) -> bool,
    ) {
        for step in self.runs {
            if step.commands.list.iter().any(&refuses) {
                reports.push((rule, step.line));
            }
        }
    }
}

fn collect_names<'f>(instructions: Option<&'f [Instruction]>, known: &mut Vec<&'f str>) {
    for instruction in instructions.unwrap_or_default() {
        if let Kind::Env(pairs) = &instruction.kind {
            known.extend(pairs.iter().map(|pair| pair.key.as_str()));
        }
    }
}

impl RunStep<'_> {
    fn mounts_cache(&self, holds: impl Fn(&str) -> bool) -> bool {
        self.run
            .flags
            .mounts
            .iter()
            .filter(|mount| matches!(mount.kind.as_str(), "cache" | "tmpfs"))
            .filter_map(|mount| mount.target.as_deref())
            .any(holds)
    }
}

impl Command {
    fn is(&self, names: &[&str]) -> bool {
        names.contains(&self.name.as_str())
    }

    fn has(&self, argument: &str) -> bool {
        self.arguments.iter().any(|word| word == argument)
    }

    fn has_any(&self, arguments: &[&str]) -> bool {
        arguments.iter().any(|argument| self.has(argument))
    }

    fn flags(&self) -> impl Iterator<Item = String> + '_ {
        let valued = short_values(&self.name);
        self.arguments
            .iter()
            .flat_map(move |word| flag_names(word, valued))
    }

    fn has_flag(&self, names: &[&str]) -> bool {
        self.flags().any(|flag| names.contains(&flag.as_str()))
    }

    fn plain(&self) -> Vec<&str> {
        self.plain_without(&[])
    }

    fn plain_without(&self, valued: &[&str]) -> Vec<&str> {
        let mut plain = Vec::new();
        let mut words = self.arguments.iter();
        while let Some(word) = words.next() {
            if word == "--" {
                plain.extend(words.by_ref().map(String::as_str));
            } else if !is_flag(word) {
                plain.push(word.as_str());
            } else if awaits_value(word, valued) {
                let _ = words.next();
            }
        }
        plain
    }
}

fn is_flag(word: &str) -> bool {
    word.starts_with('-') && word != "-" && word != "--"
}

fn awaits_value(word: &str, valued: &[&str]) -> bool {
    if word.contains('=') {
        return false;
    }
    if let Some(name) = word.strip_prefix("--") {
        return name.len() > 1 && valued.contains(&name);
    }
    let mut letters = flag_names(word, "").into_iter();
    let found = letters.any(|name| valued.contains(&name.as_str()));
    found && letters.next().is_none()
}

fn short_values(program: &str) -> &'static str {
    match program {
        "apt-get" => "Pacot",
        "dnf" | "microdnf" | "yum" => "Rcdex",
        "gem" => "BPinpsv",
        "tar" => "CFHIKLNTVXbfg",
        "useradd" => "GKPRZbcdefgkpsu",
        "wget" => "ABDIOPQRTUXaeiltow",
        "zypper" => "cprst",
        _ if program.starts_with("pip") || program.starts_with("python") => "Cbcdefirt",
        _ => "",
    }
}

fn flag_names(word: &str, valued: &str) -> Vec<String> {
    if !is_flag(word) {
        return Vec::new();
    }
    let name = word.split('=').next().unwrap_or_default();
    name.strip_prefix("--").map_or_else(
        || {
            let mut names = Vec::new();
            for letter in name.chars().skip(1) {
                names.push(String::from(letter));
                if valued.contains(letter) {
                    break;
                }
            }
            names
        },
        |long| vec![String::from(long)],
    )
}

fn unquoted(text: &str) -> &str {
    text.trim_matches(['"', '\''])
}

const fn is_text(arguments: &Arguments) -> bool {
    matches!(arguments, Arguments::Text(_))
}

fn has_extension(path: &str, extension: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, found)| found == extension)
}
