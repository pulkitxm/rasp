use super::super::ast::{Kind, Pair};
use super::super::config::LabelType;
use super::structure::{covered, instructions};
use super::{Reports, Sources, values};

pub(super) fn check(sources: &Sources<'_>, reports: &mut Reports) {
    let schema = &sources.config.label_schema;
    for instruction in &sources.file.instructions {
        let Kind::Label(pairs) = &instruction.kind else {
            continue;
        };
        if !pairs.iter().all(|pair| values::is_label_key(&pair.key)) {
            reports.push(("DL3048", instruction.line));
        }
        if sources.config.strict_labels
            && pairs
                .iter()
                .any(|pair| schema.iter().all(|(name, _)| *name != pair.key))
        {
            reports.push(("DL3050", instruction.line));
        }
        for (name, kind) in schema {
            let held: Vec<&Pair> = pairs.iter().filter(|pair| pair.key == *name).collect();
            if held.iter().any(|pair| pair.value.is_empty()) {
                reports.push(("DL3051", instruction.line));
            }
            if let Some(rule) = type_rule(*kind, &held) {
                reports.push((rule, instruction.line));
            }
        }
    }
    missing(sources, reports);
}

fn type_rule(kind: LabelType, held: &[&Pair]) -> Option<&'static str> {
    let (rule, valid): (&str, fn(&str) -> bool) = match kind {
        LabelType::Text => return None,
        LabelType::Url => ("DL3052", values::is_url),
        LabelType::Rfc3339 => ("DL3053", values::is_rfc3339),
        LabelType::Spdx => ("DL3054", values::is_license),
        LabelType::Hash => ("DL3055", values::is_hash),
        LabelType::Semver => ("DL3056", values::is_semver),
        LabelType::Email => ("DL3058", values::is_email),
    };
    held.iter().any(|pair| !valid(&pair.value)).then_some(rule)
}

fn missing(sources: &Sources<'_>, reports: &mut Reports) {
    for (name, _) in &sources.config.label_schema {
        let own: Vec<bool> = sources
            .stages
            .iter()
            .map(|stage| {
                instructions(sources, stage.first, stage.end)
                    .iter()
                    .any(|instruction| matches!(&instruction.kind, Kind::Label(pairs) if pairs.iter().any(|pair| pair.key == *name)))
            })
            .collect();
        for (stage, covered) in sources.stages.iter().zip(covered(sources, &own)) {
            if !covered {
                reports.push(("DL3049", stage.line));
            }
        }
    }
}
