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
    let mut known: Vec<&str> = Vec::new();
    for instruction in &sources.file.instructions {
        for rule in rules(&instruction.kind, &known) {
            reports.push((rule, instruction.line));
        }
        match &instruction.kind {
            Kind::Env(pairs) => known.extend(pairs.iter().map(|pair| pair.key.as_str())),
            Kind::Arg(name) => known.push(name),
            _ => {}
        }
    }
    users(sources, reports);
}

fn rules(kind: &Kind, known: &[&str]) -> Vec<&'static str> {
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

fn uses_itself(pairs: &[Pair], known: &[&str]) -> bool {
    pairs.iter().enumerate().any(|(index, user)| {
        pairs.iter().enumerate().any(|(other, defined)| {
            other != index
                && !known.contains(&defined.key.as_str())
                && uses(&user.value, &defined.key)
        })
    })
}

fn uses(value: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let braced = format!("${{{name}}}");
    let bare = format!("${name}");
    unescaped(value, &braced).any(|_| true)
        || unescaped(value, &bare).any(|rest| {
            rest.chars()
                .next()
                .is_none_or(|next| !next.is_ascii_alphanumeric() && next != '_')
        })
}

fn unescaped<'v>(value: &'v str, wanted: &str) -> impl Iterator<Item = &'v str> {
    let width = wanted.len();
    value
        .match_indices(wanted)
        .map(|(start, _)| start)
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(move |start| {
            let before = value.get(..start)?;
            (!before.ends_with('\\')).then(|| value.get(start + width..).unwrap_or_default())
        })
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
