use std::collections::HashMap;

use lsp_types::{
    CodeAction, CodeActionKind, DocumentChanges, OneOf, OptionalVersionedTextDocumentIdentifier,
    Position, TextDocumentEdit, TextDocumentIdentifier, TextEdit, Url, WorkspaceEdit,
};
use serde::{Deserialize, Serialize};

use super::analysis::{Found, applied, safe_fixes};
use super::details::Repair;
use super::document::{Document, Slot};
use super::text::Encoding;
use super::worker::{Job, Kind, Source};
use crate::diagnostic::Fix;

pub(super) const FIX_ALL: CodeActionKind = CodeActionKind::new("source.fixAll.rasp");
pub(super) const FIX_SPELLING: CodeActionKind = CodeActionKind::new("source.fixSpelling.rasp");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Target {
    pub(super) uri: Url,
    pub(super) generation: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Wish {
    pub(super) text_document: TextDocumentIdentifier,
    range: lsp_types::Range,
    context: Limits,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Limits {
    only: Option<Vec<CodeActionKind>>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Shape {
    pub(super) encoding: Encoding,
    pub(super) versioned: bool,
    pub(super) adds_last_line: bool,
}

impl Shape {
    pub(super) fn ended(self, document: &Document, mut edits: Vec<TextEdit>) -> Vec<TextEdit> {
        let text = document.text.whole();
        if self.adds_last_line && !text.ends_with(['\r', '\n']) {
            let end = document.text.position(text.len(), self.encoding);
            for edit in &mut edits {
                if edit.range.end == end && edit.new_text.ends_with('\n') {
                    edit.range.end = Position::new(end.line + 1, 0);
                }
            }
        }
        edits
    }

    pub(super) fn change(self, document: &Document, edits: Vec<TextEdit>) -> WorkspaceEdit {
        let edits = self.ended(document, edits);
        if self.versioned {
            return WorkspaceEdit {
                document_changes: Some(DocumentChanges::Edits(vec![TextDocumentEdit {
                    text_document: OptionalVersionedTextDocumentIdentifier {
                        uri: document.uri.clone(),
                        version: Some(document.version),
                    },
                    edits: edits.into_iter().map(OneOf::Left).collect(),
                }])),
                ..WorkspaceEdit::default()
            };
        }
        WorkspaceEdit {
            changes: Some(HashMap::from([(document.uri.clone(), edits)])),
            ..WorkspaceEdit::default()
        }
    }

    fn fixes(self, document: &Document, fixes: &[Fix]) -> WorkspaceEdit {
        let edits = fixes
            .iter()
            .map(|fix| document.text.edit(fix, self.encoding))
            .collect();
        self.change(document, edits)
    }
}

fn wants(params: &Wish, kind: &CodeActionKind) -> bool {
    params.context.only.as_ref().is_none_or(|only| {
        only.iter().any(|asked| {
            kind.as_str()
                .strip_prefix(asked.as_str())
                .is_some_and(|rest| {
                    asked.as_str().is_empty() || rest.is_empty() || rest.starts_with('.')
                })
        })
    })
}

fn title(found: &Found, repair: &Repair) -> String {
    let what = repair
        .title
        .clone()
        .unwrap_or_else(|| format!("Fix: {}", found.message));
    let what = what.lines().next().unwrap_or_default();
    let rule = &found.rule;
    if repair.safe {
        format!("{what} ({rule})")
    } else {
        format!("{what} ({rule}, may change behavior)")
    }
}

const fn is_empty(edit: &Fix) -> bool {
    edit.start == edit.end && edit.replacement.is_empty()
}

fn quick(document: &Document, params: &Wish, shape: Shape) -> Vec<CodeAction> {
    let asked = document.text.span(params.range, shape.encoding);
    let touching = document
        .found()
        .filter(|(_, found)| found.span.start <= asked.end && asked.start <= found.span.end);
    let mut actions: Vec<CodeAction> = touching
        .flat_map(|(_, found)| {
            found
                .repairs
                .iter()
                .enumerate()
                .filter(|(_, repair)| repair.edits.iter().any(|edit| !is_empty(edit)))
                .map(move |(at, repair)| CodeAction {
                    title: title(found, repair),
                    kind: Some(CodeActionKind::QUICKFIX),
                    diagnostics: Some(vec![found.diagnostic(&document.text, shape.encoding)]),
                    edit: Some(shape.fixes(document, &repair.edits)),
                    is_preferred: Some(repair.safe && at == 0),
                    ..CodeAction::default()
                })
        })
        .collect();
    actions.sort_by_key(|action| action.is_preferred != Some(true));
    actions
}

pub(super) fn offered(document: &Document, params: &Wish, shape: Shape) -> Vec<CodeAction> {
    let mut actions = if wants(params, &CodeActionKind::QUICKFIX) {
        quick(document, params, shape)
    } else {
        Vec::new()
    };
    let words = if wants(params, &FIX_SPELLING) {
        document
            .results
            .get(&Slot::Buffer(Kind::Spell))
            .map_or_default(|spell| safe_fixes(&spell.found))
    } else {
        Vec::new()
    };
    if !words.is_empty() {
        actions.push(CodeAction {
            title: "Correct every misspelled word in this file".to_owned(),
            kind: Some(FIX_SPELLING),
            edit: Some(shape.fixes(document, &words)),
            ..CodeAction::default()
        });
    }
    let fixable = document.found().any(|(slot, found)| {
        let is_known = found.repairs.iter().any(|repair| repair.safe);
        let is_whole = slot != Slot::Disk && found.fixable && found.repairs.is_empty();
        slot != Slot::Buffer(Kind::Spell) && (is_known || is_whole)
    });
    if fixable && wants(params, &FIX_ALL) {
        actions.push(CodeAction {
            title: "Fix everything rasp can fix safely in this file".to_owned(),
            kind: Some(FIX_ALL),
            data: serde_json::to_value(Target {
                uri: document.uri.clone(),
                generation: document.generation,
            })
            .ok(),
            ..CodeAction::default()
        });
    }
    actions
}

pub(super) fn fix_all(document: &Document) -> Job {
    let base = document.text.base();
    let from_disk: Vec<Fix> = document
        .results
        .get(&Slot::Disk)
        .map_or_default(|disk| safe_fixes(&disk.found))
        .into_iter()
        .map(|mut fix| {
            fix.start -= base;
            fix.end -= base;
            fix
        })
        .collect();
    let body = document.text.body();
    Job {
        text: applied(body, &from_disk).unwrap_or_else(|| body.to_owned()),
        fix: vec![Kind::Lint, Kind::Check],
        ..document.job(Source::Buffer)
    }
}
