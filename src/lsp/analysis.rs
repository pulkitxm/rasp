use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::path::{Path, PathBuf};

use lsp_types::{DiagnosticSeverity, DiagnosticTag, NumberOrString};
use serde::Deserialize;

use super::details::{Detail, Key, Repair};
use super::pool::{Ended, Output};
use super::text::{Breaks, Encoding, MARK, Places, Text};
use super::worker::{Kind, State, Trailer};
use crate::diagnostic::{Diagnostic, Fix, Severity};
use crate::engine::{Problem, ToolFailure};

pub(super) const UNCHECKED: &str = "rasp/unchecked";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    pub(super) span: Range<usize>,
    pub(super) severity: DiagnosticSeverity,
    pub(super) rule: String,
    pub(super) message: String,
    pub(super) repairs: Vec<Repair>,
    pub(super) fixable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Analysis {
    pub(super) found: Vec<Found>,
    pub(super) notes: Vec<String>,
    pub(super) state: State,
}

#[derive(Debug, Default, Deserialize)]
struct Document {
    root: PathBuf,
    diagnostics: Vec<Diagnostic>,
    #[serde(default)]
    failed: Vec<ToolFailure>,
}

pub(super) fn trailer(output: &Output) -> Option<(&[u8], Trailer)> {
    let at = memchr::memrchr(b'\n', &output.stdout)?;
    let (document, trailer) = output.stdout.split_at_checked(at)?;
    Some((document, serde_json::from_slice(trailer).ok()?))
}

fn unchecked(message: impl Into<String>) -> Found {
    Found {
        span: 0..0,
        severity: DiagnosticSeverity::ERROR,
        rule: UNCHECKED.to_owned(),
        message: message.into(),
        repairs: Vec::new(),
        fixable: false,
    }
}

impl Found {
    pub(super) fn waiting(reason: &str) -> Self {
        Self {
            severity: DiagnosticSeverity::INFORMATION,
            ..unchecked(reason)
        }
    }
}

fn is_shown(path: &Path, names: &[PathBuf]) -> bool {
    let is_shown_as = |name: &PathBuf| matches!(name.to_string_lossy(), Cow::Owned(shown) if path == Path::new(&shown));
    rasp_write::is_named(path, names) || names.iter().any(is_shown_as)
}

fn skipped(kind: Kind, state: State, names: &[PathBuf]) -> Vec<String> {
    let shown = names
        .first()
        .map_or_default(|name| name.display().to_string());
    match state {
        State::Outside => vec![format!(
            "{shown} shows no findings of rasp {}, because runs on the whole project skip it",
            kind.name()
        )],
        State::Unsaved => vec![format!(
            "{shown} is checked by its linter, which reads it from disk, once it is saved"
        )],
        _ => Vec::new(),
    }
}

const fn verb(kind: Kind) -> &'static str {
    match kind {
        Kind::Check => "check",
        Kind::Lint => "lint",
        Kind::Spell => "spell check",
    }
}

fn said(stderr: &str, prefix: &str) -> Vec<String> {
    stderr
        .lines()
        .filter_map(|line| line.strip_prefix(prefix))
        .map(|line| line.trim().to_owned())
        .collect()
}

impl Analysis {
    pub(super) fn broken(reason: impl Into<String>) -> Self {
        Self {
            found: vec![unchecked(reason)],
            ..Self::default()
        }
    }

    pub(super) fn is_broken(&self) -> bool {
        self.found
            .iter()
            .any(|found| found.rule == UNCHECKED && found.severity == DiagnosticSeverity::ERROR)
    }

    pub(super) fn read(kind: Kind, ended: &Ended, text: &Text, names: &[PathBuf]) -> Self {
        let output = match ended {
            Ended::Finished(output) => output,
            Ended::TimedOut => {
                return Self::broken(format!(
                    "rasp could not {} this file: it took too long",
                    verb(kind)
                ));
            }
            Ended::Cancelled => return Self::default(),
            Ended::Failed(reason) => {
                return Self::broken(format!("rasp could not {} this file: {reason}", verb(kind)));
            }
        };
        let Some((document, trailer)) = trailer(output) else {
            let reason = output
                .code
                .map(|_| last_words(&output.stderr))
                .filter(|words| !words.is_empty())
                .unwrap_or_else(|| ended_early(output.code));
            return Self::broken(format!("rasp could not {} this file: {reason}", verb(kind)));
        };
        if trailer.state != State::Done {
            let mut found = Vec::new();
            if trailer.state == State::Missing && kind == Kind::Check {
                found.push(Found::waiting(
                    "rasp checks this file once it is saved to disk",
                ));
            }
            return Self {
                found,
                notes: skipped(kind, trailer.state, names),
                state: trailer.state,
            };
        }
        Self::merge(kind, document, trailer, &output.stderr, text, names)
    }

    fn merge(
        kind: Kind,
        document: &[u8],
        trailer: Trailer,
        stderr: &str,
        text: &Text,
        names: &[PathBuf],
    ) -> Self {
        let blank = document.iter().all(u8::is_ascii_whitespace);
        let parsed = if blank {
            Ok(Document::default())
        } else {
            serde_json::from_slice::<Document>(document)
        };
        let document = match parsed {
            Ok(document) => document,
            Err(error) => {
                return Self::broken(format!(
                    "rasp could not {} this file: its report is unreadable: {error}",
                    verb(kind)
                ));
            }
        };
        let is_missing = |failure: &&ToolFailure| {
            matches!(failure.problem, Problem::NotInstalled | Problem::Missing)
        };
        let missing: Vec<String> = document
            .failed
            .iter()
            .filter(is_missing)
            .map(|failure| failure.message.clone())
            .collect();
        let mut reasons: Vec<String> = document
            .failed
            .iter()
            .filter(|failure| !is_missing(failure))
            .map(|failure| failure.message.clone())
            .collect();
        if let Some(refused) = trailer.refused {
            if !refused.is_empty() {
                reasons.push(refused);
            }
            if reasons.is_empty() && missing.is_empty() {
                reasons.extend(said(stderr, "rasp: "));
            }
            if reasons.is_empty() && missing.is_empty() {
                reasons.push(stderr.trim().to_owned());
            }
        }
        let mut notes = said(stderr, "warning: ");
        notes.retain(|note| trailer.unchecked.iter().all(|item| item.reason != *note));
        let mut found: Vec<Found> = reasons
            .into_iter()
            .map(|reason| (reason, true))
            .chain(missing.into_iter().map(|reason| (reason, false)))
            .chain(
                trailer
                    .unchecked
                    .into_iter()
                    .map(|item| (item.reason, item.failed)),
            )
            .map(|(reason, failed)| {
                let mut found =
                    unchecked(format!("rasp could not {} this file: {reason}", verb(kind)));
                if !failed {
                    found.severity = DiagnosticSeverity::INFORMATION;
                }
                found
            })
            .collect();
        let mut recorded: HashMap<Key, VecDeque<Detail>> = HashMap::new();
        for item in trailer.recorded {
            recorded.entry(item.key).or_default().push_back(item.detail);
        }
        let page = Page {
            text,
            mark: if trailer.marked { MARK.len_utf8() } else { 0 },
            places: Places::new(text, Breaks::Newlines),
            returns: Places::new(text, Breaks::Returns),
        };
        let mut last: Option<(crate::text::Text, bool)> = None;
        for diagnostic in document.diagnostics {
            let detail = recorded
                .get_mut(&Key::of(&diagnostic))
                .and_then(VecDeque::pop_front)
                .unwrap_or_default();
            let is_here = match &last {
                Some((path, is_here)) if *path == diagnostic.path => *is_here,
                _ => is_shown(&document.root.join(&diagnostic.path), names),
            };
            last = Some((diagnostic.path.clone(), is_here));
            found.push(if is_here {
                page.locate(diagnostic, detail)
            } else {
                elsewhere(diagnostic)
            });
        }
        Self {
            found,
            notes,
            state: State::Done,
        }
    }

    pub(super) fn follow(&mut self, fix: &Fix) {
        for found in &mut self.found {
            if found.rule != UNCHECKED {
                found.repairs.clear();
                found.fixable = false;
                found.span = shift(&found.span, fix);
            }
        }
    }
}

fn last_words(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|line| !line.starts_with("warning: "))
        .collect();
    lines.join("\n").trim().to_owned()
}

fn ended_early(code: Option<i32>) -> String {
    code.map_or_else(
        || "it was stopped by a signal".to_owned(),
        |code| format!("it ended early with exit code {code}"),
    )
}

fn shift(span: &Range<usize>, fix: &Fix) -> Range<usize> {
    let moved = |at: usize| (at + fix.replacement.len()).saturating_sub(fix.end - fix.start);
    if span.end <= fix.start {
        return span.clone();
    }
    if span.start >= fix.end {
        return moved(span.start)..moved(span.end);
    }
    if span.start <= fix.start && fix.end <= span.end {
        return span.start..moved(span.end);
    }
    let start = span.start.min(fix.start + fix.replacement.len());
    start..start
}

const fn severity(diagnostic: &Diagnostic) -> DiagnosticSeverity {
    match diagnostic.severity {
        Severity::Error => DiagnosticSeverity::ERROR,
        Severity::Warn | Severity::Off => DiagnosticSeverity::WARNING,
    }
}

fn elsewhere(diagnostic: Diagnostic) -> Found {
    Found {
        span: 0..0,
        severity: severity(&diagnostic),
        message: format!(
            "{}:{}:{}: {}",
            diagnostic.path, diagnostic.line, diagnostic.column, diagnostic.message
        ),
        rule: diagnostic.rule.into(),
        repairs: Vec::new(),
        fixable: false,
    }
}

struct Page<'t> {
    text: &'t Text,
    mark: usize,
    places: Places<'t>,
    returns: Places<'t>,
}

impl Page<'_> {
    fn fits(&self, start: usize, end: usize) -> bool {
        let body = self.text.body();
        start <= end && body.is_char_boundary(start) && body.is_char_boundary(end)
    }

    fn locate(&self, diagnostic: Diagnostic, detail: Detail) -> Found {
        let severity = severity(&diagnostic);
        let is_notebook = Path::new(&diagnostic.path)
            .extension()
            .is_some_and(|ext| ext == "ipynb");
        let is_python = diagnostic.rule.starts_with("ruff/");
        if is_notebook && is_python {
            return Found {
                span: 0..0,
                severity,
                rule: diagnostic.rule.into(),
                message: diagnostic.message.into(),
                repairs: Vec::new(),
                fixable: diagnostic.fixable,
            };
        }
        let is_sql = diagnostic.rule.starts_with("sqruff/");
        let base = self.text.base();
        let shift = |at: usize| at.saturating_sub(self.mark);
        let span = detail
            .range
            .map(|range| shift(range.start)..shift(range.end))
            .filter(|range| self.fits(range.start, range.end))
            .map_or_else(
                || {
                    let places = if is_sql { &self.returns } else { &self.places };
                    let counts_mark = self.mark > 0 && !is_sql && !is_python;
                    let place = |line: usize, column: usize| {
                        let extra = usize::from(counts_mark && line == 1);
                        places.offset(line, column.saturating_sub(extra).max(1))
                    };
                    let start = place(diagnostic.line, diagnostic.column);
                    let end = place(diagnostic.end_line, diagnostic.end_column);
                    start..end.max(start)
                },
                |range| range.start + base..range.end + base,
            );
        let out_of_reach = |repair: &Repair| {
            let of_mark = |edit: &Fix| edit.replacement.is_empty() && edit.end <= self.mark;
            self.mark > 0 && repair.edits.iter().all(of_mark)
        };
        let offered = detail.repairs.len();
        let mut reachable = detail.repairs;
        reachable.retain(|repair| !out_of_reach(repair));
        let is_fixable = offered == 0 || !reachable.is_empty();
        let repairs = reachable
            .into_iter()
            .map(|mut repair| {
                for edit in &mut repair.edits {
                    edit.start = shift(edit.start);
                    edit.end = shift(edit.end);
                }
                repair
            })
            .filter(|repair| {
                let edits = &repair.edits;
                !edits.is_empty() && edits.iter().all(|edit| self.fits(edit.start, edit.end))
            })
            .map(|mut repair| {
                for edit in &mut repair.edits {
                    edit.start += base;
                    edit.end += base;
                }
                repair
            })
            .collect();
        Found {
            span,
            severity,
            rule: diagnostic.rule.into(),
            message: diagnostic.message.into(),
            repairs,
            fixable: (diagnostic.fixable || is_sql) && is_fixable,
        }
    }
}

fn is_unused(rule: &str) -> bool {
    matches!(rule, "ruff/F401" | "ruff/F841" | "ruff/ERA001")
        || rule.contains("no-unused")
        || rule.contains("no-unreachable")
}

impl Found {
    pub(super) fn diagnostic(&self, text: &Text, encoding: Encoding) -> lsp_types::Diagnostic {
        lsp_types::Diagnostic {
            range: text.range(&self.span, encoding),
            severity: Some(self.severity),
            code: Some(NumberOrString::String(self.rule.clone())),
            source: Some("rasp".to_owned()),
            message: self.message.clone(),
            tags: is_unused(&self.rule).then(|| vec![DiagnosticTag::UNNECESSARY]),
            ..lsp_types::Diagnostic::default()
        }
    }
}

pub(super) fn safe_fixes(found: &[Found]) -> Vec<Fix> {
    let mut chosen: BTreeMap<usize, usize> = BTreeMap::new();
    let mut edits: Vec<Fix> = Vec::new();
    for repair in found
        .iter()
        .filter_map(|found| found.repairs.iter().find(|repair| repair.safe))
    {
        let clashes = repair.edits.iter().any(|edit| {
            let before = chosen.range(..=edit.end).next_back();
            before.is_some_and(|(_, end)| *end >= edit.start)
        });
        if clashes {
            continue;
        }
        for edit in &repair.edits {
            let end = chosen.entry(edit.start).or_default();
            *end = edit.end.max(*end);
            edits.push(edit.clone());
        }
    }
    edits.sort_by_key(|edit| (edit.start, edit.end));
    edits
}

pub(super) fn applied(text: &str, edits: &[Fix]) -> Option<String> {
    let mut updated = String::with_capacity(text.len());
    let mut at = 0;
    for edit in edits {
        updated.push_str(text.get(at..edit.start)?);
        updated.push_str(&edit.replacement);
        at = edit.end;
    }
    updated.push_str(text.get(at..)?);
    Some(updated)
}

#[cfg(test)]
mod tests {
    use super::shift;
    use crate::diagnostic::Fix;

    #[test]
    fn a_finding_stays_near_its_place_through_edits() {
        let edit = |start, end, replacement: &str| Fix {
            start,
            end,
            replacement: replacement.to_owned(),
        };
        let span = 10..14;
        assert_eq!(shift(&span, &edit(0, 0, "abc")), 13..17);
        assert_eq!(shift(&span, &edit(20, 21, "")), 10..14);
        assert_eq!(shift(&span, &edit(11, 12, "xyz")), 10..16);
        assert_eq!(shift(&span, &edit(0, 30, "0123456789abcdef")), 10..10);
        assert_eq!(shift(&span, &edit(0, 30, "abc")), 3..3);
        assert_eq!(shift(&span, &edit(12, 30, "abc")), 10..10);
    }
}
