/*! Formatting of unwrapped lines, ported from `clang/lib/Format/UnwrappedLineFormatter.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

mod joiner;
mod levels;
mod solver;

use rustc_hash::FxHashMap;

use crate::budget::{self, is_spent, is_too_deep_to_lay_out};
use crate::indenter::ContinuationIndenter;
use crate::kinds::{Kind, Pp, TT};
use crate::line::{AnnotatedLine, Line, LineType};
use crate::state::{LineState, ParenState};
use crate::style::{
    EmptyLineAfterAccessModifierStyle, EmptyLineBeforeAccessModifierStyle, FormatStyle,
    PPDirectiveIndentStyle, WrapNamespaceBodyWithEmptyLinesStyle,
};
use crate::token::{BlockKind, MacroRole, OptTok, Tok};
use crate::whitespace::WhitespaceManager;
use joiner::LineJoiner;
use levels::{LevelIndentTracker, MAX_LEVEL};
use solver::Search;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormattingAttemptStatus {
    pub format_complete: bool,
    pub line: u32,
    pub level_overflow: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineStrategy {
    KeepBreaks,
    SingleLine,
    Optimize,
}

const BYTES_PER_PENALTY: usize = 4 * size_of::<((usize, usize, u32), u32)>();

pub struct UnwrappedLineFormatter<'a, 's> {
    pub indenter: &'s ContinuationIndenter<'a, 's>,
    pub whitespaces: &'s WhitespaceManager<'a, 's>,
    pub style: &'s FormatStyle,
    pub code: &'a str,
    status: FormattingAttemptStatus,
    penalty_cache: FxHashMap<(usize, usize, u32), u32>,
    spare_stacks: Vec<Vec<ParenState<'a>>>,
    search: Search<'a>,
    needs_penalty: bool,
}

impl Drop for UnwrappedLineFormatter<'_, '_> {
    fn drop(&mut self) {
        self.release_memory();
    }
}

impl<'a, 's> UnwrappedLineFormatter<'a, 's> {
    pub fn new(
        indenter: &'s ContinuationIndenter<'a, 's>,
        whitespaces: &'s WhitespaceManager<'a, 's>,
        style: &'s FormatStyle,
        code: &'a str,
        needs_penalty: bool,
    ) -> Self {
        Self {
            indenter,
            whitespaces,
            style,
            code,
            status: FormattingAttemptStatus {
                format_complete: true,
                line: 0,
                level_overflow: false,
            },
            penalty_cache: FxHashMap::default(),
            spare_stacks: Vec::new(),
            search: Search::default(),
            needs_penalty,
        }
    }

    pub fn status(&self) -> FormattingAttemptStatus {
        self.status
    }

    pub fn format(
        &mut self,
        lines: &[Line<'a>],
        dry_run: bool,
        additional_indent: i32,
        fix_bad_indentation: bool,
        first_start_column: u32,
        next_start_column: u32,
        last_start_column: u32,
    ) -> u32 {
        let Some(first) = lines.first() else {
            return 0;
        };
        let cache_key = (
            std::ptr::from_ref(*first).addr(),
            lines.len(),
            additional_indent.cast_unsigned(),
        );
        if dry_run && let Some(penalty) = self.penalty_cache.get(&cache_key) {
            return *penalty;
        }

        let style = self.style;
        let mut joiner = LineJoiner::new(style, lines);
        let mut penalty = 0_u32;
        let mut tracker =
            LevelIndentTracker::new(style, first.level.get(), additional_indent.cast_unsigned());
        let mut previous_previous_line: Option<Line<'a>> = None;
        let mut previous_line: Option<Line<'a>> = None;
        let mut range_min_level = u32::MAX;
        let mut is_first_line = true;
        let mut current = joiner.next_merged_line(dry_run, &mut tracker);
        while let Some(line) = current.filter(|_| !is_spent()) {
            let next_line;
            let indent = tracker.indent();
            let level = line.level.get();
            let previous_r_brace =
                previous_line.is_some_and(|previous| previous.starts_with((Kind::RBrace,)));
            let continue_formatting = level > range_min_level
                || (level == range_min_level
                    && !previous_r_brace
                    && !line.starts_with((TT::NamespaceRBrace,)));
            let fix_indentation = (fix_bad_indentation || continue_formatting)
                && indent != line.first.original_column.get();
            let should_format = line.affected.get() || fix_indentation;
            let is_invalid = line.is(LineType::Invalid) || level > MAX_LEVEL;
            if should_format && is_invalid {
                self.status = FormattingAttemptStatus {
                    format_complete: false,
                    line: line_number(self.code, line.first.loc.get()),
                    level_overflow: self.status.level_overflow || level > MAX_LEVEL,
                };
            }

            if should_format && !is_invalid {
                if !dry_run {
                    let newline_indent = if line.first.is(Kind::Eof) {
                        last_start_column
                    } else {
                        next_start_column.wrapping_add(indent)
                    };
                    self.format_first_token(
                        line,
                        previous_line,
                        previous_previous_line,
                        lines,
                        indent,
                        newline_indent,
                    );
                }

                next_line = joiner.next_merged_line(dry_run, &mut tracker);
                let column_limit = self.column_limit(line.in_pp_directive.get(), next_line);
                let fits_into_one_line = !line.contains_macro_call.get()
                    && (line.last().total_length.get().wrapping_add(indent) <= column_limit
                        || line.is(LineType::ImportStatement));
                let strategy = if style.column_limit == 0 {
                    LineStrategy::KeepBreaks
                } else if fits_into_one_line {
                    LineStrategy::SingleLine
                } else {
                    LineStrategy::Optimize
                };
                if dry_run || self.needs_penalty || !is_finished(line) {
                    penalty = penalty.wrapping_add(self.format_line(
                        strategy,
                        line,
                        next_start_column.wrapping_add(indent),
                        if is_first_line { first_start_column } else { 0 },
                        dry_run,
                    ));
                }
                range_min_level = range_min_level.min(level);
            } else {
                if line.children_affected.get() {
                    let mut tok = Some(line.first);
                    while let Some(current) = tok {
                        let children = current.children.borrow();
                        if !children.is_empty() {
                            self.format(&children, dry_run, 0, false, 0, 0, 0);
                        }
                        tok = current.nxt();
                    }
                }

                let starts_new_line =
                    line.first.newlines_before.get() > 0 || line.first.is_first.get();
                if starts_new_line {
                    tracker.adjust_to_unmodified_line(line);
                }
                if !dry_run {
                    let reformat_leading_whitespace = starts_new_line
                        && (previous_line.is_some_and(|previous| previous.affected.get())
                            || line.leading_empty_lines_affected.get());
                    if reformat_leading_whitespace {
                        let column = line.first.original_column.get();
                        self.format_first_token(
                            line,
                            previous_line,
                            previous_previous_line,
                            lines,
                            column,
                            column,
                        );
                    } else {
                        self.whitespaces
                            .add_untouchable_token(line.first, line.in_pp_directive.get());
                    }
                    let mut tok = line.first.nxt();
                    while let Some(current) = tok {
                        self.whitespaces
                            .add_untouchable_token(current, line.in_pp_directive.get());
                        tok = current.nxt();
                    }
                }
                next_line = joiner.next_merged_line(dry_run, &mut tracker);
                range_min_level = u32::MAX;
            }
            if !dry_run {
                mark_finalized(line.first);
            }
            previous_previous_line = previous_line;
            previous_line = Some(line);
            current = next_line;
            is_first_line = false;
        }
        if self.penalty_cache.insert(cache_key, penalty).is_none() {
            budget::reserve(BYTES_PER_PENALTY);
        }
        penalty
    }

    fn format_line(
        &mut self,
        strategy: LineStrategy,
        line: Line<'a>,
        first_indent: u32,
        first_start_column: u32,
        dry_run: bool,
    ) -> u32 {
        match strategy {
            LineStrategy::KeepBreaks => {
                let mut state =
                    self.indenter
                        .get_initial_state(first_indent, first_start_column, line, false);
                while let Some(next) = state.next_token {
                    let newline = self.indenter.must_break(&state)
                        || (self.indenter.can_break(&state) && next.newlines_before.get() > 0);
                    let mut penalty = 0;
                    self.format_children(strategy, &mut state, newline, false, &mut penalty);
                    self.indenter
                        .add_token_to_state(&mut state, newline, false, 0);
                }
                0
            }
            LineStrategy::SingleLine => {
                if !dry_run
                    && !self.needs_penalty
                    && self
                        .indenter
                        .put_on_one_line(line, first_indent, first_start_column)
                {
                    return 0;
                }
                let mut penalty = 0;
                let mut state = self.indenter.get_initial_state(
                    first_indent,
                    first_start_column,
                    line,
                    dry_run,
                );
                while let Some(next) = state.next_token {
                    self.format_children(strategy, &mut state, false, dry_run, &mut penalty);
                    self.indenter.add_token_to_state(
                        &mut state,
                        next.must_break_before.get(),
                        dry_run,
                        0,
                    );
                }
                penalty
            }
            LineStrategy::Optimize => {
                let mut state = self.indenter.get_initial_state(
                    first_indent,
                    first_start_column,
                    line,
                    dry_run,
                );
                if state.line.is(LineType::ObjCMethodDecl) {
                    state.top_mut().break_before_parameter = true;
                }
                self.analyze_solution_space(state, dry_run)
            }
        }
    }

    fn format_children(
        &mut self,
        strategy: LineStrategy,
        state: &mut LineState<'a>,
        new_line: bool,
        dry_run: bool,
        penalty: &mut u32,
    ) -> bool {
        if is_too_deep_to_lay_out() {
            return true;
        }
        let Some(next) = state.next_token else {
            return true;
        };
        let Some(previous) = next.prev() else {
            return true;
        };
        let children = previous.children.borrow();
        let Some(child) = children.first().copied() else {
            return true;
        };
        let l_brace = next.previous_non_comment();
        let has_l_brace = l_brace.is(Kind::LBrace) && l_brace.is(BlockKind::Block);
        if !has_l_brace && !l_brace.is_some_and(|l_brace| l_brace.macro_parent.get()) {
            return true;
        }

        if new_line || previous.macro_parent.get() {
            let child_indent = child.level.get().wrapping_mul(self.style.indent_width);
            let additional_indent = state
                .top()
                .indent
                .total
                .wrapping_sub(child_indent)
                .cast_signed();
            *penalty = penalty.wrapping_add(self.format(
                &children,
                dry_run,
                additional_indent,
                true,
                0,
                0,
                0,
            ));
            return true;
        }

        if child.first.must_break_before.get()
            || previous.is(Kind::Comment)
            || children.len() > 1
            || child.last().is_trailing_comment()
        {
            return false;
        }

        let total_length = child.last().total_length.get();
        if self.style.column_limit > 0
            && total_length.wrapping_add(state.column).wrapping_add(2) > self.style.column_limit
        {
            return false;
        }

        if !dry_run {
            self.whitespaces.replace_whitespace(
                child.first,
                0,
                1,
                state.column,
                None,
                state.line.in_pp_directive.get(),
                0,
            );
        }
        *penalty = penalty.wrapping_add(self.format_line(
            strategy,
            child,
            state.column.wrapping_add(1),
            0,
            dry_run,
        ));
        if !dry_run {
            mark_finalized(child.first);
        }
        state.column = state
            .column
            .wrapping_add(1)
            .wrapping_add(child.last().total_length.get());
        true
    }

    fn format_first_token(
        &self,
        line: Line<'a>,
        previous_line: Option<Line<'a>>,
        previous_previous_line: Option<Line<'a>>,
        lines: &[Line<'a>],
        indent: u32,
        newline_indent: u32,
    ) {
        let style = self.style;
        let root = line.first;
        if root.is(Kind::Eof) {
            let limit = if style.keep_empty_lines.at_end_of_file {
                style.max_empty_lines_to_keep.wrapping_add(1)
            } else {
                1
            };
            let newlines = root.newlines_before.get().min(limit);
            let token_indent = if newlines == 0 { 0 } else { newline_indent };
            self.whitespaces.replace_whitespace(
                root,
                newlines,
                token_indent,
                token_indent,
                None,
                false,
                0,
            );
            return;
        }

        let newlines = root.newlines.get().unwrap_or_else(|| {
            let newlines =
                compute_newlines(line, previous_line, previous_previous_line, lines, style);
            root.newlines.set(Some(newlines));
            newlines
        });

        let mut indent = indent;
        if newlines > 0 {
            indent = newline_indent;
        }
        if matches!(
            style.indent_pp_directives,
            PPDirectiveIndentStyle::None | PPDirectiveIndentStyle::AfterHash
        ) && matches!(
            line.line_type.get(),
            LineType::PreprocessorDirective | LineType::ImportStatement
        ) {
            indent = 0;
        }
        self.whitespaces.replace_whitespace(
            root,
            newlines,
            indent,
            indent,
            None,
            line.in_pp_directive.get() && !root.has_unescaped_newline.get(),
            0,
        );
    }

    fn column_limit(&self, in_pp_directive: bool, next_line: Option<Line<'a>>) -> u32 {
        let continues_pp_directive = in_pp_directive
            && next_line.is_none_or(|next| {
                next.in_pp_directive.get() && !next.first.has_unescaped_newline.get()
            });
        self.style
            .column_limit
            .wrapping_sub(if continues_pp_directive { 2 } else { 0 })
    }
}

fn line_number(code: &str, offset: u32) -> u32 {
    let text = code
        .as_bytes()
        .get(..offset as usize)
        .unwrap_or(code.as_bytes());
    let mut number = 1;
    let mut previous = 0;
    for byte in text {
        if *byte == b'\r' || (*byte == b'\n' && previous != b'\r') {
            number += 1;
        }
        previous = *byte;
    }
    number
}

fn is_finished(line: Line<'_>) -> bool {
    std::iter::successors(Some(line.first), |tok| tok.nxt())
        .all(|tok| tok.finalized.get() && tok.children.borrow().is_empty())
}

fn mark_finalized(tok: Tok<'_>) {
    let mut first = tok;
    if tok.is(Kind::Hash)
        && tok.prev().is_none()
        && let Some(next) = tok.nxt()
        && next.is_one_of((
            Pp::If,
            Pp::Ifdef,
            Pp::Ifndef,
            Pp::Elif,
            Pp::Elifdef,
            Pp::Elifndef,
            Pp::Else,
            Pp::Endif,
        ))
    {
        first = next;
    }
    let mut current = Some(first);
    while let Some(tok) = current {
        current = tok.nxt();
        if let Some(ctx) = tok.macro_ctx.borrow_mut().as_mut()
            && ctx.role == MacroRole::ExpandedArg
        {
            ctx.role = MacroRole::UnexpandedArg;
            tok.spaces_required_before.set(0);
            if !tok.must_break_before_finalized.get() {
                tok.must_break_before.set(false);
            }
        } else {
            tok.finalized.set(true);
        }
    }
}

fn starts_extern_c_block(line: Line<'_>) -> bool {
    let next = line.first.next_non_comment();
    line.starts_with((Kind::KwExtern,))
        && next.is_some_and(|next| {
            next.is_string_literal() && next.next_non_comment().is(Kind::LBrace)
        })
}

fn closed_namespace_token<'a>(line: Line<'a>, lines: &[Line<'a>]) -> Option<Tok<'a>> {
    if !line.affected.get() || line.in_pp_directive.get() || !line.starts_with((Kind::RBrace,)) {
        return None;
    }
    let start = line.matching_opening_block_line_index.get()?;
    let mut tok = lines.get(start)?.first;
    if tok.is(Kind::LBrace)
        && let Some(before) = start.checked_sub(1).and_then(|before| lines.get(before))
    {
        tok = before.first;
        if before.ends_with((Kind::Semi,)) {
            return None;
        }
    }
    tok.namespace_token()
}

fn is_clang_format_on(comment: &str) -> bool {
    comment == "/* clang-format on */"
        || comment
            .strip_prefix("// clang-format on")
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
}

fn compute_newlines<'a>(
    line: Line<'a>,
    previous_line: Option<Line<'a>>,
    previous_previous_line: Option<Line<'a>>,
    lines: &[Line<'a>],
    style: &FormatStyle,
) -> u32 {
    let root = line.first;
    let newlines_before = root.newlines_before.get();
    if is_clang_format_on(root.text.get()) {
        return newlines_before;
    }
    let mut newlines = newlines_before.min(style.max_empty_lines_to_keep.wrapping_add(1));
    if root.is(Kind::RBrace)
        && root
            .nxt()
            .is_none_or(|next| next.is(Kind::Semi) && next.nxt().is_none())
        && closed_namespace_token(line, lines).is_none()
    {
        newlines = newlines.min(1);
    }
    if previous_line.is_none() && line.level.get() > 0 {
        newlines = newlines.min(1);
    }
    if newlines == 0 && !root.is_first.get() {
        newlines = 1;
    }
    if root.is_first.get()
        && (!style.keep_empty_lines.at_start_of_file || !root.has_unescaped_newline.get())
    {
        newlines = 0;
    }

    if !style.keep_empty_lines.at_start_of_block
        && let Some(previous) = previous_line
        && previous.last().is(Kind::LBrace)
        && !previous.starts_with_namespace()
        && !(previous_previous_line.is_some_and(AnnotatedLine::starts_with_namespace)
            && previous.starts_with((Kind::LBrace,)))
        && !starts_extern_c_block(previous)
    {
        newlines = 1;
    }

    let wrap = style.wrap_namespace_body_with_empty_lines;
    if wrap != WrapNamespaceBodyWithEmptyLinesStyle::Leave {
        if previous_line.is_some_and(|line| line.ends_with((TT::NamespaceLBrace,))) {
            if wrap == WrapNamespaceBodyWithEmptyLinesStyle::Never {
                newlines = 1;
            } else if !line.starts_with_namespace() {
                newlines = newlines.max(2);
            }
        }
        if line.starts_with((TT::NamespaceRBrace,)) {
            if wrap == WrapNamespaceBodyWithEmptyLinesStyle::Never {
                newlines = 1;
            } else if !previous_line.is_some_and(|line| line.starts_with((TT::NamespaceRBrace,))) {
                newlines = newlines.max(2);
            }
        }
    }

    let Some(previous) = previous_line else {
        return newlines;
    };

    if root.is_access_specifier(true) {
        match style.empty_line_before_access_modifier {
            EmptyLineBeforeAccessModifierStyle::Never => newlines = newlines.min(1),
            EmptyLineBeforeAccessModifierStyle::Leave => newlines = newlines_before.max(1),
            EmptyLineBeforeAccessModifierStyle::LogicalBlock => {
                if previous.last().is_one_of((Kind::Semi, Kind::RBrace)) && newlines <= 1 {
                    newlines = 2;
                }
                if previous.first.is_access_specifier(true) {
                    newlines = 1;
                }
            }
            EmptyLineBeforeAccessModifierStyle::Always => {
                if previous.last_non_comment().is_none_or_not(Kind::LBrace) && newlines <= 1 {
                    newlines = 2;
                }
            }
        }
    }

    if previous.first.is_access_specifier(true)
        && (!previous.in_pp_directive.get() || !root.has_unescaped_newline.get())
        && !root.is_access_specifier(true)
    {
        match style.empty_line_after_access_modifier {
            EmptyLineAfterAccessModifierStyle::Never => newlines = 1,
            EmptyLineAfterAccessModifierStyle::Leave => newlines = newlines.max(1),
            EmptyLineAfterAccessModifierStyle::Always => {
                newlines = if root.is(Kind::RBrace) {
                    1
                } else {
                    newlines.max(2)
                };
            }
        }
    }

    newlines
}
