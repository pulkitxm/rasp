use std::collections::HashMap;

use regex::Regex;

use super::Report;
use crate::text::Span;
use crate::tflint::config::{Config, pattern};
use crate::tflint::value::Value;

const SNAKE: &str = "^[a-z][a-z0-9]*(_[a-z0-9]+)*$";
const MIXED: &str = "^[a-zA-Z][a-zA-Z0-9]*(_[a-zA-Z0-9]+)*$";
const KINDS: &[&str] = &[
    "check", "data", "locals", "module", "output", "resource", "variable",
];

pub(super) struct Format {
    kind: &'static str,
    regex: Regex,
    text: String,
}

fn wanted(
    config: &Config,
    rule: &str,
    block: Option<&str>,
) -> Result<Option<(String, String)>, String> {
    let Some(values) = config.section(rule, block) else {
        return Ok(None);
    };
    let text = |name: &str| {
        values
            .get(name)
            .and_then(Value::text)
            .filter(|text| !text.is_empty())
    };
    if let Some(custom) = text("custom") {
        return Ok(Some((format!("the pattern `{custom}`"), custom)));
    }
    let Some(format) = text("format") else {
        return Ok(None);
    };
    let custom = match config
        .section(rule, None)
        .and_then(|values| values.get("custom_formats"))
    {
        Some(Value::Object(formats)) => formats.get(&format),
        _ => None,
    };
    if let Some(Value::Object(custom)) = custom {
        let part = |name: &str| custom.get(name).and_then(Value::text);
        let (Some(regex), Some(description)) = (part("regex"), part("description")) else {
            return Err(format!(
                "the format `{format}` needs a `regex` and a `description`"
            ));
        };
        return Ok(Some((format!("the format `{description}`"), regex)));
    }
    let regex = match format.to_lowercase().as_str() {
        "snake_case" => SNAKE,
        "mixed_snake_case" => MIXED,
        "none" => "",
        _ => return Err(format!("the format `{format}` does not exist")),
    };
    Ok(Some((
        format!("the format `{}`", format.to_lowercase()),
        regex.to_owned(),
    )))
}

pub(super) fn read(config: &Config, rule: &str) -> Result<Vec<Format>, String> {
    let outer = wanted(config, rule, None)?
        .unwrap_or_else(|| ("the format `snake_case`".to_owned(), SNAKE.to_owned()));
    KINDS
        .iter()
        .map(|kind| {
            let (text, regex) = wanted(config, rule, Some(kind))?.unwrap_or_else(|| outer.clone());
            Ok(Format {
                kind,
                regex: pattern(&regex)?,
                text,
            })
        })
        .collect()
}

pub(super) fn check(report: &mut Report<'_, '_, '_>) {
    let Ok(formats) = read(report.config, report.name) else {
        return;
    };
    let module = report.module;
    let mut names: Vec<(&str, usize, Span, &str)> = Vec::new();
    let mut locals: HashMap<&str, (usize, Span)> = HashMap::new();
    for unit in module.units() {
        let span = module.span(unit.file, unit.block);
        match unit.block.name.text {
            "resource" | "data" => {
                names.push((unit.block.name.text, unit.file, span, unit.label(1)));
            }
            "module" | "output" | "variable" => {
                names.push((unit.block.name.text, unit.file, span, unit.label(0)));
            }
            "check" => {
                names.push(("check", unit.file, span, unit.label(0)));
                for (file, block) in &unit.blocks {
                    if let (true, Some(label)) = (block.name.text == "data", block.labels.get(1)) {
                        names.push(("data", *file, module.span(*file, block), label.text));
                    }
                }
            }
            "locals" => {
                for (file, attribute) in &unit.attributes {
                    let span = attribute.name.span.to(attribute.value.span);
                    _ = locals.insert(attribute.name.text, (*file, span));
                }
            }
            _ => {}
        }
    }
    let locals = locals
        .into_iter()
        .map(|(name, (file, span))| ("locals", file, span, name));
    for (kind, file, span, name) in names.into_iter().chain(locals) {
        let format = formats.iter().find(|format| format.kind == kind);
        if let Some(format) = format
            && !format.regex.is_match(name)
        {
            report.add(
                file,
                span,
                format!("the name `{name}` does not match {}", format.text),
            );
        }
    }
}
