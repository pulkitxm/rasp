use std::collections::HashSet;

use super::super::ast::{Image, Kind};
use super::{Reports, Sources, unquoted};

const TARGET_PLATFORMS: [&str; 2] = ["$TARGETPLATFORM", "${TARGETPLATFORM}"];

pub(super) fn check(sources: &Sources<'_>, reports: &mut Reports) {
    let mut aliases = HashSet::new();
    for stage in sources.stages {
        let image = stage.image;
        for rule in image_rules(image, &aliases, &sources.config.trusted_registries) {
            reports.push((rule, stage.line));
        }
        aliases.extend(image.alias.as_deref());
    }
    let first = sources
        .stages
        .first()
        .map_or(usize::MAX, |stage| stage.first);
    for instruction in sources.file.instructions.iter().take(first) {
        if !matches!(instruction.kind, Kind::Arg(_)) {
            reports.push(("DL3061", instruction.line));
        }
    }
}

fn image_rules(image: &Image, aliases: &HashSet<&str>, trusted: &[String]) -> Vec<&'static str> {
    let mut rules = Vec::new();
    let name = unquoted(&image.name);
    let earlier = aliases.contains(image.name.as_str());
    let scratch = image.name == "scratch";
    if image.tag.is_none()
        && image.digest.is_none()
        && !scratch
        && !name.starts_with('$')
        && !names_earlier(name, aliases)
    {
        rules.push("DL3006");
    }
    if image.tag.as_deref() == Some("latest") && image.digest.is_none() {
        rules.push("DL3007");
    }
    if let Some(alias) = image.alias.as_deref() {
        if aliases.contains(alias) {
            rules.push("DL3024");
        }
        if matches!(alias, "context" | "scratch") {
            rules.push("DL3063");
        }
    }
    if let Some(platform) = image.platform.as_deref() {
        if TARGET_PLATFORMS.contains(&platform) {
            rules.push("DL3065");
        } else if !platform.contains("BUILDPLATFORM") && !platform.contains("TARGETPLATFORM") {
            rules.push("DL3029");
        }
    }
    let registry = image.registry.as_deref().unwrap_or("docker.io");
    if !trusted.is_empty()
        && !earlier
        && !scratch
        && !trusted.iter().any(|pattern| matches(pattern, registry))
    {
        rules.push("DL3026");
    }
    rules
}

fn names_earlier(name: &str, aliases: &HashSet<&str>) -> bool {
    if aliases.contains(name) {
        return true;
    }
    if !name.contains('$') {
        return false;
    }
    let pattern: String = split_variables(name)
        .iter()
        .map(|part| regex::escape(part))
        .collect::<Vec<_>>()
        .join(".*");
    regex::Regex::new(&format!("^{pattern}$"))
        .is_ok_and(|pattern| aliases.iter().any(|alias| pattern.is_match(alias)))
}

fn split_variables(name: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut characters = name.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '$' {
            if let Some(part) = parts.last_mut() {
                part.push(character);
            }
            continue;
        }
        if characters.next_if_eq(&'{').is_some() {
            let _ = characters.by_ref().find(|&next| next == '}');
        } else {
            while characters
                .next_if(|next| next.is_ascii_alphanumeric() || *next == '_')
                .is_some()
            {}
        }
        parts.push(String::new());
    }
    parts
}

fn matches(pattern: &str, registry: &str) -> bool {
    if pattern == "*" || pattern == registry {
        return true;
    }
    pattern
        .strip_prefix('*')
        .is_some_and(|suffix| registry.ends_with(suffix))
        || pattern
            .strip_suffix('*')
            .is_some_and(|prefix| registry.starts_with(prefix))
}
