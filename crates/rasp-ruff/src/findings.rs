use ruff_db::diagnostic::{Diagnostic, FileResolver};
use ruff_diagnostics::Applicability;
use ruff_linter::message::RenderContext;
use ruff_linter::settings::types::PreviewMode;
use ruff_source_file::LineColumn;
use ruff_text_size::Ranged as _;

use crate::diagnostics::Diagnostics;

#[derive(Debug, Clone, Copy, PartialEq, Eq, rkyv::Archive, rkyv::Deserialize, rkyv::Serialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl From<LineColumn> for Position {
    fn from(at: LineColumn) -> Self {
        Self {
            line: at.line.get(),
            column: at.column.get(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, rkyv::Archive, rkyv::Deserialize, rkyv::Serialize)]
pub struct Replacement {
    pub start: Position,
    pub end: Position,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, rkyv::Archive, rkyv::Deserialize, rkyv::Serialize)]
pub struct Repair {
    pub title: Option<String>,
    pub safe: bool,
    pub edits: Vec<Replacement>,
}

#[derive(Debug, Clone, PartialEq, Eq, rkyv::Archive, rkyv::Deserialize, rkyv::Serialize)]
pub struct Finding {
    pub code: Option<String>,
    pub path: Option<String>,
    pub start: Option<Position>,
    pub end: Option<Position>,
    pub message: String,
    pub fixable: bool,
    pub repair: Option<Repair>,
}

pub(crate) fn collect(diagnostics: &Diagnostics, preview: PreviewMode) -> Vec<Finding> {
    let context = RenderContext::new(&diagnostics.notebook_indexes);
    diagnostics
        .inner
        .iter()
        .map(|diagnostic| finding(diagnostic, &context, preview))
        .collect()
}

fn repair(diagnostic: &Diagnostic, context: &RenderContext<'_>) -> Option<Repair> {
    let fix = diagnostic.fix()?;
    let safe = match fix.applicability() {
        Applicability::Safe => true,
        Applicability::Unsafe => false,
        Applicability::DisplayOnly => return None,
    };
    let span = diagnostic.primary_span()?;
    if context.notebook_index(span.file()).is_some() {
        return None;
    }
    let source = span.as_ruff_file()?.to_source_code();
    let edits = fix.edits().iter().map(|edit| Replacement {
        start: source.line_column(edit.start()).into(),
        end: source.line_column(edit.end()).into(),
        text: edit.content().unwrap_or_default().to_owned(),
    });
    Some(Repair {
        title: diagnostic.first_help_text().map(str::to_owned),
        safe,
        edits: edits.collect(),
    })
}

fn finding(diagnostic: &Diagnostic, context: &RenderContext<'_>, preview: PreviewMode) -> Finding {
    let span = diagnostic.primary_span();
    let file = span.as_ref().and_then(|span| span.as_ruff_file());
    let place = file.zip(diagnostic.range()).map(|(file, range)| {
        let source = file.to_source_code();
        let mut start = source.line_column(range.start());
        let mut end = source.line_column(range.end());
        if let Some(index) = span
            .as_ref()
            .and_then(|span| context.notebook_index(span.file()))
        {
            start = index.translate_line_column(&start);
            end = index.translate_line_column(&end);
        }
        (start.into(), end.into())
    });
    let code = if preview.is_enabled() {
        diagnostic
            .secondary_code()
            .map(|code| code.as_str().to_owned())
    } else {
        Some(diagnostic.secondary_code_or_id().to_owned())
    };
    Finding {
        code,
        path: file.map(|file| file.name().to_owned()),
        start: place.map(|(start, _)| start),
        end: place.map(|(_, end)| end),
        message: diagnostic.concise_message().to_string(),
        fixable: diagnostic.fix().is_some(),
        repair: repair(diagnostic, context),
    }
}
