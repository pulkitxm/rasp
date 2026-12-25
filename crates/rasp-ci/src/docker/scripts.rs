use std::collections::HashSet;

use super::ast::{Arguments, Dockerfile, Instruction, Kind, Run};
use super::pragma::{self, Pragma};
use super::rules::Sources;
use crate::shell::Script;

const MAX_SCRIPT_BYTES: usize = 8 << 20;
const MAX_LISTED: usize = 500;
const EXPORT: &str = "export ";
const VALUE: &str = "=1\n";
const DEFAULT_SHELL: &str = "/bin/sh -c";
const PROXIES: [&str; 10] = [
    "ALL_PROXY",
    "FTP_PROXY",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "all_proxy",
    "ftp_proxy",
    "http_proxy",
    "https_proxy",
    "no_proxy",
];
const EXCLUDED: &[u32] = &[1090, 1091, 2187];
const FOREIGN: [&str; 3] = ["cmd", "powershell", "pwsh"];
const SHELLS: [&str; 5] = ["ash", "bash", "dash", "ksh", "sh"];
const KNOWN_SHEBANGS: [&str; 6] = [
    "/bin/bash",
    "/bin/ksh",
    "/bin/sh",
    "/usr/bin/env bash",
    "/usr/bin/env ksh",
    "/usr/bin/env sh",
];

#[derive(Debug, Default)]
struct State<'f> {
    shell: String,
    parent: Option<usize>,
    variables: HashSet<&'f str>,
    unusual: HashSet<&'f str>,
}

const fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn words(text: &str) -> HashSet<&str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .collect()
}

fn calculates(text: &str) -> bool {
    text.contains('[') || text.contains("((") || text.contains("let")
}

fn used(text: &str) -> impl Iterator<Item = &str> {
    text.split('$').skip(1).filter_map(|rest| {
        let rest = rest.trim_start_matches(['{', '!', '#']);
        rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .next()
            .filter(|name| name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'))
    })
}

struct Room(usize);

enum Read {
    Nothing,
    Known(Script),
    Skipped,
}

impl<'f> State<'f> {
    fn new(shell: &str) -> Self {
        Self {
            shell: String::from(shell),
            ..Self::default()
        }
    }

    fn define(&mut self, name: &'f str) {
        if name.bytes().all(is_name_byte) {
            let _ = self.variables.insert(name);
        } else {
            let _ = self.unusual.insert(name);
        }
    }

    fn learn(&mut self, kind: &'f Kind) {
        match kind {
            Kind::Env(pairs) => pairs.iter().for_each(|pair| self.define(&pair.key)),
            Kind::Arg(name) => self.define(name),
            Kind::Shell(arguments) => self.shell = arguments.joined(),
            _ => {}
        }
    }

    fn exported<'s>(&'s self, text: &'s str, finals: &'s [Self]) -> (Vec<&'s str>, usize) {
        let lineage = || std::iter::successors(Some(self), |state| finals.get(state.parent?));
        let mentioned = words(text);
        let mut names = PROXIES.to_vec();
        let mut lookups = 0;
        for state in lineage() {
            lookups += 1 + mentioned.len() + state.unusual.len();
            names.extend(
                mentioned
                    .iter()
                    .filter_map(|word| state.variables.get(word)),
            );
            names.extend(&state.unusual);
        }
        let known: HashSet<&str> = names.iter().copied().collect();
        if calculates(text) || !used(text).all(|name| known.contains(name)) {
            let mut left = MAX_LISTED;
            for state in lineage() {
                let Some(rest) = left.checked_sub(state.variables.len()) else {
                    break;
                };
                left = rest;
                lookups += state.variables.len();
                names.extend(&state.variables);
            }
        }
        names.sort_unstable();
        names.dedup();
        (names, lookups)
    }

    fn script(&self, run: &Run, finals: &[Self], room: &mut Room) -> Read {
        let Arguments::Text(text) = &run.arguments else {
            return Read::Nothing;
        };
        let shell = if run.heredoc {
            heredoc_shell(text, &self.shell)
        } else {
            Some(self.shell.clone())
        };
        let Some(shell) = shell.filter(|shell| !FOREIGN.iter().any(|name| shell.contains(name)))
        else {
            return Read::Nothing;
        };
        if room.0 == 0 {
            return Read::Skipped;
        }
        let joined = text.replace("\\\n", "");
        let (names, lookups) = self.exported(&joined, finals);
        let shell = shell.split_ascii_whitespace().next().unwrap_or_default();
        let exports = names
            .iter()
            .map(|name| EXPORT.len() + name.len() + VALUE.len());
        let size = "#!\n".len() + shell.len() + exports.sum::<usize>() + text.len();
        room.0 = room.0.saturating_sub(size + lookups);
        if room.0 == 0 {
            return Read::Skipped;
        }
        let mut full = String::with_capacity(size);
        full.extend(["#!", shell, "\n"]);
        for name in names {
            full.extend([EXPORT, name, VALUE]);
        }
        full.push_str(text);
        Read::Known(Script {
            text: full.into(),
            dialect: None,
            excluded: EXCLUDED,
        })
    }
}

fn named_shell(line: &str) -> Option<&str> {
    let name = line.trim().rsplit('/').next()?;
    SHELLS.contains(&name).then_some(name)
}

fn heredoc_shell(text: &str, current: &str) -> Option<String> {
    let first = text.trim().split_once('\n').map(|(line, _)| line);
    if let Some(name) = first.and_then(named_shell) {
        return Some(format!("/bin/{name}"));
    }
    let body = text.trim_start_matches('\n');
    if body.len() == text.len() {
        return Some(String::from(current));
    }
    let Some(shebang) = body.lines().next().and_then(|line| line.strip_prefix("#!")) else {
        return Some(String::from(current));
    };
    if !KNOWN_SHEBANGS
        .iter()
        .any(|known| shebang.starts_with(known))
    {
        return None;
    }
    let shebang = shebang.trim_end();
    if matches!(shebang, "/bin/bash" | "/bin/ksh") {
        Some(String::from(shebang))
    } else {
        Some(String::from("/bin/sh"))
    }
}

enum Event<'f> {
    Shell(String),
    Instruction(usize, &'f Instruction),
}

fn events(file: &Dockerfile) -> Vec<Event<'_>> {
    let mut events: Vec<(usize, Event<'_>)> = file
        .comments
        .iter()
        .filter_map(|comment| match pragma::parse(&comment.text)? {
            Pragma::Shell(shell) => Some((comment.line, Event::Shell(shell))),
            _ => None,
        })
        .collect();
    events.extend(
        file.instructions
            .iter()
            .enumerate()
            .map(|(index, instruction)| (instruction.line, Event::Instruction(index, instruction))),
    );
    events.sort_by_key(|(line, _)| *line);
    events.into_iter().map(|(_, event)| event).collect()
}

pub(super) fn scripts(sources: &Sources<'_>) -> (Vec<(usize, Script)>, Vec<usize>) {
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    let mut room = Room(MAX_SCRIPT_BYTES);
    let mut base = String::from(DEFAULT_SHELL);
    let mut current = State::new(DEFAULT_SHELL);
    let mut finals: Vec<State<'_>> = Vec::new();
    let mut started = false;
    for event in events(sources.file) {
        match event {
            Event::Shell(shell) => {
                current.shell.clone_from(&shell);
                if !started {
                    base = shell;
                }
            }
            Event::Instruction(index, instruction) => {
                started = true;
                if let Kind::From(_) = instruction.kind {
                    if sources.stage_index(index).is_some_and(|stage| stage > 0) {
                        finals.push(current);
                    }
                    let parent = sources
                        .parent_of(index)
                        .filter(|parent| *parent < finals.len());
                    let shell = parent.and_then(|parent| finals.get(parent));
                    current = State {
                        shell: shell.map_or_else(|| base.clone(), |state| state.shell.clone()),
                        parent,
                        ..State::default()
                    };
                    continue;
                }
                let read = match &instruction.kind {
                    Kind::Run(run) => current.script(run, &finals, &mut room),
                    Kind::Onbuild(inner) => match inner.as_ref() {
                        Kind::Run(run) => State::new(DEFAULT_SHELL).script(run, &[], &mut room),
                        _ => Read::Nothing,
                    },
                    kind => {
                        current.learn(kind);
                        Read::Nothing
                    }
                };
                match read {
                    Read::Nothing => {}
                    Read::Known(script) => found.push((instruction.line, script)),
                    Read::Skipped => skipped.push(instruction.line),
                }
            }
        }
    }
    (found, skipped)
}

impl Sources<'_> {
    fn stage_index(&self, index: usize) -> Option<usize> {
        self.stages
            .partition_point(|stage| stage.first <= index)
            .checked_sub(1)
    }

    fn parent_of(&self, index: usize) -> Option<usize> {
        self.stage_index(index)
            .and_then(|stage| self.stages.get(stage))
            .and_then(|stage| stage.parent)
    }
}
