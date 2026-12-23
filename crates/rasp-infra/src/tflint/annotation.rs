use super::Finding;
use super::source::File;
use crate::hcl::ast::{ExprKind, Part};
use crate::hcl::lexer::{Kind, Token};
use crate::text::Span;

#[derive(Debug, Default)]
pub(super) struct Annotations {
    file: Vec<String>,
    lines: Vec<(usize, Vec<String>)>,
}

fn own_names(tail: &str) -> impl Iterator<Item = String> {
    let line = tail.split(['\n', '#']).next().unwrap_or_default();
    let line = line.split("*/").next().unwrap_or_default();
    line.split(',')
        .map(str::trim)
        .filter(|name| name.starts_with("terraform/"))
        .map(str::to_owned)
}

fn names(text: &str, marker: &str) -> Option<Vec<String>> {
    let (_, tail) = text.split_once(marker)?;
    let end = tail.find(['\n', '*', '/', '#']).unwrap_or(tail.len());
    let names: Vec<String> = tail
        .get(..end)
        .unwrap_or_default()
        .split(',')
        .map(|name| name.trim().to_owned())
        .chain(own_names(tail))
        .collect();
    (end > 0).then_some(names)
}

fn matches(names: &[String], rule: &str) -> bool {
    names.iter().any(|name| name == rule || name == "all")
}

pub(super) fn comments(text: &str, tokens: &[Token]) -> Vec<(Kind, Span)> {
    tokens
        .iter()
        .filter(|token| matches!(token.kind, Kind::LineComment | Kind::BlockComment))
        .map(|token| {
            let mut span = token.span;
            if token.kind == Kind::LineComment {
                let tail = text.get(span.end..).unwrap_or_default();
                span.end += tail.find('\n').map_or(tail.len(), |index| index + 1);
            }
            (token.kind, span)
        })
        .collect()
}

impl Annotations {
    pub(super) fn read(file: &File<'_>) -> Result<Self, Vec<Finding>> {
        let mut found = Self::default();
        if file.source.is_json() {
            found.file = json_note(file).unwrap_or_default();
            return Ok(found);
        }
        let mut errors = Vec::new();
        for (_, span) in &file.tree.comments {
            let text = span.text(&file.source.text);
            if let Some(names) = names(text, "tflint-ignore-file: ") {
                let (line, column) = file.source.position(span.start);
                if (line, column) == (1, 1) {
                    found.file = names;
                } else {
                    errors.push(file.source.error(
                        *span,
                        "`tflint-ignore-file` must be on the first line, at the first column",
                    ));
                }
            } else if let Some(names) = names(text, "tflint-ignore: ") {
                found
                    .lines
                    .push((file.source.position(span.start).0, names));
            }
        }
        if errors.is_empty() {
            Ok(found)
        } else {
            Err(errors)
        }
    }

    pub(super) fn ignores(&self, finding: &Finding) -> bool {
        matches(&self.file, finding.rule)
            || self
                .lines
                .iter()
                .skip(
                    self.lines
                        .partition_point(|(line, _)| line + 1 < finding.line),
                )
                .take_while(|(line, _)| *line <= finding.line)
                .any(|(_, names)| matches(names, finding.rule))
    }
}

fn json_note(file: &File<'_>) -> Option<Vec<String>> {
    let note = file.tree.note.as_ref()?;
    let ExprKind::Template(template) = &note.kind else {
        return None;
    };
    let [Part::Literal(name)] = &template.parts[..] else {
        return None;
    };
    name.text
        .starts_with("tflint-ignore-file: ")
        .then(|| names(name.text, "tflint-ignore-file: "))
        .flatten()
}
