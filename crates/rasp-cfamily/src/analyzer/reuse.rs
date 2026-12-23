use rustc_hash::FxHashMap;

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

#[derive(Default)]
pub struct Reuse {
    known: FxHashMap<usize, Known>,
    style: Option<FormatStyle>,
}

impl Reuse {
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
        let first = run_line.first_token_address();
        if let Some(known) = self.known.get(&first)
            && known.shape == run_line.shape()
            && known.before == annotator.scopes
            && let Some(line) = run_line.finished()
        {
            line.line_type.set(known.line_type);
            annotator.scopes.clone_from(&known.after);
            annotator.macro_body_scopes.clear();
            return line;
        }
        let line = run_line.annotated(arenas);
        if line.in_macro_body.get()
            || line.contains_macro_call.get()
            || !line.children.borrow().is_empty()
        {
            self.known.remove(&first);
            annotator.annotate(line);
            return line;
        }
        let before = annotator.scopes.clone();
        annotator.annotate(line);
        self.known.insert(
            first,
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
