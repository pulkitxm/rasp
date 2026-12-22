use super::ast::{Arguments, Dockerfile, Instruction, Kind, Run};
use super::pragma::{self, Pragma};
use super::rules::Sources;
use crate::shell::{Dialect, Script};

const DEFAULT_SHELL: &str = "/bin/sh -c";
const PROXIES: [&str; 8] = [
    "HTTP_PROXY",
    "http_proxy",
    "HTTPS_PROXY",
    "https_proxy",
    "FTP_PROXY",
    "ftp_proxy",
    "NO_PROXY",
    "no_proxy",
];
const EXCLUDED: [u32; 4] = [1090, 1091, 2096, 2187];
const FOREIGN: [&str; 3] = ["pwsh", "powershell", "cmd"];
const KNOWN_SHEBANGS: [&str; 6] = [
    "/bin/sh",
    "/bin/bash",
    "/bin/ksh",
    "/usr/bin/env sh",
    "/usr/bin/env bash",
    "/usr/bin/env ksh",
];

#[derive(Debug, Clone)]
struct State {
    shell: String,
    variables: Vec<String>,
}

impl State {
    fn new(shell: &str) -> Self {
        Self {
            shell: String::from(shell),
            variables: PROXIES.into_iter().map(String::from).collect(),
        }
    }

    fn learn(&mut self, kind: &Kind) {
        match kind {
            Kind::Env(pairs) => self
                .variables
                .extend(pairs.iter().map(|pair| pair.key.clone())),
            Kind::Arg(name) => self.variables.push(name.clone()),
            Kind::Shell(arguments) => self.shell = arguments.joined(),
            _ => {}
        }
    }

    fn script(&self, run: &Run) -> Option<Script> {
        let Arguments::Text(text) = &run.arguments else {
            return None;
        };
        let shell = if run.heredoc && text.starts_with('\n') {
            heredoc_shell(text.trim_start_matches('\n'), &self.shell)?
        } else {
            self.shell.clone()
        };
        if FOREIGN.iter().any(|name| shell.contains(name)) {
            return None;
        }
        let mut names = self.variables.clone();
        names.sort_unstable();
        names.dedup();
        let mut full = format!(
            "#!{}\n",
            shell
                .split([' ', '\t', '\n'])
                .find(|word| !word.is_empty())
                .unwrap_or_default()
        );
        for name in names {
            full.extend(["export ", &name, "=1\n"]);
        }
        full.push_str(text);
        Some(Script {
            text: full,
            dialect: dialect(&shell),
            excluded: EXCLUDED.to_vec(),
        })
    }
}

fn heredoc_shell(body: &str, current: &str) -> Option<String> {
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

fn dialect(shell: &str) -> Dialect {
    let program = shell.split_whitespace().next().unwrap_or_default();
    match program.rsplit('/').next().unwrap_or_default() {
        "bash" => Dialect::Bash,
        "dash" | "ash" => Dialect::Dash,
        "ksh" => Dialect::Ksh,
        _ => Dialect::Sh,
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

pub(super) fn scripts(sources: &Sources<'_>) -> Vec<(usize, Script)> {
    let mut found = Vec::new();
    let mut base = State::new(DEFAULT_SHELL);
    let mut current = base.clone();
    let mut finals: Vec<State> = Vec::new();
    let mut started = false;
    for event in events(sources.file) {
        match event {
            Event::Shell(shell) => {
                current.shell.clone_from(&shell);
                if !started {
                    base.shell = shell;
                }
            }
            Event::Instruction(index, instruction) => {
                started = true;
                if let Kind::From(_) = instruction.kind {
                    if sources.stage_index(index).is_some_and(|stage| stage > 0) {
                        finals.push(current);
                    }
                    current = sources
                        .parent_of(index)
                        .and_then(|parent| finals.get(parent).cloned())
                        .unwrap_or_else(|| base.clone());
                    continue;
                }
                let script = match &instruction.kind {
                    Kind::Run(run) => current.script(run),
                    Kind::Onbuild(inner) => match inner.as_ref() {
                        Kind::Run(run) => State::new(DEFAULT_SHELL).script(run),
                        _ => None,
                    },
                    kind => {
                        current.learn(kind);
                        None
                    }
                };
                found.extend(script.map(|script| (instruction.line, script)));
            }
        }
    }
    found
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
