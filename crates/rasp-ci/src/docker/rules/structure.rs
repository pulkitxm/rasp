use super::super::ast::{Arguments, Instruction, Kind};
use super::{Reports, Sources, is_text};

pub(super) fn check(sources: &Sources<'_>, reports: &mut Reports) {
    repeated(sources, reports);
    adjacent_runs(sources, reports);
    healthchecks(sources, reports);
    for instruction in &sources.file.instructions {
        for rule in single(&instruction.kind) {
            reports.push((rule, instruction.line));
        }
    }
}

fn single(kind: &Kind) -> Vec<&'static str> {
    let mut rules = Vec::new();
    match kind {
        Kind::Maintainer => rules.push("DL4000"),
        Kind::Cmd(arguments) | Kind::Entrypoint(arguments) | Kind::Healthcheck(Some(arguments))
            if is_text(arguments) =>
        {
            rules.push("DL3025");
        }
        Kind::Onbuild(inner)
            if matches!(**inner, Kind::Onbuild(_) | Kind::From(_) | Kind::Maintainer) =>
        {
            rules.push("DL3043");
        }
        Kind::Expose(ports) => {
            let refused = ports
                .iter()
                .flat_map(|range| [range.first, range.last])
                .flatten()
                .any(|port| port > 65_535);
            if refused {
                rules.push("DL3011");
            }
        }
        _ => {}
    }
    rules
}

fn repeated(sources: &Sources<'_>, reports: &mut Reports) {
    type Wanted = fn(&Kind) -> bool;
    let rules: [(&str, Wanted); 3] = [
        ("DL3012", |kind| matches!(kind, Kind::Healthcheck(_))),
        ("DL4003", |kind| matches!(kind, Kind::Cmd(_))),
        ("DL4004", |kind| matches!(kind, Kind::Entrypoint(_))),
    ];
    for (rule, wanted) in rules {
        let mut seen = false;
        for instruction in &sources.file.instructions {
            if matches!(instruction.kind, Kind::From(_)) {
                seen = false;
            } else if wanted(&instruction.kind) {
                if seen {
                    reports.push((rule, instruction.line));
                }
                seen = true;
            }
        }
    }
}

fn adjacent_runs(sources: &Sources<'_>, reports: &mut Reports) {
    for step in sources.runs.iter().filter(|step| !step.triggered) {
        let before = step
            .index
            .checked_sub(1)
            .and_then(|before| sources.run_at(before));
        let Some(previous) = before.filter(|before| !before.triggered) else {
            continue;
        };
        if previous.run.flags == step.run.flags
            && previous.commands.list.len() <= 1
            && step.commands.list.len() <= 1
        {
            reports.push(("DL3059", step.line));
        }
    }
}

fn healthchecks(sources: &Sources<'_>, reports: &mut Reports) {
    if sources.config.severity_override("DL3057").is_none() {
        return;
    }
    let own: Vec<bool> = sources
        .stages
        .iter()
        .map(|stage| {
            instructions(sources, stage.first, stage.end)
                .iter()
                .any(|instruction| matches!(instruction.kind, Kind::Healthcheck(_)))
        })
        .collect();
    let covered = covered(sources, &own);
    for (stage, covered) in sources.stages.iter().zip(covered) {
        if !covered {
            reports.push(("DL3057", stage.line));
        }
    }
}

pub(super) fn instructions<'f>(
    sources: &Sources<'f>,
    first: usize,
    end: usize,
) -> &'f [Instruction] {
    sources
        .file
        .instructions
        .get(first..end)
        .unwrap_or_default()
}

pub(super) fn covered(sources: &Sources<'_>, own: &[bool]) -> Vec<bool> {
    let mut covered = own.to_vec();
    for (index, stage) in sources.stages.iter().enumerate() {
        let inherited = stage
            .parent
            .and_then(|parent| covered.get(parent).copied())
            .unwrap_or(false);
        if inherited && let Some(slot) = covered.get_mut(index) {
            *slot = true;
        }
    }
    for (index, stage) in sources.stages.iter().enumerate().rev() {
        let holds = covered.get(index).copied().unwrap_or(false);
        if holds && let Some(slot) = stage.parent.and_then(|parent| covered.get_mut(parent)) {
            *slot = true;
        }
    }
    covered
}

#[derive(Debug, Clone, Default)]
pub(super) struct ShellOptions {
    pub(super) pipefail: bool,
    pub(super) foreign: bool,
}

pub(super) fn shell_options(arguments: &Arguments) -> ShellOptions {
    let text = arguments.joined();
    let words: Vec<&str> = text.split_whitespace().collect();
    let first = words.first().copied().unwrap_or_default();
    let known = first
        .rsplit_once('/')
        .map_or(Some(first), |(folder, name)| {
            matches!(folder, "/bin" | "/usr/bin" | "/usr/local/bin").then_some(name)
        })
        .is_some_and(|name| matches!(name, "bash" | "ash" | "zsh"));
    let pipefail = words
        .iter()
        .zip(words.iter().skip(1))
        .any(|(flag, option)| {
            flag.starts_with('-') && flag.ends_with('o') && *option == "pipefail"
        });
    ShellOptions {
        pipefail: known && pipefail,
        foreign: ["pwsh", "powershell", "cmd"]
            .iter()
            .any(|name| text.starts_with(name)),
    }
}
