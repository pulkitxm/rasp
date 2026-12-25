/*! Ported from `src/tools/rustfmt/src/rewrite.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::syntax::span::Span;

use crate::config::{Config, IndentStyle};
use crate::formatting::FormatReport;
use crate::memo::Memo;
use crate::shape::Shape;
use crate::skip::SkipContext;
use crate::source_map::SnippetProvider;

pub(crate) type RewriteResult = Result<String, RewriteError>;
pub(crate) trait Rewrite {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String>;

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        self.rewrite(context, shape).unknown_error()
    }
}

impl<T: Rewrite> Rewrite for Box<T> {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        (**self).rewrite(context, shape)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MacroErrorKind {
    ParseFailure,
    ReplaceMacroVariable,
    Unknown,
}

#[derive(Clone, Debug)]
#[expect(
    dead_code,
    reason = "only the kind of the error decides how code is laid out"
)]
pub(crate) enum RewriteError {
    SkipFormatting,

    ExceedsMaxWidth { configured_width: usize, span: Span },

    MacroFailure { kind: MacroErrorKind, span: Span },

    Unknown,
}

pub(crate) struct ExceedsMaxWidthError {
    pub configured_width: usize,
    pub span: Span,
}

impl From<ExceedsMaxWidthError> for RewriteError {
    fn from(error: ExceedsMaxWidthError) -> Self {
        RewriteError::ExceedsMaxWidth {
            configured_width: error.configured_width,
            span: error.span,
        }
    }
}

pub(crate) trait RewriteErrorExt<T> {
    fn max_width_error(self, width: usize, span: Span) -> Result<T, RewriteError>;
    fn macro_error(self, kind: MacroErrorKind, span: Span) -> Result<T, RewriteError>;
    fn unknown_error(self) -> Result<T, RewriteError>;
}

impl<T> RewriteErrorExt<T> for Option<T> {
    fn max_width_error(self, width: usize, span: Span) -> Result<T, RewriteError> {
        self.ok_or(RewriteError::ExceedsMaxWidth {
            configured_width: width,
            span,
        })
    }

    fn macro_error(self, kind: MacroErrorKind, span: Span) -> Result<T, RewriteError> {
        self.ok_or(RewriteError::MacroFailure { kind, span })
    }

    fn unknown_error(self) -> Result<T, RewriteError> {
        self.ok_or(RewriteError::Unknown)
    }
}

#[derive(Clone)]
pub(crate) struct RewriteContext<'a> {
    pub(crate) config: &'a Config,
    pub(crate) inside_macro: Rc<Cell<bool>>,
    pub(crate) use_block: Cell<bool>,
    pub(crate) is_if_else_block: Cell<bool>,
    pub(crate) is_loop_block: Cell<bool>,
    pub(crate) force_one_line_chain: Cell<bool>,
    pub(crate) snippet_provider: &'a SnippetProvider,
    pub(crate) macro_rewrite_failure: Cell<bool>,
    pub(crate) is_macro_def: bool,
    pub(crate) report: FormatReport,
    pub(crate) skip_context: SkipContext,
    pub(crate) skipped_range: Rc<RefCell<Vec<(usize, usize)>>>,
    pub(crate) memo: Rc<Memo>,
}

pub(crate) struct InsideMacroGuard {
    is_nested_macro_context: bool,
    inside_macro_ref: Rc<Cell<bool>>,
}

impl InsideMacroGuard {
    pub(crate) fn is_nested(&self) -> bool {
        self.is_nested_macro_context
    }
}

impl Drop for InsideMacroGuard {
    fn drop(&mut self) {
        self.inside_macro_ref.replace(self.is_nested_macro_context);
    }
}

impl RewriteContext<'_> {
    #[track_caller]
    pub(crate) fn snippet(&self, span: Span) -> &str {
        self.snippet_provider.span_to_snippet(span)
    }

    pub(crate) fn use_block_indent(&self) -> bool {
        self.config.indent_style() == IndentStyle::Block || self.use_block.get()
    }

    pub(crate) fn budget(&self, used_width: usize) -> usize {
        self.config.max_width().saturating_sub(used_width)
    }

    pub(crate) fn inside_macro(&self) -> bool {
        self.inside_macro.get()
    }

    pub(crate) fn enter_macro(&self) -> InsideMacroGuard {
        let is_nested_macro_context = self.inside_macro.replace(true);
        InsideMacroGuard {
            is_nested_macro_context,
            inside_macro_ref: self.inside_macro.clone(),
        }
    }

    pub(crate) fn leave_macro(&self) {
        self.inside_macro.replace(false);
    }

    pub(crate) fn is_if_else_block(&self) -> bool {
        self.is_if_else_block.get()
    }

    pub(crate) fn is_loop_block(&self) -> bool {
        self.is_loop_block.get()
    }
}
