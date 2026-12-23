use rustc_hash::FxHashMap;

use super::KeptLines;
use crate::annotator::TokenAnnotator;
use crate::line::{Line, LineType, RunLine, ScopeType};
use crate::style::FormatStyle;
use crate::token::Arenas;

struct Known {
    shape: usize,
    line_type: LineType,
    before: Vec<ScopeType>,
    after: Vec<ScopeType>,
}

pub struct Reuse {
    kept: KeptLines,
    known: FxHashMap<usize, Known>,
    style: Option<FormatStyle>,
}

impl Reuse {
    pub fn new(kept: KeptLines) -> Self {
        Self {
            kept,
            known: FxHashMap::default(),
            style: None,
        }
    }

    fn forget(&mut self, line: Line<'_>) {
        self.known.remove(&std::ptr::from_ref(line.first).addr());
        for child in line.children.borrow().iter() {
            self.forget(child);
        }
    }

    pub fn start_run(&mut self, style: &FormatStyle) {
        if self.style.as_ref() != Some(style) {
            self.known.clear();
            self.style = Some(style.clone());
        }
    }

    pub fn annotate<'a>(
        &mut self,
        arenas: &'a Arenas<'a>,
        run_line: &RunLine<'a>,
        annotator: &mut TokenAnnotator<'_>,
    ) -> Line<'a> {
        if let Some(first) = run_line.first_token_address()
            && let Some(known) = self.known.get(&first)
            && known.shape == run_line.shape()
            && known.before == annotator.scopes
            && let Some(line) = run_line.kept(self.kept == KeptLines::Finished)
        {
            line.line_type.set(known.line_type);
            annotator.scopes.clone_from(&known.after);
            annotator.macro_body_scopes.clear();
            return line;
        }
        let line = run_line.annotated(arenas);
        if self.kept == KeptLines::None
            || line.in_macro_body.get()
            || line.contains_macro_call.get()
            || !line.children.borrow().is_empty()
        {
            self.forget(line);
            annotator.annotate(line);
            return line;
        }
        let before = annotator.scopes.clone();
        annotator.annotate(line);
        self.known.insert(
            std::ptr::from_ref(line.first).addr(),
            Known {
                shape: run_line.shape(),
                line_type: line.line_type.get(),
                before,
                after: annotator.scopes.clone(),
            },
        );
        line
    }
}
