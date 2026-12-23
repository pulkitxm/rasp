use std::collections::{BTreeSet, HashMap, HashSet};

use super::super::ast::{Instruction, Kind, Pair};
use super::{Reports, Sources, unquoted, values};

const SECRET_WORDS: [&str; 6] = [
    "PASSWORD",
    "SECRET",
    "TOKEN",
    "API_KEY",
    "PRIVATE_KEY",
    "PRIVATEKEY",
];

pub(super) fn check(sources: &Sources<'_>, reports: &mut Reports) {
    let mut known: HashSet<&str> = HashSet::new();
    for instruction in &sources.file.instructions {
        for rule in rules(&instruction.kind, &known) {
            reports.push((rule, instruction.line));
        }
        match &instruction.kind {
            Kind::Env(pairs) => known.extend(pairs.iter().map(|pair| pair.key.as_str())),
            Kind::Arg(name) => _ = known.insert(name),
            _ => {}
        }
    }
    users(sources, reports);
}

fn rules(kind: &Kind, known: &HashSet<&str>) -> Vec<&'static str> {
    let mut rules = Vec::new();
    match kind {
        Kind::Workdir(path) if !values::is_absolute(unquoted(path)) => rules.push("DL3000"),
        Kind::Env(pairs) => {
            if pairs.iter().any(|pair| is_secret(&pair.key)) {
                rules.push("DL3064");
            }
            if uses_itself(pairs, known) {
                rules.push("DL3044");
            }
        }
        Kind::Arg(name) if is_secret(name) => rules.push("DL3064"),
        Kind::Onbuild(inner) => match inner.as_ref() {
            Kind::Env(pairs) if pairs.iter().any(|pair| is_secret(&pair.key)) => {
                rules.push("DL3064");
            }
            Kind::Arg(name) if is_secret(name) => rules.push("DL3064"),
            _ => {}
        },
        _ => {}
    }
    rules
}

fn is_secret(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    if name.ends_with("_FILE") {
        return false;
    }
    name == "AWS_ACCESS_KEY_ID"
        || name.contains("USERNAME")
        || SECRET_WORDS.iter().any(|word| name.contains(word))
}

fn uses_itself(pairs: &[Pair], known: &HashSet<&str>) -> bool {
    let mut defined: HashMap<&str, (usize, usize)> = HashMap::new();
    for (index, pair) in pairs.iter().enumerate() {
        if !known.contains(pair.key.as_str()) {
            let (count, last) = defined.entry(&pair.key).or_default();
            *count += 1;
            *last = index;
        }
    }
    let lengths: BTreeSet<(u8, usize)> = defined
        .keys()
        .filter_map(|name| Some((*name.as_bytes().first()?, name.len())))
        .collect();
    let fitting = |rest: &str| {
        let first = rest.bytes().next().unwrap_or_default();
        lengths
            .range((first, 1)..=(first, usize::MAX))
            .map(|&(_, length)| length)
            .chain(defined.contains_key("").then_some(0))
    };
    pairs.iter().enumerate().any(|(user, pair)| {
        let is_other = |name: &str| {
            defined
                .get(name)
                .is_some_and(|&(count, last)| count > 1 || last != user)
        };
        references(&pair.value).any(|rest| {
            let inside = rest.strip_prefix('{').unwrap_or_default();
            fitting(rest).any(|length| bare(rest, length).is_some_and(is_other))
                || fitting(inside).any(|length| closed(inside, length).is_some_and(is_other))
        })
    })
}

fn references(value: &str) -> impl Iterator<Item = &str> {
    value.match_indices('$').filter_map(|(start, _)| {
        let (before, rest) = value.split_at_checked(start)?;
        rest.strip_prefix('$').filter(|_| !before.ends_with('\\'))
    })
}

fn bare(rest: &str, length: usize) -> Option<&str> {
    let (name, after) = rest.split_at_checked(length)?;
    let continues = after.starts_with(|next: char| next.is_ascii_alphanumeric() || next == '_');
    (!continues).then_some(name)
}

fn closed(rest: &str, length: usize) -> Option<&str> {
    let (name, after) = rest.split_at_checked(length)?;
    after.starts_with('}').then_some(name)
}

fn users(sources: &Sources<'_>, reports: &mut Reports) {
    let mut spans: Vec<(usize, usize)> = sources
        .stages
        .iter()
        .map(|stage| (stage.first, stage.end))
        .collect();
    if spans.is_empty() {
        spans.push((0, sources.file.instructions.len()));
    }
    for (index, &(first, end)) in spans.iter().enumerate() {
        let inside = super::structure::instructions(sources, first, end);
        let last = inside
            .iter()
            .enumerate()
            .rev()
            .find_map(|(offset, instruction)| match &instruction.kind {
                Kind::User(user) => Some((offset, instruction.line, user)),
                _ => None,
            });
        let Some((offset, line, user)) = last else {
            continue;
        };
        let values = stage_values(inside.get(..offset).unwrap_or_default());
        let resolved = resolved(unquoted(user), &values);
        let name = resolved.split(':').next().unwrap_or_default();
        if !sources.stages.is_empty() && matches!(unquoted(name), "root" | "0") {
            reports.push(("DL3002", line));
        }
        let before = sources
            .file
            .instructions
            .get(..first + offset)
            .unwrap_or_default();
        if index + 1 == spans.len() && !is_numeric_user(user) && !names_known(user, before) {
            reports.push(("DL3066", line));
        }
    }
}

fn is_numeric_user(user: &str) -> bool {
    let name = user.split(':').next().unwrap_or_default();
    name.chars().all(|character| character.is_ascii_digit())
}

fn names_known(user: &str, before: &[Instruction]) -> bool {
    let refers =
        |name: &str| user.contains(&format!("${name}")) || user.contains(&format!("${{{name}}}"));
    before.iter().any(|instruction| match &instruction.kind {
        Kind::Env(pairs) => pairs.iter().any(|pair| refers(&pair.key)),
        Kind::Arg(name) => refers(name),
        _ => false,
    })
}

fn stage_values(inside: &[Instruction]) -> Vec<(&str, String)> {
    let mut values: Vec<(&str, String)> = Vec::new();
    for instruction in inside {
        if let Kind::Env(pairs) = &instruction.kind {
            for pair in pairs {
                let value = resolved(&pair.value, &values);
                values.push((&pair.key, value));
            }
        }
    }
    values
}

fn resolved(text: &str, values: &[(&str, String)]) -> String {
    let Some(start) = text.find('$') else {
        return String::from(text);
    };
    let (before, reference) = text.split_at(start);
    let name = reference.trim_start_matches('$');
    let braced = name
        .strip_prefix('{')
        .and_then(|name| name.strip_suffix('}'));
    let (name, rest) = braced.map_or_else(
        || {
            let end = name.find([':', '/', '$', '{']).unwrap_or(name.len());
            name.split_at(end)
        },
        |name| (name, ""),
    );
    values
        .iter()
        .rev()
        .find(|(known, _)| *known == name)
        .map_or_else(
            || String::from(text),
            |(_, value)| format!("{before}{value}{rest}"),
        )
}
