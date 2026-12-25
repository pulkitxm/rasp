/*! Column layout of comma separated lists, ported from `clang/lib/Format/FormatToken.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::budget::is_spent;
use crate::indenter::ContinuationIndenter;
use crate::kinds::{Kind, TT};
use crate::state::LineState;
use crate::style::{
    BinPackArgumentsStyle, BracedListStyle, BreakConstructorInitializersStyle,
    BreakInheritanceListStyle, FormatStyle, LanguageKind,
};
use crate::token::{BlockKind, ColumnFormat, CommaSeparatedList, FormatToken, OptTok, Tok};

const NO_COLUMN_FORMAT_PENALTY: u32 = 10_000;
const LONG_LIST_COMMAS: usize = 19;

const fn code_points_between(begin: &FormatToken<'_>, end: &FormatToken<'_>) -> u32 {
    end.total_length
        .get()
        .wrapping_sub(begin.total_length.get())
        .wrapping_add(begin.column_width.get())
}

impl<'a> CommaSeparatedList<'a> {
    pub fn last_comma(&self) -> Option<Tok<'a>> {
        self.commas.borrow().last().copied()
    }

    pub fn format_after_token(
        &self,
        state: &mut LineState<'a>,
        indenter: &ContinuationIndenter<'a, '_>,
        dry_run: bool,
        style: &FormatStyle,
    ) -> u32 {
        let Some(next) = state.next_token else {
            return 0;
        };
        let Some(previous) = next.prev() else {
            return 0;
        };
        let formats = self.formats.borrow();
        if formats.len() <= 1 {
            return 0;
        }
        let Some(l_brace) = previous.previous_non_comment() else {
            return 0;
        };
        if l_brace.is_none_of((Kind::LBrace, TT::ArrayInitializerLSquare))
            || l_brace.is(BlockKind::Block)
            || l_brace.is(TT::DictLiteral)
            || l_brace.nxt().is(TT::DesignatedInitializerPeriod)
        {
            return 0;
        }

        let remaining_code_points = style
            .column_limit
            .wrapping_sub(state.column)
            .wrapping_add(previous.column_width.get());
        let Some(format) = best_column_format(&formats, remaining_code_points) else {
            return NO_COLUMN_FORMAT_PENALTY;
        };

        let commas = self.commas.borrow();
        let item_lengths = self.item_lengths.borrow();
        let end = l_brace.matching();
        let mut penalty = 0_u32;
        let mut column = 0;
        let mut item = 0;
        while let Some(next) = state.next_token
            && !end.is_tok(next)
        {
            let mut new_line = false;
            let mut extra_spaces = 0_u32;
            if let Some(comma) = commas.get(item)
                && next.prev().is_tok(comma)
            {
                if !next.is_trailing_comment() {
                    let size = format.column_sizes.get(column).copied().unwrap_or(0);
                    let length = item_lengths.get(item).copied().unwrap_or(0);
                    extra_spaces = size.wrapping_sub(length);
                    column += 1;
                }
                item += 1;
            }
            if column == format.columns as usize || next.must_break_before.get() {
                column = 0;
                new_line = true;
            }
            penalty = penalty.wrapping_add(indenter.add_token_to_state(
                state,
                new_line,
                dry_run,
                extra_spaces,
            ));
        }
        penalty
    }

    pub fn format_from_token(&self, state: &mut LineState<'a>) -> u32 {
        if self.formats.borrow().len() == 1 || self.has_nested_braced_list.get() {
            state.top_mut().avoid_bin_packing = true;
        }
        0
    }

    pub fn precompute_formatting_infos(&self, token: Tok<'a>, style: &FormatStyle) {
        let Some(matching) = token.matching() else {
            return;
        };
        if token.is_none_of((Kind::LBrace, TT::ArrayInitializerLSquare)) {
            return;
        }
        let commas = self.commas.borrow();
        let blockstyle = style.cpp11_braced_list_style == BracedListStyle::Block;
        if !blockstyle
            && style.pack_arguments.bin_pack == BinPackArgumentsStyle::OnePerLine
            && (commas.len() < LONG_LIST_COMMAS || !style.bin_pack_long_braced_list)
        {
            return;
        }
        if token.is(TT::ArrayInitializerLSquare) && commas.len() < LONG_LIST_COMMAS {
            return;
        }
        if !style.align_after_open_bracket {
            return;
        }

        let Some(mut item_begin) = token.nxt() else {
            return;
        };
        while item_begin.is_trailing_comment() {
            let Some(next) = item_begin.nxt() else {
                return;
            };
            item_begin = next;
        }
        let mut must_break_before_item = Vec::with_capacity(commas.len() + 1);
        let mut end_of_line_item_length = Vec::with_capacity(commas.len() + 1);
        let mut item_lengths = self.item_lengths.borrow_mut();
        item_lengths.reserve(commas.len() + 1);

        let mut has_separating_comment = false;
        for index in 0..=commas.len() {
            while item_begin.has_unescaped_newline.get() && item_begin.is_trailing_comment() {
                let Some(next) = item_begin.nxt() else {
                    return;
                };
                item_begin = next;
                has_separating_comment = index > 0;
            }

            must_break_before_item.push(item_begin.must_break_before.get());
            if item_begin.is(Kind::LBrace) {
                self.has_nested_braced_list.set(true);
            }
            let mut item_end;
            if let Some(comma) = commas.get(index) {
                item_end = *comma;
                item_lengths.push(code_points_between(item_begin, item_end));
                if let Some(next) = item_end.nxt()
                    && !next.has_unescaped_newline.get()
                    && next.is_trailing_comment()
                {
                    item_end = next;
                }
            } else {
                item_end = matching;
                let non_comment_end = item_end.previous_non_comment().unwrap_or(item_end);
                item_lengths.push(code_points_between(item_begin, non_comment_end));
                let before_end = matching.prev().unwrap_or(matching);
                if !blockstyle && !before_end.is_trailing_comment() {
                    while let Some(next) = item_end.nxt()
                        && !next.can_break_before.get()
                        && !is_spent()
                    {
                        item_end = next;
                    }
                } else {
                    item_end = before_end;
                }
            }
            end_of_line_item_length.push(code_points_between(item_begin, item_end));
            if item_end.next_non_comment().is_tok(matching) {
                break;
            }
            let Some(next) = item_end.nxt() else {
                break;
            };
            item_begin = next;
        }

        if commas.len() < 5 || has_separating_comment {
            return;
        }
        if token.nesting_level.get() != 0
            && token.is(Kind::LBrace)
            && commas.len() < LONG_LIST_COMMAS
        {
            return;
        }

        let max_items = style.column_limit / 3;
        let mut formats = self.formats.borrow_mut();
        let mut min_size_in_column = Vec::new();
        for columns in 1..=max_items {
            if is_spent() {
                return;
            }
            let column_count = columns as usize;
            let mut column_sizes = vec![0_u32; column_count];
            min_size_in_column.clear();
            min_size_in_column.resize(column_count, u32::MAX);
            let mut line_count = 1;
            let mut has_row_with_sufficient_columns = false;
            let mut column = 0;
            for ((must_break, item_length), end_of_line_length) in must_break_before_item
                .iter()
                .zip(item_lengths.iter())
                .zip(&end_of_line_item_length)
            {
                if *must_break || column == column_count {
                    line_count += 1;
                    column = 0;
                }
                let is_last_column = column == column_count - 1;
                has_row_with_sufficient_columns |= is_last_column;
                let length = if is_last_column {
                    *end_of_line_length
                } else {
                    *item_length
                };
                if let Some(size) = column_sizes.get_mut(column) {
                    *size = length.max(*size);
                }
                if let Some(minimum) = min_size_in_column.get_mut(column) {
                    *minimum = length.min(*minimum);
                }
                column += 1;
            }
            if !has_row_with_sufficient_columns {
                break;
            }
            let total_width = column_sizes
                .iter()
                .fold(columns - 1, |total, size| total.wrapping_add(*size));
            let has_excessive_spaces = column_sizes
                .iter()
                .take(column_count - 1)
                .zip(&min_size_in_column)
                .any(|(size, minimum)| size.wrapping_sub(*minimum) > 10);
            if has_excessive_spaces || (total_width > style.column_limit && columns > 1) {
                continue;
            }
            formats.push(ColumnFormat {
                columns,
                total_width,
                line_count,
                column_sizes,
            });
        }
    }
}

fn best_column_format(
    formats: &[ColumnFormat],
    remaining_characters: u32,
) -> Option<&ColumnFormat> {
    let mut best: Option<&ColumnFormat> = None;
    for format in formats.iter().rev() {
        if format.total_width <= remaining_characters || format.columns == 1 {
            if best.is_some_and(|best| format.line_count > best.line_count) {
                break;
            }
            best = Some(format);
        }
    }
    best
}

pub fn starts_next_parameter(current: &FormatToken<'_>, style: &FormatStyle) -> bool {
    let breaks_before_comma =
        style.break_constructor_initializers == BreakConstructorInitializersStyle::BeforeComma;
    if current.is(TT::CtorInitializerComma) && breaks_before_comma {
        return true;
    }
    if style.language == LanguageKind::Proto && current.is(TT::SelectorName) {
        return true;
    }
    if current.is(TT::QtProperty) {
        return true;
    }
    let Some(previous) = current.prev() else {
        return false;
    };
    previous.is(Kind::Comma)
        && !current.is_trailing_comment()
        && (previous.is_not(TT::CtorInitializerComma) || !breaks_before_comma)
        && (previous.is_not(TT::InheritanceComma)
            || style.break_inheritance_list != BreakInheritanceListStyle::BeforeComma)
}
