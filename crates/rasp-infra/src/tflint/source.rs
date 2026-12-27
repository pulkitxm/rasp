use std::cell::OnceCell;
use std::path::Path;

use unicode_segmentation::UnicodeSegmentation;

use super::annotation;
use super::json::{self, Json};
use super::json_reader;
use super::{Finding, Severity};
use crate::hcl::ast::{Body, Expr, Item};
use crate::hcl::lexer::Kind;
use crate::hcl::{lexer, parser};
use crate::limit;
use crate::text::Span;

#[derive(Debug)]
pub(super) struct Source {
    pub(super) path: String,
    pub(super) name: String,
    pub(super) text: String,
    pub(super) shadow: String,
    lines: Vec<usize>,
    marks: OnceCell<Marks>,
}

const MARK: usize = 1024;

#[derive(Debug, Default)]
struct Marks {
    points: Vec<(usize, usize, usize)>,
    strings: Vec<(usize, usize)>,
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
            marks: OnceCell::new(),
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
            .unwrap_or(0)
            .max(lexer::mark(&self.text).min(offset));
        let marks = self.marks.get_or_init(|| self.mark());
        let mut tabs = if self.is_json() {
            self.count(marks, start, offset).1
        } else {
            0
        };
        let open = marks.string(offset).filter(|open| *open >= start);
        let inside = open.and_then(|open| self.shadow.get(open..offset));
        let (Some(open), Some(inside)) = (open, inside) else {
            return (line, self.count(marks, start, offset).0 + tabs + 1);
        };
        let column = if let Some((_, last)) = inside.rsplit_once('\n') {
            tabs = 0;
            graphemes(last)
        } else {
            self.count(marks, start, open).0 + graphemes(&format!("\"{inside}")) - 1
        };
        (line + inside.matches('\n').count(), column + tabs + 1)
    }

    fn count(&self, marks: &Marks, start: usize, offset: usize) -> (usize, usize) {
        let mark = marks
            .points
            .partition_point(|(at, _, _)| *at <= offset)
            .checked_sub(1)
            .and_then(|index| marks.points.get(index))
            .filter(|(at, _, _)| *at >= start);
        let (from, columns, tabs) = mark.copied().unwrap_or((start, 0, 0));
        let rest = self.text.get(from..offset).unwrap_or_default();
        (columns + graphemes(rest), tabs + rest.matches('\t').count())
    }

    fn mark(&self) -> Marks {
        let mut marks = Marks::default();
        let mut start = 0;
        for line in self.text.split_inclusive('\n') {
            if !self.shadow.is_empty() {
                strings(line, start, &mut marks.strings);
            }
            if line.len() > MARK {
                let hidden = usize::from(start == 0 && lexer::mark(line) > 0);
                let mut last = 0;
                let mut tabs = 0;
                for (count, (at, text)) in line.grapheme_indices(true).enumerate() {
                    if at >= last + MARK {
                        last = at;
                        marks.points.push((start + at, count - hidden, tabs));
                    }
                    tabs += usize::from(text == "\t");
                }
            }
            start += line.len();
        }
        marks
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
            cut: None,
        }
    }

    pub(super) fn error(&self, span: Span, message: impl Into<String>) -> Finding {
        self.finding(super::ERROR, Severity::Error, span, message.into())
    }

    pub(super) fn parse(&self) -> Result<Tree<'_>, Vec<Finding>> {
        limit::at(&self.path);
        if self.is_json() {
            return self.parse_json(json::terraform, json::repeated);
        }
        let (tokens, mut faults) = lexer::scan(&self.text);
        let (body, more) = parser::parse_all(&self.text, &tokens);
        faults.extend(more);
        if !faults.is_empty() {
            faults.sort_by_key(|fault| fault.span.start);
            faults.dedup_by_key(|fault| fault.span.start);
            return Err(faults
                .into_iter()
                .map(|fault| self.error(fault.span, fault.message))
                .collect());
        }
        Ok(Tree {
            body,
            comments: annotation::comments(&self.text, &tokens),
            whole: Vec::new(),
            array: None,
            note: None,
        })
    }

    pub(super) fn parse_json(
        &self,
        schema: json::Schema,
        more: fn(&Json<'_>, &mut Vec<json::Problem>),
    ) -> Result<Tree<'_>, Vec<Finding>> {
        limit::at(&self.path);
        let report = |errors: Vec<(Span, String)>| {
            errors
                .into_iter()
                .map(|(span, message)| self.error(span, message))
                .collect::<Vec<_>>()
        };
        let root = json_reader::parse(&self.text, &self.shadow).map_err(report)?;
        let array = matches!(root, Json::Array(..)).then(|| root.span());
        let mut converter = json::Converter::new(&self.shadow);
        let body = converter.body(&root, &[], schema);
        more(&root, &mut converter.errors);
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

impl Marks {
    fn string(&self, offset: usize) -> Option<usize> {
        let index = self.strings.partition_point(|(open, _)| *open <= offset);
        let (open, close) = self.strings.get(index.checked_sub(1)?)?;
        (offset <= *close).then_some(*open)
    }
}

fn graphemes(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.graphemes(true).count()
    }
}

fn strings(line: &str, start: usize, output: &mut Vec<(usize, usize)>) {
    let mut open = None;
    let mut escaped = false;
    for (index, byte) in line.bytes().enumerate() {
        if byte == b'"' && !escaped {
            let at = start + index;
            open = match open {
                Some(open) => {
                    output.push((open, at));
                    None
                }
                None => Some(at + 1),
            };
        }
        escaped = !escaped && byte == b'\\';
    }
    output.extend(open.map(|open| (open, start + line.len())));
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
    limit::at(&shown);
    let failure = |message| Finding {
        path: shown.clone(),
        ..super::nowhere(message)
    };
    let kind = std::fs::metadata(path).map(|data| data.is_file());
    if kind.is_ok_and(|is_file| !is_file) {
        return Err(failure("this is not a regular file".to_owned()));
    }
    let bytes = rasp_write::read(path)
        .map_err(|error| failure(format!("the file cannot be read: {error}")))?;
    decode(&shown, bytes).map(|text| Source::new(shown, text))
}

pub(super) fn decode(shown: &str, bytes: Vec<u8>) -> Result<String, Finding> {
    String::from_utf8(bytes).map_err(|error| {
        let valid = error.utf8_error().valid_up_to();
        let text = String::from_utf8_lossy(error.as_bytes().get(..valid).unwrap_or_default());
        let source = Source::new(shown.to_owned(), text.into_owned());
        source.error(
            Span::new(valid, valid),
            "this file is not valid UTF-8".to_owned(),
        )
    })
}
