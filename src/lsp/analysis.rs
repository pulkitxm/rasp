use std::ops::Range;
use std::path::{Path, PathBuf};

use lsp_types::{DiagnosticSeverity, DiagnosticTag, NumberOrString};
use serde::Deserialize;

use super::details::{Key, Repair};
use super::pool::{Ended, Output};
use super::text::{Encoding, Text};
use super::worker::{Kind, State, Trailer};
use crate::diagnostic::{Diagnostic, Fix, Severity};
use crate::engine::ToolFailure;

pub(super) const UNCHECKED: &str = "rasp/unchecked";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    pub(super) span: Range<usize>,
    pub(super) severity: DiagnosticSeverity,
    pub(super) rule: String,
    pub(super) message: String,
    pub(super) repairs: Vec<Repair>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Analysis {
    pub(super) found: Vec<Found>,
    pub(super) notes: Vec<String>,
    pub(super) state: State,
    pub(super) moved: bool,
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
    }
}

fn skipped(state: State, names: &[PathBuf]) -> Vec<String> {
    let shown = names
        .first()
        .map_or_default(|name| name.display().to_string());
    match state {
        State::Outside => vec![format!(
            "{shown} is in a folder that project runs skip, so its findings are not shown"
        )],
        State::Missing => vec![format!("{shown} is checked once it is saved to disk")],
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
    fn broken(reason: impl Into<String>) -> Self {
        Self {
            found: vec![unchecked(reason)],
            ..Self::default()
        }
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
                .stderr
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map_or_else(|| ended_early(output.code), str::to_owned);
            return Self::broken(format!("rasp could not {} this file: {reason}", verb(kind)));
        };
        if trailer.state != State::Done {
            return Self {
                notes: skipped(trailer.state, names),
                state: trailer.state,
                ..Self::default()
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
        let mut reasons: Vec<String> = document
            .failed
            .iter()
            .map(|failure| failure.message.clone())
            .collect();
        if let Some(refused) = trailer.refused {
            if !refused.is_empty() {
                reasons.push(refused);
            }
            if reasons.is_empty() {
                reasons.extend(said(stderr, "rasp: "));
            }
            if reasons.is_empty() {
                reasons.push(stderr.trim().to_owned());
            }
        }
        let mut notes = said(stderr, "warning: ");
        let skipped: Vec<String> = notes
            .extract_if(.., |note| note.starts_with("skipped "))
            .collect();
        reasons.extend(skipped);
        let mut recorded = trailer.recorded;
        let mut found: Vec<Found> = reasons
            .into_iter()
            .map(|reason| unchecked(format!("rasp could not {} this file: {reason}", verb(kind))))
            .collect();
        for diagnostic in document.diagnostics {
            let key = Key::of(&diagnostic);
            let detail = recorded
                .iter()
                .position(|item| item.key == key)
                .map_or_default(|at| recorded.swap_remove(at).detail);
            found.push(locate(
                diagnostic,
                detail.range,
                detail.repairs,
                &document.root,
                text,
                names,
            ));
        }
        Self {
            found,
            notes,
            state: State::Done,
            moved: false,
        }
    }

    pub(super) fn follow(&mut self, fix: &Fix) {
        self.moved = true;
        self.found.retain_mut(|found| {
            if found.rule == UNCHECKED {
                return true;
            }
            found.repairs.clear();
            shift(&found.span, fix).is_some_and(|span| {
                found.span = span;
                true
            })
        });
    }
}

fn ended_early(code: Option<i32>) -> String {
    code.map_or_else(
        || "it was stopped by a signal".to_owned(),
        |code| format!("it ended early with exit code {code}"),
    )
}

fn shift(span: &Range<usize>, fix: &Fix) -> Option<Range<usize>> {
    if span.end <= fix.start {
        return Some(span.clone());
    }
    let moved = |at: usize| (at + fix.replacement.len()).checked_sub(fix.end - fix.start);
    (span.start >= fix.end)
        .then(|| Some(moved(span.start)?..moved(span.end)?))
        .flatten()
}

fn locate(
    diagnostic: Diagnostic,
    range: Option<Range<usize>>,
    repairs: Vec<Repair>,
    root: &Path,
    text: &Text,
    names: &[PathBuf],
) -> Found {
    let severity = match diagnostic.severity {
        Severity::Error => DiagnosticSeverity::ERROR,
        Severity::Warn | Severity::Off => DiagnosticSeverity::WARNING,
    };
    let path = root.join(&diagnostic.path);
    let is_here = names
        .iter()
        .any(|name| dunce::simplified(name) == dunce::simplified(&path));
    if !is_here {
        return Found {
            span: 0..0,
            severity,
            message: format!(
                "{}:{}:{}: {}",
                diagnostic.path, diagnostic.line, diagnostic.column, diagnostic.message
            ),
            rule: diagnostic.rule,
            repairs: Vec::new(),
        };
    }
    let is_notebook = path.extension().is_some_and(|ext| ext == "ipynb");
    if is_notebook && diagnostic.rule.starts_with("ruff/") {
        return Found {
            span: 0..0,
            severity,
            rule: diagnostic.rule,
            message: diagnostic.message,
            repairs: Vec::new(),
        };
    }
    let base = text.base();
    let fits = |start: usize, end: usize| {
        let body = text.body();
        start <= end && body.is_char_boundary(start) && body.is_char_boundary(end)
    };
    let span = range
        .filter(|range| fits(range.start, range.end))
        .map_or_else(
            || {
                let start = text.engine_offset(diagnostic.line, diagnostic.column);
                let end = text.engine_offset(diagnostic.end_line, diagnostic.end_column);
                start..end.max(start)
            },
            |range| range.start + base..range.end + base,
        );
    let repairs = repairs
        .into_iter()
        .filter(|repair| {
            !repair.edits.is_empty() && repair.edits.iter().all(|edit| fits(edit.start, edit.end))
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
        rule: diagnostic.rule,
        message: diagnostic.message,
        repairs,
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
    let mut chosen: Vec<&Repair> = Vec::new();
    for repair in found
        .iter()
        .filter_map(|found| found.repairs.iter().find(|repair| repair.safe))
    {
        let clashes = chosen.iter().any(|other| {
            other.edits.iter().any(|a| {
                repair
                    .edits
                    .iter()
                    .any(|b| a.start <= b.end && b.start <= a.end)
            })
        });
        if !clashes {
            chosen.push(repair);
        }
    }
    let mut edits: Vec<Fix> = chosen
        .into_iter()
        .flat_map(|repair| repair.edits.iter().cloned())
        .collect();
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
