/*! Merging of short lines, ported from `clang/lib/Format/UnwrappedLineFormatter.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use super::levels::LevelIndentTracker;
use super::starts_extern_c_block;
use crate::kinds::{Kind, Kw, ObjC, TT};
use crate::line::{Line, LineType};
use crate::numbers::saturate;
use crate::style::{
    BraceBreakingStyle, BraceWrappingAfterControlStatementStyle, FormatStyle, ShortBlockStyle,
    ShortIfStyle, ShortRecordStyle, SpaceInEmptyBracesStyle,
};
use crate::token::{BlockKind, OptTok, Tok};

pub(super) struct LineJoiner<'a, 'l, 's> {
    style: &'s FormatStyle,
    lines: &'l [Line<'a>],
    next: usize,
}

fn is_record_l_brace(tok: Tok<'_>) -> bool {
    tok.is_one_of((
        TT::ClassLBrace,
        TT::EnumLBrace,
        TT::RecordLBrace,
        TT::StructLBrace,
        TT::UnionLBrace,
    ))
}

fn is_wrappable_record_l_brace(tok: Tok<'_>) -> bool {
    tok.is_one_of((TT::ClassLBrace, TT::StructLBrace, TT::UnionLBrace))
}

fn namespace_text(line: Line<'_>) -> &str {
    line.first
        .namespace_token()
        .map_or("", |tok| tok.text.get())
}

fn is_control_statement(line: Line<'_>) -> bool {
    line.first.is_one_of((
        Kind::KwIf,
        Kind::KwElse,
        Kind::KwWhile,
        Kind::KwDo,
        Kind::KwFor,
        TT::ForEachMacro,
    ))
}

fn starts_loop(line: Line<'_>) -> bool {
    line.first
        .is_one_of((Kind::KwWhile, Kind::KwDo, Kind::KwFor, TT::ForEachMacro))
}

fn is_else_line(line: Line<'_>) -> bool {
    line.first.is(Kind::KwElse)
        || (line.first.is(Kind::RBrace) && line.first.nxt().is(Kind::KwElse))
}

fn contains_must_break(line: Line<'_>) -> bool {
    let mut current = line.first.nxt();
    while let Some(tok) = current {
        if tok.must_break_before.get() {
            return true;
        }
        current = tok.nxt();
    }
    false
}

fn contains_plain_brace(first: Tok<'_>) -> bool {
    let mut current = Some(first);
    while let Some(tok) = current {
        if tok.is(Kind::LBrace) && tok.is_not(BlockKind::BracedInit) {
            return true;
        }
        if tok.is(Kind::RBrace) && tok.matching().is_none_or_not(BlockKind::BracedInit) {
            return true;
        }
        current = tok.nxt();
    }
    false
}

fn join<'a>(first: Line<'a>, second: Line<'a>) {
    if second.affected.get() || second.leading_empty_lines_affected.get() {
        first.affected.set(true);
    }
    let last = first.last();
    last.next.set(Some(second.first));
    second.first.previous.set(Some(last));
    second.first.can_break_before.set(true);
    let length = last
        .total_length
        .get()
        .wrapping_add(second.first.spaces_required_before.get());
    let mut current = Some(second.first);
    while let Some(tok) = current {
        tok.total_length
            .set(tok.total_length.get().wrapping_add(length));
        first.last.set(tok);
        current = tok.nxt();
    }
}

impl<'a, 'l, 's> LineJoiner<'a, 'l, 's> {
    pub(super) fn new(style: &'s FormatStyle, lines: &'l [Line<'a>]) -> Self {
        Self {
            style,
            lines,
            next: 0,
        }
    }

    pub(super) fn next_merged_line(
        &mut self,
        dry_run: bool,
        tracker: &mut LevelIndentTracker<'_>,
    ) -> Option<Line<'a>> {
        let current = self.line(self.next)?;
        tracker.next_line(current);
        let mut merged_lines = self.fit_multiple_lines(tracker, self.next);
        let following = self.next + 1;
        if merged_lines > 0
            && self.style.column_limit == 0
            && self
                .lines
                .iter()
                .skip(following)
                .take(merged_lines)
                .any(|line| line.first.newlines_before.get() > 0)
        {
            merged_lines = 0;
        }
        if !dry_run {
            for line in self.lines.iter().skip(following).take(merged_lines) {
                join(current, line);
            }
        }
        self.next = following + merged_lines;
        Some(current)
    }

    fn line(&self, index: usize) -> Option<Line<'a>> {
        self.lines.get(index).copied()
    }

    fn starts_with_r_brace(&self, index: usize) -> bool {
        self.line(index)
            .is_some_and(|line| line.first.is(Kind::RBrace))
    }

    fn starts_with_other(&self, index: usize) -> bool {
        self.line(index)
            .is_some_and(|line| line.first.is_not(Kind::RBrace))
    }

    fn matching_namespace_token(&self, line: Line<'a>) -> Option<Tok<'a>> {
        if !line.starts_with((Kind::RBrace,)) {
            return None;
        }
        let start = line.matching_opening_block_line_index.get()?;
        self.line(start)?.first.namespace_token()
    }

    fn fit_multiple_lines(&self, tracker: &mut LevelIndentTracker<'_>, index: usize) -> usize {
        let style = self.style;
        let (Some(line), Some(next_line)) = (self.line(index), self.line(index + 1)) else {
            return 0;
        };
        if line.last().is(TT::LineComment) {
            return 0;
        }
        if next_line.is(LineType::Invalid) || next_line.first.must_break_before.get() {
            return 0;
        }
        if line.in_pp_directive.get()
            && (!next_line.in_pp_directive.get() || next_line.first.has_unescaped_newline.get())
        {
            return 0;
        }

        let indent = tracker.indent();
        if style.column_limit > 0 && indent > style.column_limit {
            return 0;
        }
        let limit = if style.column_limit == 0 {
            u32::MAX
        } else {
            style.column_limit - indent
        };
        let limit = limit.saturating_sub(line.last().total_length.get());

        if line.last().is(TT::FunctionLBrace) && line.first.same(line.last()) {
            let is_empty_body = next_line.first.is(Kind::RBrace);
            if (is_empty_body && !style.brace_wrapping.split_empty_function)
                || (!is_empty_body
                    && style.allow_short_blocks_on_a_single_line == ShortBlockStyle::Always)
            {
                return self.merge_simple_block(index, limit);
            }
        }

        if is_wrappable_record_l_brace(next_line.first) {
            let merged_lines = self.merge_record(index, limit);
            if merged_lines > 0 {
                return merged_lines;
            }
        }

        let previous_line = index.checked_sub(1).and_then(|index| self.line(index));

        if let Some(previous_line) = previous_line
            && line.last().is(Kind::LBrace)
            && line.first.same(line.last())
        {
            let is_empty_block = next_line.first.is(Kind::RBrace);
            let mut tok = previous_line.first_non_comment();
            if tok.is_some_and(|tok| tok.namespace_token().is_some()) {
                return if !style.brace_wrapping.split_empty_namespace && is_empty_block {
                    self.merge_simple_block(index, limit)
                } else {
                    0
                };
            }
            if let Some(current) = tok
                && current.is(Kind::KwTypedef)
            {
                tok = current.next_non_comment();
            }
            if tok.is((Kind::KwClass, Kind::KwStruct, Kind::KwUnion)) {
                return self.merge_record(index, limit);
            }
            if tok.is((Kind::KwExtern, Kw::Interface)) {
                return if !style.brace_wrapping.split_empty_record && is_empty_block {
                    self.merge_simple_block(index, limit)
                } else {
                    0
                };
            }
            if tok.is(Kind::KwTemplate) && style.brace_wrapping.split_empty_record && is_empty_block
            {
                return 0;
            }
        }

        let merge_short_functions = self.should_merge_short_functions(index, line, next_line);

        let Some(first_non_comment) = line.first_non_comment() else {
            return 0;
        };

        if style.allow_short_namespaces_on_a_single_line && line.first.is(Kind::KwNamespace) {
            let merged_lines = self.merge_namespace(index, limit);
            if merged_lines > 0 {
                return merged_lines;
            }
        }

        if style.compact_namespaces {
            if let Some(namespace) = line.first.namespace_token() {
                return self.compact_opening_namespaces(index, line, namespace, limit);
            }
            if let Some(namespace) = self.matching_namespace_token(line) {
                return self.compact_closing_namespaces(tracker, index, line, namespace);
            }
        }

        let Some(last_non_comment) = line.last_non_comment() else {
            return 0;
        };

        if last_non_comment.is(TT::FunctionLBrace) && !line.first.same(last_non_comment) {
            return if merge_short_functions {
                self.merge_simple_block(index, limit)
            } else {
                0
            };
        }

        if line.last().is(Kind::LBrace)
            && !first_non_comment.same(line.last())
            && (first_non_comment.is_one_of((
                Kind::KwIf,
                Kind::KwWhile,
                Kind::KwFor,
                TT::ForEachMacro,
            )) || line.starts_with_export_block())
        {
            return if style.allow_short_blocks_on_a_single_line == ShortBlockStyle::Never {
                0
            } else {
                self.merge_simple_block(index, limit)
            };
        }
        if next_line.first.is(TT::ControlStatementLBrace) {
            return if style.brace_wrapping.after_control_statement
                == BraceWrappingAfterControlStatementStyle::Always
            {
                self.merge_simple_block(index, limit)
            } else {
                0
            };
        }
        if let Some(previous_line) = previous_line
            && line.first.is(Kind::LBrace)
        {
            match previous_line.first.kind.get() {
                Kind::At
                    if previous_line
                        .first
                        .nxt()
                        .is((ObjC::Autoreleasepool, ObjC::Synchronized)) =>
                {
                    return 0;
                }
                Kind::KwCase | Kind::KwDefault => return 0,
                _ => {}
            }
        }

        if let Some(previous_line) = previous_line
            && style.brace_wrapping.split_empty_record
            && line.last().is(Kind::LBrace)
            && let Some(previous) = previous_line.last_non_comment()
        {
            if previous.is(Kind::Greater) && !previous_line.in_pp_directive.get() {
                return 0;
            }
            if previous.is(Kind::Identifier)
                && previous.previous_non_comment().is((
                    Kind::KwClass,
                    Kind::KwStruct,
                    Kind::KwUnion,
                ))
            {
                return 0;
            }
        }

        if line.first.is(TT::SwitchExpressionLabel) {
            return if style.allow_short_case_expression_on_a_single_line {
                self.merge_short_case_labels(index, limit)
            } else {
                0
            };
        }

        if line.last().is(Kind::LBrace) {
            return self.merge_block_with_brace(index, line, next_line, limit);
        }

        if next_line.first.is(TT::FunctionLBrace) && style.brace_wrapping.after_function {
            return self.merge_wrapped_function(
                index,
                line,
                next_line,
                merge_short_functions,
                limit,
            );
        }

        if line.first.is(Kind::KwIf)
            || (is_else_line(line)
                && style.allow_short_if_statements_on_a_single_line == ShortIfStyle::AllIfsAndElse)
        {
            return if style.allow_short_if_statements_on_a_single_line == ShortIfStyle::Never {
                0
            } else {
                self.merge_simple_control_statement(index, limit)
            };
        }
        if starts_loop(line) {
            return if style.allow_short_loops_on_a_single_line {
                self.merge_simple_control_statement(index, limit)
            } else {
                0
            };
        }
        if line.first.is_one_of((Kind::KwCase, Kind::KwDefault)) {
            return if style.allow_short_case_labels_on_a_single_line {
                self.merge_short_case_labels(index, limit)
            } else {
                0
            };
        }
        if line.in_pp_directive.get()
            && (line.first.has_unescaped_newline.get() || line.first.is_first.get())
        {
            return self.merge_simple_pp_directive(index, limit);
        }
        0
    }

    fn should_merge_short_functions(
        &self,
        index: usize,
        line: Line<'a>,
        next_line: Line<'a>,
    ) -> bool {
        let allowed = self.style.allow_short_functions_on_a_single_line;
        if allowed.is_all() {
            return true;
        }
        if allowed.empty && next_line.first.is(Kind::RBrace) {
            return true;
        }
        if !allowed.inline || allowed.other {
            return false;
        }
        let level = line.level.get();
        if level == 0 {
            return false;
        }
        for outer in self.lines.iter().take(index).rev() {
            if line.in_macro_body.get() && !outer.in_macro_body.get() {
                break;
            }
            if outer.is_comment() || (!line.in_pp_directive.get() && outer.in_pp_directive.get()) {
                continue;
            }
            if outer.level.get() < level
                || (outer.level.get() == level
                    && outer.first.is(Kind::LBrace)
                    && self.style.break_before_braces == BraceBreakingStyle::Whitesmiths)
            {
                return outer.last_non_comment().is_some_and(is_record_l_brace);
            }
        }
        false
    }

    fn compact_opening_namespaces(
        &self,
        index: usize,
        line: Line<'a>,
        namespace: Tok<'a>,
        limit: u32,
    ) -> usize {
        let mut limit = limit;
        let mut merged_lines = 0;
        let mut closing_index = line
            .matching_closing_block_line_index
            .get()
            .unwrap_or(usize::MAX)
            .wrapping_sub(1);
        while let Some(inner) = self.line(index + merged_lines + 1)
            && namespace.text.get() == namespace_text(inner)
            && closing_index
                == inner
                    .matching_closing_block_line_index
                    .get()
                    .unwrap_or(usize::MAX)
            && inner.last().total_length.get() < limit
        {
            limit -= inner.last().total_length.get() + 1;
            let closing_line = closing_index.wrapping_add(1);
            let outdent_by = inner
                .level
                .get()
                .wrapping_sub(line.level.get())
                .cast_signed();
            for compacted in self
                .lines
                .iter()
                .take(closing_line.saturating_add(1))
                .skip(index + merged_lines + 1)
            {
                if !compacted.in_pp_directive.get() {
                    let level = compacted.level.get().cast_signed();
                    compacted
                        .level
                        .set(level.wrapping_sub(outdent_by).max(0).cast_unsigned());
                }
            }
            merged_lines += 1;
            closing_index = closing_index.wrapping_sub(1);
        }
        merged_lines
    }

    fn compact_closing_namespaces(
        &self,
        tracker: &mut LevelIndentTracker<'_>,
        index: usize,
        line: Line<'a>,
        namespace: Tok<'a>,
    ) -> usize {
        let mut merged_lines = 0;
        let mut opening_line = line
            .matching_opening_block_line_index
            .get()
            .map_or(u32::MAX, saturate)
            .wrapping_sub(1);
        let mut previous = line;
        while let Some(outer) = self.line(index + merged_lines + 1)
            && namespace.text.get()
                == self
                    .matching_namespace_token(outer)
                    .map_or("", |tok| tok.text.get())
            && outer.matching_opening_block_line_index.get() == Some(opening_line as usize)
        {
            outer
                .first
                .spaces_required_before
                .set(u32::from(previous.last().is_not(Kind::RBrace)));
            tracker.next_line(outer);
            previous = outer;
            merged_lines += 1;
            opening_line = opening_line.wrapping_sub(1);
        }
        merged_lines
    }

    fn merge_block_with_brace(
        &self,
        index: usize,
        line: Line<'a>,
        next_line: Line<'a>,
        limit: u32,
    ) -> usize {
        let style = self.style;
        let last = line.last();
        let should_merge = if last.is(TT::EnumLBrace) {
            style.allow_short_enums_on_a_single_line
        } else if last.is(TT::CompoundRequirementLBrace) {
            style.allow_short_compound_requirement_on_a_single_line
        } else if is_wrappable_record_l_brace(last) {
            return self.merge_record(index, limit);
        } else {
            let is_record = !line.in_pp_directive.get()
                && !line.first.is_none_of((
                    Kind::KwClass,
                    Kind::KwEnum,
                    Kind::KwStruct,
                    Kind::KwUnion,
                ));
            let splits_empty = style.brace_wrapping.split_empty_function;
            !is_record
                && (!style.brace_wrapping.after_function
                    || (next_line.first.is(Kind::RBrace) && !splits_empty))
        };
        if should_merge {
            self.merge_simple_block(index, limit)
        } else {
            0
        }
    }

    fn merge_wrapped_function(
        &self,
        index: usize,
        line: Line<'a>,
        next_line: Line<'a>,
        merge_short_functions: bool,
        limit: u32,
    ) -> usize {
        if next_line.last().is(TT::LineComment) {
            return 0;
        }
        if limit <= 2 || (self.style.column_limit == 0 && contains_must_break(line)) {
            return 0;
        }
        if !merge_short_functions
            && !(self.style.allow_short_functions_on_a_single_line.empty
                && next_line.first.same(next_line.last())
                && self.starts_with_r_brace(index + 2))
        {
            return 0;
        }
        match self.merge_simple_block(index + 1, limit - 2) {
            0 => 0,
            merged_lines => merged_lines + 1,
        }
    }

    fn merge_record(&self, index: usize, limit: u32) -> usize {
        let style = self.style;
        let (Some(line), Some(next_line)) = (self.line(index), self.line(index + 1)) else {
            return 0;
        };
        let allowed = style.allow_short_record_on_a_single_line;
        let wrapping = &style.brace_wrapping;

        if is_wrappable_record_l_brace(line.last()) {
            let wraps_l_brace = match line.last().get_type() {
                TT::ClassLBrace => wrapping.after_class,
                TT::StructLBrace => wrapping.after_struct,
                TT::UnionLBrace => wrapping.after_union,
                _ => false,
            };
            let merges_short_record = match allowed {
                ShortRecordStyle::Never => false,
                ShortRecordStyle::Always => true,
                ShortRecordStyle::EmptyAndAttached | ShortRecordStyle::Empty => {
                    next_line.first.is(Kind::RBrace)
                }
            };
            if allowed != ShortRecordStyle::Never
                && (!wraps_l_brace || (!wrapping.split_empty_record && merges_short_record))
            {
                return self.merge_simple_block(index, limit);
            }
        }

        if is_wrappable_record_l_brace(next_line.first) {
            if !self.starts_with_other(index + 2) || allowed != ShortRecordStyle::Always {
                return 0;
            }
            return self.merge_simple_block(index, limit);
        }

        if let Some(previous_line) = index.checked_sub(1).and_then(|index| self.line(index))
            && previous_line
                .first
                .is_one_of((Kind::KwClass, Kind::KwStruct, Kind::KwUnion))
        {
            let is_empty_block = line.last().is(Kind::LBrace) && next_line.first.is(Kind::RBrace);
            if (is_empty_block && !wrapping.split_empty_record)
                || (!is_empty_block
                    && style.allow_short_blocks_on_a_single_line == ShortBlockStyle::Always)
            {
                return self.merge_simple_block(index, limit);
            }
        }
        0
    }

    fn merge_simple_pp_directive(&self, index: usize, limit: u32) -> usize {
        let Some(next_line) = self.line(index + 1) else {
            return 0;
        };
        if limit == 0 {
            return 0;
        }
        if self.line(index + 2).is_some_and(|line| {
            line.in_pp_directive.get() && !line.first.has_unescaped_newline.get()
        }) {
            return 0;
        }
        usize::from(next_line.last().total_length.get().wrapping_add(1) <= limit)
    }

    fn merge_namespace(&self, index: usize, limit: u32) -> usize {
        if limit == 0 {
            return 0;
        }
        let is_brace_wrapped = usize::from(self.style.brace_wrapping.after_namespace);
        let brace_index = index + is_brace_wrapped;
        let (Some(line), Some(brace_line), Some(first), Some(second)) = (
            self.line(index),
            self.line(brace_index),
            self.line(brace_index + 1),
            self.line(brace_index + 2),
        ) else {
            return 0;
        };
        if brace_line.last().is_not(TT::NamespaceLBrace) || brace_line.last().is(Kind::Comment) {
            return 0;
        }
        if first.in_pp_directive.get() != line.in_pp_directive.get()
            || (first.in_pp_directive.get() && first.first.has_unescaped_newline.get())
        {
            return 0;
        }
        if second.is(LineType::Invalid) {
            return 0;
        }

        let limit = self.limit_considering_macros(index + 1, limit);
        let lines_to_be_merged = is_brace_wrapped + 2;

        if first.first.is(Kind::KwNamespace) {
            if first.last().is(Kind::Comment) || !self.style.compact_namespaces {
                return 0;
            }
            let needed = first.last().total_length.get().wrapping_add(3);
            if limit < needed {
                return 0;
            }
            let merged_lines = self.merge_namespace(brace_index + 1, limit - needed);
            if merged_lines == 0 {
                return 0;
            }
            let count = merged_lines + lines_to_be_merged;
            let Some(closing_line) = self.line(index + count) else {
                return 0;
            };
            if closing_line.first.is(TT::NamespaceRBrace)
                && !closing_line.first.must_break_before.get()
                && self
                    .line(brace_index + merged_lines + 1)
                    .is_some_and(|line| line.last().is_not(Kind::Comment))
                && self.next_lines_fit_into(index, index + count + 1, limit)
            {
                return count;
            }
            return 0;
        }

        if first.last().is_not(Kind::Semi) {
            return 0;
        }
        if second.first.is_not(TT::NamespaceRBrace) || second.first.must_break_before.get() {
            return 0;
        }
        if !self.next_two_lines_fit_into(index, limit) {
            return 0;
        }
        lines_to_be_merged
    }

    fn merge_simple_control_statement(&self, index: usize, limit: u32) -> usize {
        let style = self.style;
        let (Some(line), Some(next_line)) = (self.line(index), self.line(index + 1)) else {
            return 0;
        };
        if limit == 0 {
            return 0;
        }
        if style.brace_wrapping.after_control_statement
            == BraceWrappingAfterControlStatementStyle::Always
            && next_line.first.is(Kind::LBrace)
            && style.allow_short_blocks_on_a_single_line == ShortBlockStyle::Never
        {
            return 0;
        }
        if next_line.in_pp_directive.get() != line.in_pp_directive.get()
            || (next_line.in_pp_directive.get() && next_line.first.has_unescaped_newline.get())
        {
            return 0;
        }
        let limit = self.limit_considering_macros(index + 1, limit);
        if line.first.is_none_of((Kind::KwDo, Kind::KwElse))
            && line.last().is_none_of((Kind::KwElse, Kind::RParen))
        {
            return 0;
        }
        if line.first.is(Kind::KwDo) && line.last().is_not(Kind::KwDo) {
            return 0;
        }
        if next_line.last().total_length.get().wrapping_add(1) > limit {
            return 0;
        }
        if next_line.first.is_one_of((
            Kind::Semi,
            Kind::KwIf,
            Kind::KwFor,
            Kind::KwWhile,
            TT::ForEachMacro,
            TT::LineComment,
        )) {
            return 0;
        }
        if style.allow_short_if_statements_on_a_single_line == ShortIfStyle::WithoutElse
            && line.starts_with((Kind::KwIf,))
            && self
                .line(index + 2)
                .is_some_and(|line| line.first.is(Kind::KwElse))
        {
            return 0;
        }
        1
    }

    fn merge_short_case_labels(&self, index: usize, limit: u32) -> usize {
        let (Some(label), Some(next_line)) = (self.line(index), self.line(index + 1)) else {
            return 0;
        };
        if limit == 0 || next_line.first.is_one_of((Kind::KwCase, Kind::KwDefault)) {
            return 0;
        }
        if label.last().is(Kind::LBrace) || next_line.first.is(Kind::LBrace) {
            return 0;
        }
        let mut statements = 0;
        let mut length = 0_u32;
        let mut ends_with_comment = false;
        let in_pp_directive = label.in_pp_directive.get();
        let level = label.level.get();
        while statements < 3 {
            let Some(line) = self.line(index + 1 + statements) else {
                break;
            };
            if line.in_pp_directive.get() != in_pp_directive
                || line.in_macro_body.get() != label.in_macro_body.get()
                || line
                    .first
                    .is_one_of((Kind::KwCase, Kind::KwDefault, Kind::RBrace))
            {
                break;
            }
            if line
                .first
                .is_one_of((Kind::KwIf, Kind::KwFor, Kind::KwSwitch, Kind::KwWhile))
                || ends_with_comment
            {
                return 0;
            }
            if line.first.is(Kind::Comment) {
                if level != line.level.get() {
                    return 0;
                }
                for line in self.lines.iter().skip(index + 2 + statements) {
                    if line.in_pp_directive.get() != in_pp_directive
                        || line
                            .first
                            .is_one_of((Kind::KwCase, Kind::KwDefault, Kind::RBrace))
                    {
                        break;
                    }
                    if line.first.is_not(Kind::Comment) || level != line.level.get() {
                        return 0;
                    }
                }
                break;
            }
            if line.last().is(Kind::Comment) {
                ends_with_comment = true;
            }
            length = length
                .wrapping_add(line.last().total_length.get())
                .wrapping_add(1);
            statements += 1;
        }
        if statements == 3 || length > limit {
            return 0;
        }
        statements
    }

    fn merge_simple_block(&self, index: usize, limit: u32) -> usize {
        let style = self.style;
        let (Some(line), Some(next_line)) = (self.line(index), self.line(index + 1)) else {
            return 0;
        };
        if next_line.is(LineType::PreprocessorDirective) {
            return 0;
        }
        if line.first.is_one_of((Kind::At, Kind::Minus, Kind::Plus)) {
            return 0;
        }
        if line.first.is(Kind::KwCase) || line.first.nxt().is(Kind::KwElse) {
            return 0;
        }
        if line.first.is(Kind::KwDefault) && line.first.next_non_comment().is(Kind::Colon) {
            return 0;
        }

        let is_split_block = match style.allow_short_blocks_on_a_single_line {
            ShortBlockStyle::Never => true,
            ShortBlockStyle::Empty => next_line.first.is_not(Kind::RBrace),
            ShortBlockStyle::Always => false,
        };
        if !self.can_merge_statement(index, line, next_line, is_split_block) {
            return 0;
        }

        if line.ends_with((Kind::LBrace,)) {
            self.merge_attached_block(index, line, next_line, is_split_block, limit)
        } else if next_line.first.is(Kind::LBrace) {
            self.merge_wrapped_block(index, line, next_line, limit)
        } else {
            0
        }
    }

    fn can_merge_statement(
        &self,
        index: usize,
        line: Line<'a>,
        next_line: Line<'a>,
        is_split_block: bool,
    ) -> bool {
        let style = self.style;
        let is_statement = is_control_statement(line)
            || line.first.is_one_of((
                Kind::KwTry,
                Kind::KwUuTry,
                Kind::KwCatch,
                Kind::KwUuFinally,
                Kind::RBrace,
                Kw::UuExcept,
            ))
            || line.starts_with_export_block();
        if !is_statement {
            return true;
        }
        if is_split_block {
            return false;
        }
        let has_body = match style.brace_wrapping.after_control_statement {
            BraceWrappingAfterControlStatementStyle::Never => next_line.first.is_not(Kind::RBrace),
            BraceWrappingAfterControlStatementStyle::MultiLine => false,
            BraceWrappingAfterControlStatementStyle::Always => self.starts_with_other(index + 2),
        };
        if has_body {
            if style.allow_short_if_statements_on_a_single_line == ShortIfStyle::Never
                && line.first.is_one_of((Kind::KwIf, Kind::KwElse))
            {
                return false;
            }
            if !style.allow_short_loops_on_a_single_line && starts_loop(line) {
                return false;
            }
        }
        line.first.is_none_of((
            Kind::KwTry,
            Kind::KwUuTry,
            Kind::KwCatch,
            Kw::UuExcept,
            Kind::KwUuFinally,
        ))
    }

    fn merge_attached_block(
        &self,
        index: usize,
        line: Line<'a>,
        next_line: Line<'a>,
        is_split_block: bool,
        limit: u32,
    ) -> usize {
        let style = self.style;
        let first = line.first;
        let last = line.last();
        if style.allow_short_blocks_on_a_single_line == ShortBlockStyle::Never
            && first.is(TT::BlockLBrace)
        {
            return 0;
        }
        if is_split_block
            && first.same(last)
            && index > 0
            && self.line(index - 1).is_some_and(|previous| {
                previous.ends_with((Kind::KwElse,)) || is_control_statement(previous)
            })
        {
            return 0;
        }

        let tok = next_line.first;
        if tok.is(Kind::RBrace)
            && !tok.must_break_before.get()
            && tok
                .next_non_comment()
                .is_none_or(|next| next.is(Kind::Semi))
        {
            tok.spaces_required_before.set(u32::from(
                style.space_in_empty_braces != SpaceInEmptyBracesStyle::Never
                    || last.is(Kind::Comment),
            ));
            tok.can_break_before.set(true);
            return 1;
        }

        if limit == 0 || line.starts_with_namespace() || starts_extern_c_block(line) {
            return 0;
        }
        if last.is_one_of((TT::EnumLBrace, TT::RecordLBrace)) {
            return 0;
        }
        if is_wrappable_record_l_brace(last)
            && !last.same(first)
            && style.allow_short_record_on_a_single_line != ShortRecordStyle::Always
        {
            return 0;
        }

        let Some(closing_line) = self.line(index + 2) else {
            return 0;
        };
        if closing_line.is(LineType::Invalid) {
            return 0;
        }
        let limit = self.limit_considering_macros(index + 2, limit);
        if !self.next_two_lines_fit_into(index, limit) {
            return 0;
        }
        if next_line.last().is(TT::LineComment) || contains_plain_brace(tok) {
            return 0;
        }
        if closing_line.first.is_not(Kind::RBrace) || closing_line.first.nxt().is(Kind::KwElse) {
            return 0;
        }
        if first.same(last)
            && first.is(TT::ControlStatementLBrace)
            && style.brace_wrapping.after_control_statement
                == BraceWrappingAfterControlStatementStyle::MultiLine
        {
            return 0;
        }
        2
    }

    fn merge_wrapped_block(
        &self,
        index: usize,
        line: Line<'a>,
        next_line: Line<'a>,
        limit: u32,
    ) -> usize {
        let style = self.style;
        if next_line.last().is(TT::LineComment) {
            return 0;
        }
        if limit <= 2 || (style.column_limit == 0 && contains_must_break(line)) {
            return 0;
        }
        let merges_block = style.allow_short_blocks_on_a_single_line != ShortBlockStyle::Never
            || style.allow_short_record_on_a_single_line == ShortRecordStyle::Always
            || (next_line.first.same(next_line.last()) && self.starts_with_r_brace(index + 2));
        if !merges_block {
            return 0;
        }
        match self.merge_simple_block(index + 1, limit - 2) {
            0 => 0,
            merged_lines => merged_lines + 1,
        }
    }

    fn limit_considering_macros(&self, index: usize, limit: u32) -> u32 {
        let continues = self
            .line(index)
            .is_some_and(|line| line.in_pp_directive.get())
            && self.line(index + 1).is_some_and(|next| {
                !next.first.has_unescaped_newline.get() && next.first.is_not(Kind::Eof)
            });
        if continues {
            limit.saturating_sub(2)
        } else {
            limit
        }
    }

    fn next_two_lines_fit_into(&self, index: usize, limit: u32) -> bool {
        let (Some(first), Some(second)) = (self.line(index + 1), self.line(index + 2)) else {
            return false;
        };
        if first.first.must_break_before.get() || second.first.must_break_before.get() {
            return false;
        }
        first
            .last()
            .total_length
            .get()
            .wrapping_add(second.last().total_length.get())
            .wrapping_add(2)
            <= limit
    }

    fn next_lines_fit_into(&self, index: usize, end: usize, limit: u32) -> bool {
        let mut joined_length = 0_u32;
        for line in self.lines.iter().take(end).skip(index + 1) {
            if line.first.must_break_before.get() {
                return false;
            }
            joined_length = joined_length
                .wrapping_add(line.last().total_length.get())
                .wrapping_add(1);
            if joined_length > limit {
                return false;
            }
        }
        true
    }
}
