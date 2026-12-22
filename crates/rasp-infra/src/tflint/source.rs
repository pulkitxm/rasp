use std::path::Path;

use unicode_segmentation::UnicodeSegmentation;

use super::annotation;
use super::json::{self, Json};
use super::{Finding, Severity};
use crate::hcl::ast::{Body, Expr, Item};
use crate::hcl::lexer::Kind;
use crate::hcl::{lexer, parser};
use crate::text::Span;

#[derive(Debug)]
pub(super) struct Source {
    pub(super) path: String,
    pub(super) name: String,
    pub(super) text: String,
    pub(super) shadow: String,
    lines: Vec<usize>,
}

impl Source {
    pub(super) fn new(path: String, text: String) -> Self {
        let name = path.rsplit('/').next().unwrap_or_default().to_owned();
        let shadow = if name.strip_suffix(".json").is_some() {
            json::shadow(&text)
        } else {
            String::new()
        };
        let lines = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(index, _)| index + 1))
            .collect();
        Self {
            path,
            name,
            text,
            shadow,
            lines,
        }
    }

    pub(super) fn is_json(&self) -> bool {
        self.name.strip_suffix(".json").is_some()
    }

    pub(super) fn is_override(&self) -> bool {
        let stem = self
            .name
            .strip_suffix(".tf.json")
            .or_else(|| self.name.strip_suffix(".tf"))
            .unwrap_or(&self.name);
        stem == "override" || stem.ends_with("_override")
    }

    pub(super) fn position(&self, offset: usize) -> (usize, usize) {
        let line = self.lines.partition_point(|start| *start <= offset);
        let start = line
            .checked_sub(1)
            .and_then(|index| self.lines.get(index))
            .copied()
            .unwrap_or(0);
        let before = self.text.get(start..offset).unwrap_or_default();
        let column = if before.is_ascii() {
            before.len()
        } else {
            before.graphemes(true).count()
        };
        (line, column + 1)
    }

    pub(super) fn finding(
        &self,
        rule: &'static str,
        severity: Severity,
        span: Span,
        message: String,
    ) -> Finding {
        let (line, column) = self.position(span.start);
        let (end_line, end_column) = self.position(span.end);
        Finding {
            path: self.path.clone(),
            rule,
            severity,
            line,
            column,
            end_line,
            end_column,
            message,
        }
    }

    pub(super) fn error(&self, span: Span, message: impl Into<String>) -> Finding {
        self.finding(super::ERROR, Severity::Error, span, message.into())
    }

    fn failure(&self, error: crate::Error) -> Finding {
        Finding {
            path: self.path.clone(),
            rule: super::ERROR,
            severity: Severity::Error,
            line: error.line,
            column: error.column,
            end_line: error.line,
            end_column: error.column,
            message: error.message,
        }
    }

    pub(super) fn parse(&self) -> Result<Tree<'_>, Vec<Finding>> {
        if self.is_json() {
            return self.parse_json(json::terraform);
        }
        let tokens = lexer::lex(&self.text).map_err(|error| vec![self.failure(error)])?;
        let body = parser::parse(&self.text, &tokens).map_err(|error| vec![self.failure(error)])?;
        Ok(Tree {
            body,
            comments: annotation::comments(&self.text, &tokens),
            whole: Vec::new(),
            array: None,
            note: None,
        })
    }

    pub(super) fn parse_json(&self, schema: json::Schema) -> Result<Tree<'_>, Vec<Finding>> {
        let report = |errors: Vec<(Span, String)>| {
            errors
                .into_iter()
                .map(|(span, message)| self.error(span, message))
                .collect::<Vec<_>>()
        };
        let root = json::parse(&self.text, &self.shadow).map_err(report)?;
        let array = matches!(root, Json::Array(..)).then(|| root.span());
        let mut converter = json::Converter::new(&self.shadow);
        let body = converter.body(&root, &[], schema);
        let whole = converter.members(&root);
        let note = converter.note(&root);
        if converter.errors.is_empty() {
            Ok(Tree {
                body,
                comments: Vec::new(),
                whole,
                array,
                note,
            })
        } else {
            Err(report(converter.errors))
        }
    }
}

#[derive(Debug)]
pub(super) struct Tree<'a> {
    pub(super) body: Body<'a>,
    pub(super) comments: Vec<(Kind, Span)>,
    whole: Vec<Expr<'a>>,
    pub(super) array: Option<Span>,
    pub(super) note: Option<Expr<'a>>,
}

#[derive(Debug)]
pub(super) struct File<'a> {
    pub(super) source: &'a Source,
    pub(super) tree: Tree<'a>,
}

impl<'a> File<'a> {
    pub(super) fn values(&self) -> Vec<&Expr<'a>> {
        if self.source.is_json() {
            return self.tree.whole.iter().collect();
        }
        let mut values = Vec::new();
        collect(&self.tree.body, &mut values);
        values
    }
}

fn collect<'e, 'a>(body: &'e Body<'a>, values: &mut Vec<&'e Expr<'a>>) {
    for item in &body.items {
        match item {
            Item::Attribute(attribute) => values.push(&attribute.value),
            Item::Block(block) => collect(&block.body, values),
        }
    }
}

pub(super) fn read(path: &Path, shown: String) -> Result<Source, Finding> {
    let failure = |line, column, message| Finding {
        path: shown.clone(),
        rule: super::ERROR,
        severity: Severity::Error,
        line,
        column,
        end_line: line,
        end_column: column,
        message,
    };
    let bytes = std::fs::read(path)
        .map_err(|error| failure(1, 1, format!("the file cannot be read: {error}")))?;
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Source::new(shown, text)),
        Err(error) => {
            let valid = error.utf8_error().valid_up_to();
            let text = String::from_utf8_lossy(error.as_bytes().get(..valid).unwrap_or_default())
                .into_owned();
            let (line, column) = Source::new(shown.clone(), text).position(valid);
            Err(failure(
                line,
                column,
                "this file is not valid UTF-8".to_owned(),
            ))
        }
    }
}
