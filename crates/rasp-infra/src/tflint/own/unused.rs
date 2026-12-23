use std::collections::HashMap;
use std::path::Path;

use super::project::{Project, is_document};
use crate::hcl::ast::Attribute;
use crate::limit;
use crate::tflint::module::Module;
use crate::tflint::source::File;
use crate::tflint::{Cut, Finding};

const RULE: &str = "terraform_unused_declarations";

fn is_comment(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('#') || line.starts_with("//") || line.ends_with("*/")
}

fn cut(file: &File<'_>, attribute: &Attribute<'_>) -> Option<Cut> {
    let text = &file.source.text;
    let (name, value) = (attribute.name.span, attribute.value.span);
    let before = text.get(..name.start)?;
    let start = before.rfind('\n')? + 1;
    let above = text.get(..start - 1)?.rsplit('\n').next()?;
    if !text.get(start..name.start)?.trim().is_empty() || is_comment(above) {
        return None;
    }
    let end = if text.get(name.start..value.end)?.ends_with('\n') {
        value.end
    } else {
        let rest = text.get(value.end..)?;
        let line = rest.find('\n')?;
        if !rest.get(..line)?.trim().is_empty() {
            return None;
        }
        value.end + line + 1
    };
    let comments = &file.tree.comments;
    let next = comments.partition_point(|(_, span)| span.start < start);
    let has_comment = comments.get(next).is_some_and(|(_, span)| span.start < end);
    (!has_comment).then_some(Cut { start, end })
}

pub(in crate::tflint) fn cuts(
    project: &Project,
    module: &Module<'_, '_>,
    dir: &Path,
    findings: &mut [Finding],
) {
    if !module.whole || is_document(dir) || findings.iter().all(|finding| finding.rule != RULE) {
        return;
    }
    let mut locals: HashMap<&str, Vec<(usize, &Attribute<'_>)>> = HashMap::new();
    for unit in module.all("locals") {
        for (file, attribute) in &unit.attributes {
            let known = locals.entry(attribute.name.text).or_default();
            known.push((*file, attribute));
        }
    }
    let mut places = HashMap::new();
    for (name, known) in &locals {
        if let [(file, attribute)] = known[..]
            && let Some(file) = module.files.get(file)
            && !file.source.is_json()
        {
            let position = file.source.position(attribute.name.span.start);
            let place = (file.source.path.as_str(), position);
            _ = places.insert(place, (*name, file, attribute));
        }
    }
    for finding in findings.iter_mut().filter(|finding| finding.rule == RULE) {
        let place = (finding.path.as_str(), (finding.line, finding.column));
        let Some((name, file, attribute)) = places.get(&place) else {
            continue;
        };
        if limit::step() {
            return;
        }
        let Some(found) = cut(file, attribute) else {
            continue;
        };
        if !project.is_shared(dir, &file.source.path) && !project.names_local(name) {
            finding.cut = Some(Box::new(found));
        }
    }
}
