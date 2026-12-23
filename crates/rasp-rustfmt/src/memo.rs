/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::{Discriminant, discriminant};

use rustc_hash::FxBuildHasher;

use crate::bug;
use crate::expr::ExprType;
use crate::rewrite::{RewriteContext, RewriteResult};
use crate::shape::Shape;
use crate::syntax::ast::{Expr, ExprKind};
use crate::syntax::span::Span;

const MIN_WORK: usize = 1 << 9;

#[derive(PartialEq, Eq, Hash)]
struct Key {
    span: Span,
    kind: Discriminant<ExprKind>,
    attributes: usize,
    is_statement: bool,
    width: usize,
    block_indent: usize,
    alignment: usize,
    offset: usize,
    flags: [bool; 6],
    skipped_names: (usize, usize),
}

struct Entry {
    result: RewriteResult,
    inside_macro: bool,
    macro_rewrite_failure: bool,
}

#[derive(Default)]
pub(crate) struct Memo(RefCell<HashMap<Key, Entry, FxBuildHasher>>);

impl Memo {
    pub(crate) fn rewrite(
        &self,
        expr: &Expr,
        expr_type: ExprType,
        context: &RewriteContext<'_>,
        shape: Shape,
        rewrite: impl FnOnce() -> RewriteResult,
    ) -> RewriteResult {
        let key = Key {
            span: expr.span,
            kind: discriminant(&expr.kind),
            attributes: expr.attrs.len(),
            is_statement: expr_type == ExprType::Statement,
            width: shape.width,
            block_indent: shape.indent.block_indent,
            alignment: shape.indent.alignment,
            offset: shape.offset,
            flags: [
                context.inside_macro(),
                context.use_block.get(),
                context.is_if_else_block(),
                context.is_loop_block(),
                context.force_one_line_chain.get(),
                context.macro_rewrite_failure.get(),
            ],
            skipped_names: context.skip_context.size(),
        };
        if let Some(entry) = self.0.borrow().get(&key) {
            _ = context.inside_macro.replace(entry.inside_macro);
            _ = context
                .macro_rewrite_failure
                .replace(entry.macro_rewrite_failure);
            return entry.result.clone();
        }
        let effects = || (context.skipped_range.borrow().len(), context.report.state());
        let before = (effects(), bug::work_left());
        let result = rewrite();
        if before.0 == effects() && before.1.saturating_sub(bug::work_left()) > MIN_WORK {
            _ = self.0.borrow_mut().insert(
                key,
                Entry {
                    result: result.clone(),
                    inside_macro: context.inside_macro(),
                    macro_rewrite_failure: context.macro_rewrite_failure.get(),
                },
            );
        }
        result
    }
}
