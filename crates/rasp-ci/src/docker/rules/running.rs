use super::super::ast::Kind;
use super::super::script::{COMPUTED, Command};
use super::pipefail::{ShellOptions, guards_itself, shell_options};
use super::{Reports, RunStep, Sources, short_values};

const POINTLESS: [&str; 9] = [
    "free", "kill", "mount", "ps", "service", "shutdown", "ssh", "top", "vim",
];

pub(super) fn check(sources: &Sources<'_>, reports: &mut Reports) {
    sources.report_commands(reports, "DL3001", |command| command.is(&POINTLESS));
    let enters = |step: &&RunStep<'_>| step.commands.list.iter().any(|command| command.is(&["cd"]));
    let entering = sources.runs.iter().filter(|step| !step.triggered);
    reports.extend(entering.filter(enters).map(|step| ("DL3003", step.line)));
    sources.report_commands(reports, "DL3004", |command| command.is(&["sudo"]));
    sources.report_commands(reports, "DL3027", |command| command.is(&["apt"]));
    sources.report_commands(reports, "DL3046", high_user_id);
    sources.report_commands(reports, "DL3047", noisy_wget);
    sources.report_commands(reports, "DL4005", |command| {
        command.is(&["ln"]) && command.has("/bin/sh")
    });
    both_downloaders(sources, reports);
    pipes(sources, reports);
}

fn high_user_id(command: &Command) -> bool {
    if !command.is(&["useradd"]) || command.has_flag(&["l", "no-log-init"]) {
        return false;
    }
    let ids = command.arguments.windows(2).filter_map(|words| {
        let [word, id] = words else {
            return None;
        };
        let letters = word.strip_prefix('-').filter(|_| !word.starts_with("--"))?;
        let valued = short_values(&command.name);
        (letters.find(|letter| valued.contains(letter)) == letters.rfind('u')
            && letters.ends_with('u'))
        .then_some(id)
    });
    ids.take(1)
        .any(|id| id.contains(COMPUTED) || id.chars().count() > 5)
}

fn noisy_wget(command: &Command) -> bool {
    const QUIET: [&str; 8] = [
        "a",
        "append-output",
        "no-verbose",
        "o",
        "output-file",
        "progress",
        "q",
        "quiet",
    ];
    command.is(&["wget"]) && !command.has_flag(&QUIET) && !command.has("-nv")
}

fn both_downloaders(sources: &Sources<'_>, reports: &mut Reports) {
    let mut stage = None;
    let mut curl = false;
    let mut wget = false;
    for step in sources.runs.iter().filter(|step| !step.triggered) {
        if step.stage != stage {
            stage = step.stage;
            curl = false;
            wget = false;
        }
        let uses = |name: &str| step.commands.list.iter().any(|command| command.is(&[name]));
        let (uses_curl, uses_wget) = (uses("curl"), uses("wget"));
        curl |= uses_curl;
        wget |= uses_wget;
        if curl && wget && (uses_curl || uses_wget) {
            reports.push(("DL4001", step.line));
        }
    }
}

fn pipes(sources: &Sources<'_>, reports: &mut Reports) {
    let mut finals: Vec<ShellOptions> = Vec::new();
    let mut options = ShellOptions::default();
    for (index, instruction) in sources.file.instructions.iter().enumerate() {
        match &instruction.kind {
            Kind::From(_) => {
                options = sources
                    .stage_of(index)
                    .and_then(|stage| sources.stages.get(stage))
                    .and_then(|stage| stage.parent)
                    .and_then(|parent| finals.get(parent).copied())
                    .unwrap_or_default();
                finals.push(options);
            }
            Kind::Shell(arguments) => {
                options = shell_options(arguments);
                if let Some(last) = finals.last_mut() {
                    *last = options;
                }
            }
            Kind::Run(_)
                if !options.pipefail
                    && !options.foreign
                    && sources.run_at(index).is_some_and(|step| {
                        step.commands.piped && !guards_itself(&step.run.arguments.joined())
                    }) =>
            {
                reports.push(("DL4006", instruction.line));
            }
            _ => {}
        }
    }
}
