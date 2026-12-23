use super::super::ast::{Kind, Transfer};
use super::super::script::Command;
use super::{Reports, Sources, unquoted, values};

const UNPACKED: [&str; 9] = [
    ".bz2", ".gz", ".tar", ".tb2", ".tbz", ".tbz2", ".tgz", ".txz", ".xz",
];
const ADDED: [&str; 17] = [
    ".Z", ".bz2", ".gz", ".lz", ".lzma", ".tZ", ".tar", ".tb2", ".tbz", ".tbz2", ".tgz", ".tlz",
    ".tpz", ".txz", ".tzst", ".xz", ".zst",
];

pub(super) fn check(sources: &Sources<'_>, reports: &mut Reports) {
    let mut folders: Vec<bool> = Vec::new();
    let mut current = false;
    for (index, instruction) in sources.file.instructions.iter().enumerate() {
        match &instruction.kind {
            Kind::From(_) => {
                current = sources
                    .stage_of(index)
                    .and_then(|stage| sources.stages.get(stage))
                    .and_then(|stage| stage.namesake)
                    .and_then(|parent| folders.get(parent).copied())
                    .unwrap_or(false);
                folders.push(current);
            }
            Kind::Workdir(_) => {
                current = true;
                if let Some(slot) = folders.last_mut() {
                    *slot = true;
                }
            }
            Kind::Copy(copy) => {
                for rule in copy_rules(copy, current) {
                    reports.push((rule, instruction.line));
                }
                if let Some(rule) = copy
                    .from
                    .as_deref()
                    .and_then(|from| from_rule(sources, index, from))
                {
                    reports.push((rule, instruction.line));
                }
                if copy.from.is_none() && extracted_later(sources, index, copy) {
                    reports.push(("DL3010", instruction.line));
                }
            }
            Kind::Add(add) if !add.sources.iter().all(|source| fits_add(unquoted(source))) => {
                reports.push(("DL3020", instruction.line));
            }
            _ => {}
        }
    }
}

fn fits_add(source: &str) -> bool {
    source.starts_with("http://") || source.starts_with("https://") || ends_with(source, &ADDED)
}

fn copy_rules(copy: &Transfer, workdir: bool) -> Vec<&'static str> {
    let mut rules = Vec::new();
    let target = unquoted(&copy.target);
    if copy.sources.len() > 1 && !target.ends_with('/') {
        rules.push("DL3021");
    }
    if !workdir && !values::is_absolute(target) {
        rules.push("DL3045");
    }
    if copy.from.is_some()
        && target == "/"
        && copy.sources.iter().any(|source| unquoted(source) == "/")
    {
        rules.push("DL3067");
    }
    rules
}

fn from_rule(sources: &Sources<'_>, index: usize, from: &str) -> Option<&'static str> {
    let stage = sources.stage_of(index);
    let own = stage
        .and_then(|stage| sources.stages.get(stage))
        .and_then(|stage| stage.image.alias.as_deref());
    if own == Some(from) {
        return Some("DL3023");
    }
    if from.contains([':', '@', '$']) {
        return None;
    }
    let earlier = stage.unwrap_or(0);
    let declared = stage.map_or(0, |stage| stage + 1);
    let named = sources
        .stages
        .iter()
        .take(earlier)
        .any(|stage| stage.image.alias.as_deref() == Some(from));
    let digits = from
        .split(|character: char| !character.is_ascii_digit())
        .next()
        .unwrap_or_default();
    let numbered = digits
        .parse::<usize>()
        .is_ok_and(|number| number < declared);
    (!named && !numbered).then_some("DL3022")
}

fn extracted_later(sources: &Sources<'_>, index: usize, copy: &Transfer) -> bool {
    let target = unquoted(&copy.target);
    let names: Vec<&str> = if is_archive(target) {
        vec![base_name(target)]
    } else {
        copy.sources
            .iter()
            .map(|source| unquoted(source))
            .filter(|source| is_archive(source))
            .map(base_name)
            .collect()
    };
    if names.is_empty()
        || !copy
            .sources
            .iter()
            .any(|source| is_archive(unquoted(source)))
    {
        return false;
    }
    let stage = sources.stage_of(index);
    if stage.map_or(0, |stage| stage + 1) != sources.stages.len() {
        return false;
    }
    sources
        .runs
        .iter()
        .filter(|step| step.index > index && step.stage == stage)
        .flat_map(|step| &step.commands.list)
        .filter(|command| extracts(command))
        .any(|command| {
            command
                .arguments
                .iter()
                .any(|word| names.contains(&base_name(word)))
        })
}

fn is_archive(path: &str) -> bool {
    ends_with(path, &UNPACKED)
}

fn ends_with(path: &str, extensions: &[&str]) -> bool {
    extensions.iter().any(|extension| path.ends_with(extension))
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn extracts(command: &Command) -> bool {
    command.is(&[
        "bunzip2",
        "gunzip",
        "uncompress",
        "unlzma",
        "unxz",
        "unzip",
        "zcat",
    ]) || command.is(&["tar"]) && command.has_flag(&["x", "extract", "get"])
}
